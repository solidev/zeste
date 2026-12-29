//! [`ServeNested`]: a nested form served, each operation the resource's
//! own pipeline run [`Within`] its parents, once each level's parent is
//! read; what `zeste routes` and `zeste check` say of it ([`Info`]).

use std::any::TypeId;
use std::sync::Arc;

use serde_json::Value;

use super::{Applied, Level, Nesting, Within};
use crate::auth::{BoxFuture, Ctx};
use crate::error::ApiError;
use crate::params::QueryParams;
use crate::resource::{self, Resource, Writes};
use crate::serve::{ActionRoute, Body, Kind, Serve, Served};
use crate::view::Segments;

/// What a mounted nested form says of itself: for the routes' table,
/// `check`, the hooks, the test client.
#[derive(Debug, Clone)]
pub struct Info {
    /// The form's name.
    pub name: &'static str,
    /// The nested resource's own path (`wagons`).
    pub resource: &'static str,
    /// Its whole path (`trains/{train}/wagons`).
    pub path: &'static str,
    /// Its parents, the outermost first.
    pub parents: Vec<Level>,
    /// The child's column that holds the last parent's key.
    pub column: &'static str,
}

/// A nested form of the resource `R` behind [`Served`]: its parents
/// checked, then `R`'s own pipeline, restricted to the last parent.
pub struct ServeNested<R: Resource> {
    info: Info,
    nesting: Nesting<R>,
    flat: Serve<R>,
}

impl<R: Writes> ServeNested<R> {
    /// The nested form `nesting` of `R`, served.
    pub fn new(nesting: Nesting<R>) -> ServeNested<R> {
        ServeNested {
            info: Info {
                name: nesting.name,
                resource: R::PATH,
                path: nesting.path(),
                parents: nesting.parents.clone(),
                column: nesting.column,
            },
            nesting,
            flat: Serve::default(),
        }
    }

    /// The body with the parent's key the URL gives in the input's field
    /// of the column (whatever the body said of it: nothing, `null`,
    /// another key); a partial change only when the body names it. An
    /// input without that field: the column is set on the insert.
    fn completed(&self, ctx: &Ctx, body: &Value, partial: bool) -> Value {
        let Some((field, _)) = <R::In as crate::Input>::COLUMNS
            .iter()
            .find(|(_, column)| *column == self.nesting.column)
        else {
            return body.clone();
        };
        let Some((_, key)) = ctx.parents().last() else {
            return body.clone();
        };
        let mut body = match body {
            Value::Null => Value::Object(serde_json::Map::new()),
            other => other.clone(),
        };
        let Value::Object(fields) = &mut body else {
            return body;
        };
        if partial && !fields.contains_key(*field) {
            return body;
        }
        let value = match ctx.form {
            true => Some(Value::String(key.clone())),
            false => (self.nesting.json)(key),
        };
        if let Some(value) = value {
            fields.insert((*field).to_owned(), value);
        }
        body
    }
}

impl<R: Writes> Served for ServeNested<R> {
    fn path(&self) -> &'static str {
        self.info.path
    }

    fn kind(&self) -> Kind {
        Kind::Resource
    }

    fn nesting(&self) -> Option<&Info> {
        Some(&self.info)
    }

    fn within<'a>(
        &'a self,
        ctx: &'a Ctx,
        segments: &'a Segments,
        action: &'a str,
    ) -> BoxFuture<'a, Result<Option<Ctx>, ApiError>> {
        Box::pin(async move {
            // Who may call it, first: a 401 or a 403 says nothing of the
            // parents.
            resource::authorize::<R>(ctx, action)?;
            let (mut outer, mut parents) = (None, Vec::new());
            for level in &self.info.parents {
                let key = segments.get(level.segment).ok_or(ApiError::NotFound)?;
                (level.check)(ctx, key, outer).await?;
                parents.push((level.segment, key.to_owned()));
                outer = Some(key);
            }
            let key = parents
                .last()
                .map(|(_, key)| key.clone())
                .ok_or(ApiError::NotFound)?;
            let applied: Applied<R::Model> = Applied {
                filter: self.nesting.filter,
                set: self.nesting.set,
                key,
            };
            Ok(Some(Ctx {
                within: Some(Arc::new(Within {
                    form: self.info.name,
                    parents,
                    applied: Box::new(applied),
                })),
                ..ctx.clone()
            }))
        })
    }

    fn actions(&self) -> Vec<ActionRoute> {
        self.flat.actions()
    }

    fn table(&self) -> &'static str {
        self.flat.table()
    }

    fn tables(&self) -> Vec<&'static str> {
        let mut tables = self.flat.tables();
        tables.extend(self.info.parents.iter().map(|level| level.table));
        tables.sort_unstable();
        tables.dedup();
        tables
    }

    fn tables_for(&self, ctx: &Ctx, params: &QueryParams) -> Option<Vec<&'static str>> {
        let mut tables = self.flat.tables_for(ctx, params)?;
        tables.extend(self.info.parents.iter().map(|level| level.table));
        tables.sort_unstable();
        tables.dedup();
        Some(tables)
    }

    fn options(&self) -> &'static [(&'static str, crate::OptionValue)] {
        self.flat.options()
    }

    fn type_id(&self) -> TypeId {
        TypeId::of::<R>()
    }

    fn groups(&self) -> Vec<&'static str> {
        self.flat.groups()
    }

    fn throttle(&self) -> Option<crate::throttle::Declared> {
        self.flat.throttle()
    }

    fn body_limit(&self) -> Option<u64> {
        self.flat.body_limit()
    }

    fn who_may(&self) -> Vec<(crate::Who, crate::Actions)> {
        self.flat.who_may()
    }

    fn rule(&self, ctx: &Ctx, action: &str) -> Option<usize> {
        self.flat.rule(ctx, action)
    }

    fn list<'a>(
        &'a self,
        ctx: &'a Ctx,
        params: &'a QueryParams,
    ) -> BoxFuture<'a, Result<Body, ApiError>> {
        self.flat.list(ctx, params)
    }

    fn retrieve<'a>(
        &'a self,
        ctx: &'a Ctx,
        id: &'a str,
        params: &'a QueryParams,
    ) -> BoxFuture<'a, Result<Body, ApiError>> {
        self.flat.retrieve(ctx, id, params)
    }

    fn create<'a>(
        &'a self,
        ctx: &'a Ctx,
        params: &'a QueryParams,
        body: &'a Value,
    ) -> BoxFuture<'a, Result<Body, ApiError>> {
        Box::pin(async move {
            let body = self.completed(ctx, body, false);
            self.flat.create(ctx, params, &body).await
        })
    }

    fn update<'a>(
        &'a self,
        ctx: &'a Ctx,
        id: &'a str,
        params: &'a QueryParams,
        body: &'a Value,
        partial: bool,
    ) -> BoxFuture<'a, Result<Body, ApiError>> {
        Box::pin(async move {
            let body = self.completed(ctx, body, partial);
            self.flat.update(ctx, id, params, &body, partial).await
        })
    }

    fn destroy<'a>(
        &'a self,
        ctx: &'a Ctx,
        id: &'a str,
        params: &'a QueryParams,
    ) -> BoxFuture<'a, Result<Option<Value>, ApiError>> {
        self.flat.destroy(ctx, id, params)
    }

    fn action<'a>(
        &'a self,
        ctx: &'a Ctx,
        name: &'a str,
        id: Option<&'a str>,
        params: QueryParams,
        body: Value,
        segments: Segments,
    ) -> BoxFuture<'a, Result<Value, ApiError>> {
        self.flat.action(ctx, name, id, params, body, segments)
    }

    fn export<'a>(
        &'a self,
        ctx: &'a Ctx,
        id: Option<&'a str>,
        params: &'a QueryParams,
        format: Arc<dyn crate::export::Format>,
    ) -> BoxFuture<'a, Result<crate::call::Answer, ApiError>> {
        self.flat.export(ctx, id, params, format)
    }
}
