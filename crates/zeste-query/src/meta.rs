//! Static metadata of a model: what the `Model` derive will emit.

/// The name of the database of the models that do not say theirs.
pub const DEFAULT_DATABASE: &str = "default";

/// A model: a table, its key, its columns.
pub trait Model {
    /// The table's name.
    const TABLE: &'static str;
    /// The primary key's column.
    const PK: &'static str;
    /// The database the table is in, by the name the application gives it.
    /// A query on a model runs on its database only.
    const DATABASE: &'static str = DEFAULT_DATABASE;
    /// Columns read by default, in struct order.
    const COLUMNS: &'static [&'static str];
    /// Columns that are not read as they are stored, with the SQL that
    /// reads them: `("geom", "ST_AsGeoJSON({})::jsonb")`, `{}` being the
    /// column. Filters and ordering still see the stored column.
    const COLUMN_READS: &'static [(&'static str, &'static str)] = &[];
    /// How the key is made when an insert does not give it: by the
    /// database for an integer (the default), by zeste or the database for
    /// a uuid ([`UuidKeys`](crate::UuidKeys)).
    const KEY_KIND: crate::KeyKind = crate::KeyKind::Integer;
    /// The prefix its keys are sent with (`stor`: `"stor_10"`), when the
    /// model declares one (`#[model(prefix = "stor")]`).
    const PREFIX: Option<&'static str> = None;
    /// The columns a creation must write (`NOT NULL`, no default, not
    /// made by the database): what a resource that creates checks its
    /// input, its behaviours and its hooks against, when it compiles.
    #[doc(hidden)]
    const REQUIRED: &'static [Required] = &[];
    /// Each column and its name as sent: a key's relation (`("borrower_id",
    /// "borrower")`), the column's otherwise. What `hooks_write(..)` names.
    #[doc(hidden)]
    const SENT: &'static [(&'static str, &'static str)] = &[];
    /// The columns each of the model's behaviours writes on an insert
    /// (`ModelBehaviour::WRITES`).
    #[doc(hidden)]
    const BEHAVIOUR_WRITES: &'static [&'static [&'static str]] = &[];
}

/// A column a creation must write, and what a resource that leaves it to
/// nobody is told: a sentence the `Model` derive writes, a constant's
/// `panic!` cannot format one.
#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct Required {
    /// The column.
    pub column: &'static str,
    /// Its name as sent, as `hooks_write(..)` names it (`borrower`).
    pub sent: &'static str,
    /// What the resource is told.
    pub sentence: &'static str,
}

/// A model whose columns and relations can be walked to along a path: what
/// the `Model` derive adds. `Path` is the model's own path type
/// (`StoragePath`), which a relation to the model returns.
pub trait Navigable: Model {
    /// The path type, by what is known of the absence of its values
    /// ([`Nullity`](crate::path::Nullity)).
    type Path<N: crate::path::Nullity>;
    /// The path that has got to this model at `prefix`.
    fn at<N: crate::path::Nullity>(prefix: crate::path::Prefix) -> Self::Path<N>;
    /// The names the model and its path type have of their own (columns,
    /// relations, `any`, `count`, `insert`…): a relation declared apart
    /// cannot take one, it would be hidden behind it.
    #[doc(hidden)]
    const NAMES: &'static [&'static str] = &[];
}

/// A model that can be queried without choosing a scope: `Query::new()` means
/// every row, and nothing else could be meant.
///
/// The `Model` derive implements it unless the model is `scoped`: a scoped
/// model has rows most queries must not see (drafts, rejected imports), so
/// each query says which it wants, through one of the model's own functions
/// or `Query::all()`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is a scoped model: it has no default query",
    label = "use one of the scopes `{Self}` defines, or `Query::all()` for every row",
    note = "a scoped model is declared with `#[model(scoped)]`; `Query::new()` and nested \
            serializer fields without `query = …` only exist for unscoped models"
)]
pub trait Unscoped: Model {}

/// A hop from one table to another along a relation.
///
/// The join is always `<origin>.from_col = <to_table>.to_col`; for an m2m
/// it goes through the link table.
#[derive(Debug)]
pub struct Hop {
    /// Relation name, used for the SQL alias.
    pub name: &'static str,
    /// The column the join starts from, in the origin's table.
    pub from_col: &'static str,
    /// The table the hop leads to.
    pub to_table: &'static str,
    /// The column joined on in `to_table`.
    pub to_col: &'static str,
    /// How it goes there: a key one way or the other, or a link table.
    pub kind: HopKind,
}

/// A many-to-many relation, typed by its two ends: the link table from
/// `A` to `B`. What the `Model` derive writes for an `#[m2m(..)]`
/// (`USER_GROUPS: Link<User, Group>`), and what the loaders and `link`
/// take: the models of another relation, or a relation that is not
/// many-to-many, do not compile.
///
/// It is a [`Hop`] wherever one is expected (a path, an input's `m2m`).
#[derive(Debug)]
pub struct Link<A, B> {
    hop: Hop,
    _ends: std::marker::PhantomData<fn() -> (A, B)>,
}

impl<A, B> Link<A, B> {
    /// For the derive, and for a relation written by hand: `hop` is a
    /// many-to-many ([`HopKind::M2m`]) from `A`'s table to `B`'s. Nothing
    /// checks that it is.
    pub const fn new_unchecked(hop: Hop) -> Self {
        Link {
            hop,
            _ends: std::marker::PhantomData,
        }
    }

    /// The hop from `A`'s table to `B`'s, through the link table.
    pub const fn hop(&'static self) -> &'static Hop {
        &self.hop
    }
}

impl<A, B: crate::Keyed> Link<A, B> {
    /// The SQL type of `B`'s key (`bigint`, `uuid`, `text`): what an
    /// input casts the keys sent for this relation to when it checks
    /// they exist.
    pub const fn to_sql_type(&self) -> &'static str {
        <crate::RawKeyOf<B> as crate::Key>::SQL_TYPE
    }
}

impl<A, B> std::ops::Deref for Link<A, B> {
    type Target = Hop;

    fn deref(&self) -> &Hop {
        &self.hop
    }
}

/// How a hop goes from one table to the next.
#[derive(Debug)]
pub enum HopKind {
    /// Foreign key held by the origin: single-valued.
    Fk {
        /// The key may be NULL: the join cannot always be `INNER`.
        nullable: bool,
    },
    /// Foreign key held by the target: multi-valued (1-N).
    Reverse,
    /// Link table: multi-valued.
    M2m {
        /// The link table.
        through: &'static str,
        /// Its column that points to the origin.
        through_from: &'static str,
        /// Its column that points to the target.
        through_to: &'static str,
    },
}

impl Hop {
    /// Can the hop lead to several rows?
    pub const fn multi(&self) -> bool {
        !matches!(self.kind, HopKind::Fk { .. })
    }

    /// Non-null foreign key: the join can be `INNER` without losing anything.
    pub const fn always_present(&self) -> bool {
        matches!(self.kind, HopKind::Fk { nullable: false })
    }
}

/// What happens to a row when the row its foreign key points to is deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnDelete {
    /// The database refuses the deletion while a row points to it (the
    /// default, checked at the end of the statement).
    NoAction,
    /// The rows that point to it are deleted too.
    Cascade,
    /// Their key is set to NULL.
    SetNull,
    /// The deletion is refused at once.
    Restrict,
}

impl OnDelete {
    /// Django's `on_delete` (`CASCADE`, `SET_NULL`, `PROTECT`, …, as the
    /// rules file of `tools/django/on_delete_rules.py` names them) as
    /// zeste's: `PROTECT` and `RESTRICT` refuse, `DO_NOTHING` does nothing.
    /// `None` for those zeste has not: `SET_DEFAULT`, and `SET(..)`, whose
    /// function the rules file names `set_on_delete`.
    pub fn from_django(name: &str) -> Option<OnDelete> {
        match name {
            "CASCADE" => Some(OnDelete::Cascade),
            "SET_NULL" => Some(OnDelete::SetNull),
            "PROTECT" | "RESTRICT" => Some(OnDelete::Restrict),
            "DO_NOTHING" => Some(OnDelete::NoAction),
            _ => None,
        }
    }

    /// As `#[fk(on_delete = …)]` writes it.
    pub fn word(self) -> &'static str {
        match self {
            OnDelete::NoAction => "no_action",
            OnDelete::Cascade => "cascade",
            OnDelete::SetNull => "set_null",
            OnDelete::Restrict => "restrict",
        }
    }
}

/// The target of a foreign key column.
#[derive(Debug, Clone, Copy)]
pub struct Reference {
    /// The table pointed to.
    pub table: &'static str,
    /// The column pointed to (its key).
    pub column: &'static str,
    /// What a deletion of the row pointed to does.
    pub on_delete: OnDelete,
    /// The name of the constraint, when it is not the one zeste gives
    /// (`<table>_<column>_fkey`): the one a database already has.
    pub name: Option<&'static str>,
    /// The name of the index on the column, when it is not zeste's
    /// (`<table>_<column>_idx`).
    pub index: Option<&'static str>,
    /// The key is checked when the transaction commits
    /// (`DEFERRABLE INITIALLY DEFERRED`), as Django's are.
    pub deferred: bool,
    /// The column has no index of its own: none is made for the key.
    pub unindexed: bool,
    /// `on_delete` is done by zeste's deletion ([`delete::cascade`]), not by
    /// the database: the key itself does nothing (`NO ACTION`), as the keys
    /// of a database Django made, whose rules are in Python. Its migrations
    /// write no `ON DELETE`, and the deletion follows `on_delete` all the
    /// same.
    ///
    /// [`delete::cascade`]: https://docs.rs/zeste/latest/zeste/api/delete/fn.cascade.html
    pub in_code: bool,
}

impl Reference {
    /// A key to `table.column`, `on_delete` done by the database.
    pub const fn new(table: &'static str, column: &'static str, on_delete: OnDelete) -> Self {
        Reference {
            table,
            column,
            on_delete,
            name: None,
            index: None,
            deferred: false,
            unindexed: false,
            in_code: false,
        }
    }
}

/// A column as the database must hold it.
#[derive(Debug, Clone, Copy)]
pub struct ColumnDef {
    /// The column's name.
    pub name: &'static str,
    /// The type, in the engine's own canonical spelling (`bigint`,
    /// `character varying(200)`, `text[]`).
    pub sql_type: &'static str,
    /// It may be NULL.
    pub nullable: bool,
    /// It is the primary key.
    pub primary_key: bool,
    /// It is unique on its own.
    pub unique: bool,
    /// The name of the uniqueness constraint, when it is not zeste's
    /// (`<table>_<column>_key`).
    pub unique_name: Option<&'static str>,
    /// The default, as an SQL expression.
    pub default: Option<&'static str>,
    /// The foreign key on it.
    pub references: Option<Reference>,
    /// For the primary key: the inserts give it, the database does not
    /// generate it (no identity).
    pub manual_key: bool,
    /// For the primary key: the name of its constraint, when it is not
    /// `<table>_pkey`.
    pub key_name: Option<&'static str>,
    /// The expression of a generated column (`GENERATED ALWAYS AS (…)
    /// STORED`): the database computes it, an insert never gives it.
    pub generated: Option<&'static str>,
    /// For a column whose type is an enum of choices
    /// (`#[derive(TextChoices)]`): its choices.
    pub choices: Option<Choices>,
    /// For a column whose type is a PostgreSQL enumerated type
    /// (`#[derive(EnumType)]`), or an array of one: the type's name. Its
    /// labels are the column's `choices`.
    pub enum_type: Option<&'static str>,
    /// For a column of typed keys (`StationId`, `zeste::table_key!(…)`):
    /// the table they are keys of, hashed ([`table_hash`](crate::table_hash)).
    /// [`lint`](crate::lint::lint) checks it is the table the column
    /// points to.
    pub key_of: Option<u64>,
    /// For a typed JSON column (`Json<T>`, not any JSON): how `zeste
    /// dbcheck` reads its rows as `T`.
    pub json: Option<crate::JsonCheck>,
}

/// The choices of a column: each value with its label, and whether the
/// type keeps the values that are not choices (`#[choice(other)]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choices {
    /// Each choice: its value, its label.
    pub values: &'static [(&'static str, &'static str)],
    /// The type keeps the values that are not choices (`#[choice(other)]`).
    pub open: bool,
}

impl ColumnDef {
    /// A required column that is nothing else: to start from, where a
    /// column is written by hand rather than by the derive.
    pub const fn new(name: &'static str, sql_type: &'static str) -> Self {
        ColumnDef {
            name,
            sql_type,
            nullable: false,
            primary_key: false,
            unique: false,
            unique_name: None,
            default: None,
            references: None,
            manual_key: false,
            key_name: None,
            generated: None,
            choices: None,
            enum_type: None,
            key_of: None,
            json: None,
        }
    }

    /// A foreign key column of a [foreign table](Table::foreign): its name,
    /// the table it points to (by its key, `id`; see [`ColumnDef::to`]),
    /// and what a deletion of the row pointed to does to it. Its type is
    /// not said (`bigint` is assumed): zeste never reads nor writes it.
    pub const fn key(name: &'static str, table: &'static str, on_delete: OnDelete) -> Self {
        ColumnDef {
            nullable: matches!(on_delete, OnDelete::SetNull),
            references: Some(Reference::new(table, "id", on_delete)),
            ..ColumnDef::new(name, "bigint")
        }
    }

    /// The same key, of another SQL type than `bigint`: a `uuid` to a
    /// table keyed by UUIDs, an `integer`.
    pub const fn of_type(self, sql_type: &'static str) -> Self {
        ColumnDef { sql_type, ..self }
    }

    /// The same key, to another column of its table than `id`: the
    /// table's primary key (`catalog_ciqualalim.alim_code`).
    pub const fn to(self, column: &'static str) -> Self {
        let Some(reference) = self.references else {
            return self;
        };
        ColumnDef {
            references: Some(Reference {
                column,
                ..reference
            }),
            ..self
        }
    }
}

/// An index of a table, beyond those of its foreign keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexDef {
    /// Its name, when it is not zeste's (`<table>_<columns>_idx`). An index
    /// written as SQL always has one.
    pub name: Option<&'static str>,
    /// The columns, in order. Empty when the index is written as SQL.
    pub columns: &'static [&'static str],
    /// It is a `UNIQUE` index.
    pub unique: bool,
    /// An index the columns alone do not say (an expression, an operator
    /// class, a condition, another method): what follows `ON <table>` in
    /// `CREATE INDEX`, as written by hand.
    pub sql: Option<&'static str>,
    /// The condition of a partial index (`WHERE …`): what a
    /// `#[unique(on(..), where = "…", index)]` or a vector index's
    /// `where = "…"` declares.
    pub condition: Option<&'static str>,
    /// A vector index (HNSW, IVFFlat), as `#[index(hnsw(..))]` declares
    /// it: zeste writes its SQL.
    pub vector: Option<VectorIndexDef>,
}

/// An index of pgvector on a vector column: what `#[index(hnsw(column,
/// distance), ..)]` or `#[index(ivfflat(..), ..)]` declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VectorIndexDef {
    /// `"hnsw"` or `"ivfflat"`.
    pub method: &'static str,
    /// The column.
    pub column: &'static str,
    /// The operator class, from the column's type and the distance:
    /// `"vector_cosine_ops"`, `"halfvec_l2_ops"`…
    pub ops: &'static str,
    /// The column's type without a dimension (`"vector"`), for the cast
    /// of a column without one.
    pub type_name: &'static str,
    /// For a column without a dimension: the one the index is built for,
    /// on `(column::vector(n))`. A query uses the same expression
    /// (`.with_dimensions(n)`) for the index to serve it.
    pub dimensions: Option<u16>,
    /// The build parameters: `m`, `ef_construction` (HNSW), `lists`
    /// (IVFFlat).
    pub with: &'static [(&'static str, u32)],
}

impl VectorIndexDef {
    /// What follows `ON <table>`, its condition aside:
    /// `USING hnsw (embedding vector_cosine_ops) WITH (m = 16)`.
    pub fn sql(&self) -> String {
        let target = match self.dimensions {
            Some(n) => format!("(\"{}\"::{}({n}))", self.column, self.type_name),
            None => format!("\"{}\"", self.column),
        };
        let with: Vec<String> = self
            .with
            .iter()
            .map(|(k, v)| format!("{k} = {v}"))
            .collect();
        let with = match with.is_empty() {
            true => String::new(),
            false => format!(" WITH ({})", with.join(", ")),
        };
        format!("USING {} ({target} {}){with}", self.method, self.ops)
    }
}

/// Columns that are unique together: a constraint of the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UniqueDef {
    /// Its name, when it is not zeste's (`<table>_<columns>_key`).
    pub name: Option<&'static str>,
    /// The columns, in order.
    pub columns: &'static [&'static str],
    /// Two rows whose columns are all null are the same
    /// (`NULLS NOT DISTINCT`).
    pub nulls_not_distinct: bool,
}

/// A condition every row of the table satisfies, as SQL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckDef {
    /// The constraint's name.
    pub name: &'static str,
    /// The condition, as SQL.
    pub sql: &'static str,
}

/// The link table of an m2m relation.
#[derive(Debug, Clone, Copy)]
pub struct LinkTable {
    /// The link table's name.
    pub name: &'static str,
    /// The column pointing to the model that declares the relation.
    pub from_column: &'static str,
    /// The model that declares the relation.
    pub from_table: &'static str,
    /// The key `from_column` points to.
    pub from_key: &'static str,
    /// The column pointing to the related model.
    pub to_column: &'static str,
    /// The related model.
    pub to_table: &'static str,
    /// The key `to_column` points to.
    pub to_key: &'static str,
    /// The SQL type of `from_column`: the declaring model's key's
    /// (`bigint`, `uuid`).
    pub from_type: &'static str,
    /// The SQL type of `to_column`: the related model's key's.
    pub to_type: &'static str,
}

/// What the column `name` of `columns` points to, when it is a key: what
/// an input's `#[input(fk)]` reads its target from, when the code
/// compiles.
pub const fn reference_of(columns: &[ColumnDef], name: &str) -> Option<Reference> {
    let name = name.as_bytes();
    let mut i = 0;
    while i < columns.len() {
        let column = columns[i].name.as_bytes();
        if column.len() == name.len() {
            let mut j = 0;
            while j < name.len() && column[j] == name[j] {
                j += 1;
            }
            if j == name.len() {
                return columns[i].references;
            }
        }
        i += 1;
    }
    None
}

/// The SQL type of the column `name` (`bigint` when there is none): what a
/// statement casts a key given as text to, so that the column's index is
/// used.
pub fn sql_type_of(columns: &[ColumnDef], name: &str) -> &'static str {
    columns
        .iter()
        .find(|c| c.name == name)
        .map_or("bigint", |c| c.sql_type)
}

/// The schema of a model's table: what the `Model` derive knows about its
/// columns beyond their names. From it the database schema can be written,
/// or an existing database checked.
pub trait Schema: Model {
    /// Its columns, in order.
    const COLUMN_DEFS: &'static [ColumnDef];
    /// The link tables of its many-to-many relations.
    const LINKS: &'static [LinkTable];
    /// What the model says of its relations by a name the compiler does
    /// not check: see [`Declared`].
    const DECLARED: &'static [Declared] = &[];
    /// Its indexes, but those of the keys.
    const INDEXES: &'static [IndexDef] = &[];
    /// Its columns unique together.
    const UNIQUES: &'static [UniqueDef] = &[];
    /// Its conditions.
    const CHECKS: &'static [CheckDef] = &[];
    /// The model's relations, by name: what `zeste diagram` draws.
    const RELATIONS: &'static [RelationDef] = &[];
    /// The doc comments of the model's fields, by column: what an API's
    /// output or input field of that column says when it says nothing of
    /// its own.
    const DOCS: &'static [(&'static str, &'static str)] = &[];
    /// The columns that hold a key, with the prefix it is sent with: the
    /// model's own key, its foreign keys (their targets' prefixes).
    const KEY_PREFIXES: &'static [(&'static str, Option<&'static str>)] = &[];
}

/// A model whose table is its own crate's: every model but those that say
/// `#[model(.., elsewhere)]`. Written by the derive.
#[diagnostic::on_unimplemented(
    message = "the table of `{Self}` is another crate's (`elsewhere`): it is not in this crate's `schema()`",
    label = "a model `elsewhere`",
    note = "give it to the domain: `domain!(\"…\", schema()).elsewhere::<{Self}>()`"
)]
pub trait OwnTable {}

/// A model of a table that another crate's model describes
/// (`#[model(.., elsewhere)]`), given to its domain with
/// `Domain::elsewhere`. Written by the derive.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not say that its table is another crate's",
    label = "not a model `elsewhere`",
    note = "a model of this crate's own table is listed in `schema()`; for another crate's table, write `#[model(table = \"…\", elsewhere)]`"
)]
pub trait ElsewhereTable {}

/// The prefix the column `name` is sent with, if it is a key whose model
/// has one: what a serializer's field of that column sends.
pub const fn prefix_of(
    prefixes: &[(&'static str, Option<&'static str>)],
    name: &str,
) -> Option<&'static str> {
    let name = name.as_bytes();
    let mut i = 0;
    while i < prefixes.len() {
        let column = prefixes[i].0.as_bytes();
        if column.len() == name.len() {
            let mut j = 0;
            while j < name.len() && column[j] == name[j] {
                j += 1;
            }
            if j == name.len() {
                return prefixes[i].1;
            }
        }
        i += 1;
    }
    None
}

/// The doc comment of a model's column, if it has one.
pub fn doc_of<M: Schema>(column: &str) -> Option<&'static str> {
    M::DOCS.iter().find(|(c, _)| *c == column).map(|(_, d)| *d)
}

/// A relation of a model, by the name a path walks it by: the derive
/// lists them ([`Schema::RELATIONS`]), for what draws the models
/// (`zeste diagram`).
#[derive(Debug)]
pub struct RelationDef {
    /// The relation: its name, its kind, the columns it joins.
    pub hop: Hop,
    /// Its name walked from the other model, when this one gives it
    /// (`#[fk(Station, reverse = residents)]`, `#[m2m(.., reverse = …)]`).
    pub back: Option<&'static str>,
}

/// A relation declared with the name of a table or of a column, which no
/// single crate can check: the other side is in another crate. The check of
/// the whole application's schema reads them ([`crate::lint`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Declared {
    /// `#[fk(table = "…")]` on `column`: a key to a model this crate
    /// cannot name, whose relation is declared where both models are seen
    /// ([`Relation`](crate::Relation)). With `external`, to a table no
    /// model of the application describes.
    KeyByTable {
        /// The column that holds the key.
        column: &'static str,
        /// The table it points to.
        table: &'static str,
        /// No model of the application describes that table.
        external: bool,
        /// `unfollowed`: a key the database has and no relation follows
        /// yet (models written from a database, whose domains point to
        /// each other).
        unfollowed: bool,
    },
    /// `#[reverse(name = …, model = …, fk = "…")]`: `table` has a `column`
    /// that points here.
    Reverse {
        /// The relation's name.
        name: &'static str,
        /// The table that holds the key.
        table: &'static str,
        /// The key's column there.
        column: &'static str,
    },
    /// `#[model(grants(target = M, ..))]`: this table holds the grants of
    /// `target`'s objects (who may read or write each one): a list of
    /// `target` depends on its reader.
    Grants {
        /// The table of the objects granted.
        target: &'static str,
    },
}

/// The schema of one model, as a value: an application lists its models as
/// `vec![Table::of::<Storage>(), …]`.
#[derive(Debug, Clone, Copy)]
pub struct Table {
    /// The table's name.
    pub name: &'static str,
    /// Its primary key's column.
    pub primary_key: &'static str,
    /// Its columns, in order.
    pub columns: &'static [ColumnDef],
    /// Its link tables.
    pub links: &'static [LinkTable],
    /// What it declares by names ([`Declared`]).
    pub declared: &'static [Declared],
    /// Its indexes.
    pub indexes: &'static [IndexDef],
    /// Its columns unique together.
    pub uniques: &'static [UniqueDef],
    /// Its conditions.
    pub checks: &'static [CheckDef],
    /// Its model's relations ([`Schema::RELATIONS`]); none for a table
    /// written by hand.
    pub relations: &'static [RelationDef],
    /// The database it is in, by the name the application gives it: its
    /// model's `#[model(database = "…")]`, `default` otherwise. Where its
    /// domain's migrations are applied.
    pub database: &'static str,
    /// Its model's prefix (`#[model(prefix = "…")]`), and its key columns'.
    pub prefix: Option<&'static str>,
    /// Each key column's prefix, by column.
    pub key_prefixes: &'static [(&'static str, Option<&'static str>)],
}

impl Table {
    /// A table of these columns and nothing else, its key being `id`.
    pub const fn new(name: &'static str, columns: &'static [ColumnDef]) -> Table {
        Table {
            name,
            primary_key: "id",
            columns,
            links: &[],
            declared: &[],
            indexes: &[],
            uniques: &[],
            checks: &[],
            relations: &[],
            database: DEFAULT_DATABASE,
            prefix: None,
            key_prefixes: &[],
        }
    }

    /// A **foreign table**: a table of the database that no model
    /// describes, known by what a deletion needs of it. Its name, its
    /// primary key, and its foreign keys ([`ColumnDef::key`]), nothing
    /// else.
    ///
    /// The application gives them apart from its models
    /// (`Application::foreign_tables`): a deletion walks them as it walks
    /// the models' tables (it cascades into them and on from them, empties
    /// their keys, stops at `restrict`), they are never migrated, and
    /// `dbcheck` checks that they and their keys exist. For a port of part
    /// of a database: the other tables are still the old application's,
    /// and a deletion must still do to them what it did.
    ///
    /// ```
    /// use zeste_query::{ColumnDef, OnDelete, Table};
    /// static FOREIGN: &[Table] = &[Table::foreign(
    ///     "sales_billitem",
    ///     "id",
    ///     &[
    ///         ColumnDef::key("bill_id", "sales_bill", OnDelete::Cascade),
    ///         ColumnDef::key("producer_id", "structures_producer", OnDelete::SetNull),
    ///     ],
    /// )];
    /// assert_eq!(FOREIGN[0].columns[1].references.unwrap().table, "structures_producer");
    /// ```
    pub const fn foreign(
        name: &'static str,
        primary_key: &'static str,
        keys: &'static [ColumnDef],
    ) -> Table {
        Table {
            primary_key,
            ..Table::new(name, keys)
        }
    }

    /// A model's table, from what its derive writes. Not of a model
    /// `elsewhere`, whose table is another crate's.
    pub fn of<M: Schema + OwnTable>() -> Table {
        Table::described_by::<M>()
    }

    /// The table as the model `M` describes it, its own or another
    /// crate's: what `Domain::elsewhere` compares.
    #[doc(hidden)]
    pub fn described_by<M: Schema>() -> Table {
        Table {
            name: M::TABLE,
            primary_key: M::PK,
            columns: M::COLUMN_DEFS,
            links: M::LINKS,
            declared: M::DECLARED,
            indexes: M::INDEXES,
            uniques: M::UNIQUES,
            checks: M::CHECKS,
            relations: M::RELATIONS,
            database: M::DATABASE,
            prefix: M::PREFIX,
            key_prefixes: M::KEY_PREFIXES,
        }
    }
}
