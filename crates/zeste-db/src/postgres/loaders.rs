//! Batch loaders: what `prefetch_related` does in Django.
//!
//! A loader receives the keys of a whole page and returns the related rows
//! grouped by key, in one query (per chunk of [`CHUNK`] keys).

use std::collections::{BTreeSet, HashMap};

use zeste_query::{
    Hop, Key, KeyFor, KeyOf, Keyed, Link, Model, Path, Prefix, Query, Select, Value,
};

use super::{Db, FromColumn, FromRow, get};
use crate::Error;

/// What a loader answers: its future, boxed. The keys are typed before
/// it, so that a key of another table is one error, at the argument.
pub type Loading<'a, T> = std::pin::Pin<Box<dyn Future<Output = Result<T, Error>> + Send + 'a>>;

/// Number of keys per query: far below the 65,535 parameter limit.
const CHUNK: usize = 10_000;

impl Db {
    /// Reverse relation (1-N): the `C` whose `key` column is in `keys`,
    /// grouped by that column. The filters and ordering of `query` are kept;
    /// a key with no related row is absent from the result. The keys are
    /// the column's ([`KeyFor`]: its own type, or the raw key it holds).
    pub fn load_many<
        C: Model + FromRow + Send + 'static,
        K: Key + Ord + FromColumn,
        N: Send + Sync + 'static,
    >(
        &self,
        query: Query<C>,
        key: Path<K, N>,
        keys: impl IntoIterator<Item = impl KeyFor<K>>,
    ) -> Loading<'_, HashMap<K, Vec<C>>> {
        // The keys are typed before the future: a key of another table is
        // one error, at the call.
        let keys: Vec<K> = keys.into_iter().map(KeyFor::into_key).collect();
        Box::pin(self.load_many_keys(query, key, keys))
    }

    async fn load_many_keys<
        C: Model + FromRow + Send,
        K: Key + Ord + FromColumn,
        N: Send + Sync,
    >(
        &self,
        query: Query<C>,
        key: Path<K, N>,
        keys: Vec<K>,
    ) -> Result<HashMap<K, Vec<C>>, Error> {
        self.load_grouped(keys, |chunk| {
            Ok(query
                .clone()
                .filter(key.clone().in_(chunk.iter().cloned()))
                .keyed(key.clone()))
        })
        .await
    }

    /// m2m relation: the `C` linked through `hop` to the origins `keys`,
    /// grouped by origin. Any type of key (an integer, a `Uuid`, a text).
    pub fn load_m2m<A: Keyed, C: Model + FromRow + Send + 'static>(
        &self,
        query: Query<C>,
        hop: &'static Link<A, C>,
        keys: impl IntoIterator<Item = impl KeyFor<KeyOf<A>>>,
    ) -> Loading<'_, HashMap<KeyOf<A>, Vec<C>>>
    where
        KeyOf<A>: Ord + FromColumn,
    {
        let keys: Vec<KeyOf<A>> = keys.into_iter().map(KeyFor::into_key).collect();
        Box::pin(self.load_m2m_keys(query, hop, keys))
    }

    async fn load_m2m_keys<A: Keyed, C: Model + FromRow + Send>(
        &self,
        query: Query<C>,
        hop: &'static Link<A, C>,
        keys: Vec<KeyOf<A>>,
    ) -> Result<HashMap<KeyOf<A>, Vec<C>>, Error>
    where
        KeyOf<A>: Ord + FromColumn,
    {
        self.load_grouped(keys, |chunk| {
            let (query, key) = query.clone().through::<KeyOf<A>>(hop)?;
            Ok(query
                .filter(key.clone().in_(chunk.iter().cloned()))
                .keyed(key))
        })
        .await
    }

    /// The ids at the other end of the m2m relation `hop`, for each origin of
    /// `keys` (an empty list for one without links): what Django REST
    /// framework sends for an m2m field. Ordered by the related key, or, with
    /// `link_order`, by the link table's own `id` (the order the links were
    /// made in: a gallery's; Django's link tables have that column).
    pub fn load_m2m_ids<A: Keyed, B: Keyed>(
        &self,
        hop: &'static Link<A, B>,
        keys: impl IntoIterator<Item = impl KeyFor<KeyOf<A>>>,
        link_order: bool,
    ) -> Loading<'_, HashMap<KeyOf<A>, Vec<KeyOf<B>>>>
    where
        KeyOf<A>: FromColumn,
        KeyOf<B>: FromColumn,
    {
        let keys: Vec<KeyOf<A>> = keys.into_iter().map(KeyFor::into_key).collect();
        Box::pin(self.load_m2m_ids_keys(hop, keys, link_order))
    }

    async fn load_m2m_ids_keys<A: Keyed, B: Keyed>(
        &self,
        hop: &'static Link<A, B>,
        keys: Vec<KeyOf<A>>,
        link_order: bool,
    ) -> Result<HashMap<KeyOf<A>, Vec<KeyOf<B>>>, Error>
    where
        KeyOf<A>: FromColumn,
        KeyOf<B>: FromColumn,
    {
        let (through, from, to) = m2m_of(hop)?;
        if keys.is_empty() {
            return Ok(HashMap::new());
        }
        let by = if link_order {
            "\"id\"".to_owned()
        } else {
            quoted(to)
        };
        let sql = format!(
            "SELECT {from}, {to} FROM {through} WHERE {from} = ANY($1) ORDER BY {from}, {by}",
            from = quoted(from),
            to = quoted(to),
            through = quoted(through)
        );
        let rows: Vec<(KeyOf<A>, KeyOf<B>)> =
            self.query_sql(&sql, &[Key::array(keys.clone())]).await?;
        let mut out: HashMap<KeyOf<A>, Vec<KeyOf<B>>> =
            keys.into_iter().map(|k| (k, Vec::new())).collect();
        for (origin, linked) in rows {
            out.entry(origin).or_default().push(linked);
        }
        Ok(out)
    }

    /// The ids at the other end of the m2m relation `hop`, read through
    /// `query` on the target: in its order (DRF reads `instance.labels.all()`,
    /// in the target's `Meta.ordering`), and only those it keeps. An empty
    /// list for an origin without any. The link table is joined to the
    /// target; [`Db::load_m2m_ids`] reads the link table alone.
    pub fn load_m2m_ids_in<A: Keyed, C: Keyed>(
        &self,
        query: Query<C>,
        hop: &'static Link<A, C>,
        keys: impl IntoIterator<Item = impl KeyFor<KeyOf<A>>>,
    ) -> Loading<'_, HashMap<KeyOf<A>, Vec<KeyOf<C>>>>
    where
        KeyOf<A>: Ord + FromColumn,
        KeyOf<C>: FromColumn,
    {
        let keys: Vec<KeyOf<A>> = keys.into_iter().map(KeyFor::into_key).collect();
        Box::pin(self.load_m2m_ids_in_keys(query, hop, keys))
    }

    async fn load_m2m_ids_in_keys<A: Keyed, C: Keyed>(
        &self,
        query: Query<C>,
        hop: &'static Link<A, C>,
        keys: Vec<KeyOf<A>>,
    ) -> Result<HashMap<KeyOf<A>, Vec<KeyOf<C>>>, Error>
    where
        KeyOf<A>: Ord + FromColumn,
        KeyOf<C>: FromColumn,
    {
        let pk = Prefix::root::<C>().col::<KeyOf<C>>(C::PK);
        let grouped: HashMap<KeyOf<A>, Vec<(KeyOf<C>,)>> = self
            .load_grouped(keys.iter().cloned(), |chunk| {
                let (query, key) = query.clone().through::<KeyOf<A>>(hop)?;
                Ok(query
                    .filter(key.clone().in_(chunk.iter().cloned()))
                    .select((key, pk.clone()))
                    .into_select()
                    .into())
            })
            .await?;
        let mut out: HashMap<KeyOf<A>, Vec<KeyOf<C>>> =
            keys.into_iter().map(|k| (k, Vec::new())).collect();
        for (origin, ids) in grouped {
            out.insert(origin, ids.into_iter().map(|(id,)| id).collect());
        }
        Ok(out)
    }

    /// Links `from` to `to` through the m2m relation `hop` (Django's
    /// `.add()`): a row of its link table, unless it is there. Answers
    /// whether one was added. Runs no hook of either model.
    pub fn link<A: Keyed, B: Keyed>(
        &self,
        hop: &'static Link<A, B>,
        from: impl KeyFor<KeyOf<A>>,
        to: impl KeyFor<KeyOf<B>>,
    ) -> Loading<'_, bool> {
        let (from, to) = (from.into_key().value(), to.into_key().value());
        Box::pin(self.link_keys(hop, from, to))
    }

    async fn link_keys<A: Keyed, B: Keyed>(
        &self,
        hop: &'static Link<A, B>,
        from: Value,
        to: Value,
    ) -> Result<bool, Error> {
        let (through, f, t) = m2m_of(hop)?;
        let (through, f, t) = (quoted(through), quoted(f), quoted(t));
        let sql = format!(
            "INSERT INTO {through} ({f}, {t}) SELECT $1, $2 \
             WHERE NOT EXISTS (SELECT 1 FROM {through} WHERE {f} = $1 AND {t} = $2)"
        );
        Ok(self.execute_sql(&sql, &[from, to]).await? > 0)
    }

    /// Removes the link from `from` to `to` (Django's `.remove()`). Answers
    /// whether there was one.
    pub fn unlink<A: Keyed, B: Keyed>(
        &self,
        hop: &'static Link<A, B>,
        from: impl KeyFor<KeyOf<A>>,
        to: impl KeyFor<KeyOf<B>>,
    ) -> Loading<'_, bool> {
        let (from, to) = (from.into_key().value(), to.into_key().value());
        Box::pin(self.unlink_keys(hop, from, to))
    }

    async fn unlink_keys<A: Keyed, B: Keyed>(
        &self,
        hop: &'static Link<A, B>,
        from: Value,
        to: Value,
    ) -> Result<bool, Error> {
        let (through, f, t) = m2m_of(hop)?;
        let sql = format!(
            "DELETE FROM {} WHERE {} = $1 AND {} = $2",
            quoted(through),
            quoted(f),
            quoted(t)
        );
        Ok(self.execute_sql(&sql, &[from, to]).await? > 0)
    }

    /// Foreign key: the `C` whose primary key is in `keys`, by key.
    pub fn load_one<C: Keyed + FromRow + Send + 'static>(
        &self,
        query: Query<C>,
        keys: impl IntoIterator<Item = impl KeyFor<KeyOf<C>>>,
    ) -> Loading<'_, HashMap<KeyOf<C>, C>>
    where
        KeyOf<C>: Ord + FromColumn,
    {
        let keys: Vec<KeyOf<C>> = keys.into_iter().map(KeyFor::into_key).collect();
        Box::pin(self.load_one_keys(query, keys))
    }

    async fn load_one_keys<C: Keyed + FromRow + Send>(
        &self,
        query: Query<C>,
        keys: Vec<KeyOf<C>>,
    ) -> Result<HashMap<KeyOf<C>, C>, Error>
    where
        KeyOf<C>: Ord + FromColumn,
    {
        let pk = Prefix::root::<C>().col::<KeyOf<C>>(C::PK);
        let grouped = self.load_many_keys(query, pk, keys).await?;
        Ok(grouped
            .into_iter()
            .filter_map(|(key, mut rows)| rows.pop().map(|row| (key, row)))
            .collect())
    }

    async fn load_grouped<C: FromRow + Send, K: Key + Ord + FromColumn>(
        &self,
        keys: impl IntoIterator<Item = K>,
        select: impl Fn(&[K]) -> Result<Select, zeste_query::Error>,
    ) -> Result<HashMap<K, Vec<C>>, Error> {
        // Deduplicated and sorted: the SQL does not depend on the page order.
        let keys: Vec<K> = keys
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut out: HashMap<K, Vec<C>> = HashMap::new();
        for chunk in keys.chunks(CHUNK) {
            for row in self.query(&select(chunk)?).await? {
                let key: K = get(&row, 0)?;
                out.entry(key).or_default().push(C::from_row(&row, 1)?);
            }
        }
        Ok(out)
    }
}

/// The link table of an m2m hop, and its two columns.
fn m2m_of(hop: &Hop) -> Result<(&'static str, &'static str, &'static str), Error> {
    match hop.kind {
        zeste_query::HopKind::M2m {
            through,
            through_from,
            through_to,
        } => Ok((through, through_from, through_to)),
        _ => Err(Error::Config(format!(
            "{} is not a many-to-many relation",
            hop.name
        ))),
    }
}

/// An SQL name, quoted: the names here are the models', never a request's.
fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}
