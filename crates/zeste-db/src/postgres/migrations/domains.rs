//! A [`Domain`]: the models of one crate and the folder of their
//! migrations, and [`domain!`](crate::migrations::domain), which compiles
//! the folder into the binary.
//!
//! Every other part of the module takes a list of domains: [`make`](super::make) writes
//! into their folders, [`migrate`](super::migrate) applies what they hold.

use std::path::PathBuf;

use zeste_query::Table;

use super::state::ObjectState;

/// The migrations of a domain as they are compiled into the binary: each
/// with its name and its SQL, and the state the last one recorded. It is
/// what the folder's `embedded.rs` evaluates to.
pub type Embedded = (&'static [(&'static str, &'static str)], &'static str);

/// The name of the index of a folder of migrations.
pub const INDEX: &str = "embedded.rs";

/// The models of one crate, and where their migrations are kept.
#[derive(Debug, Clone)]
pub struct Domain {
    /// The crate's domain name (`catalog`).
    pub name: String,
    /// The folder in the source tree: where [`make`](super::make) writes.
    pub dir: PathBuf,
    /// The tables of its models.
    pub tables: Vec<Table>,
    /// The migrations compiled into the binary: what [`migrate`](super::migrate) and
    /// [`status`](super::status) read. Without them, they read the folder.
    pub embedded: Option<Embedded>,
    /// The extensions its tables need (`postgis`, `vector`), created by
    /// its migrations when the database does not have them.
    pub extensions: Vec<String>,
    /// The types and configurations its tables need, created before them.
    pub objects: Vec<ObjectState>,
    /// The tables of other crates that a model of this one describes
    /// ([`Domain::elsewhere`]): never migrated here, only compared.
    pub elsewhere: Vec<Table>,
}

impl Domain {
    /// A domain whose migrations are read from `dir` when they are
    /// applied: for tests and tools. An application embeds them
    /// ([`domain!`](crate::migrations::domain)).
    pub fn new(name: &str, dir: impl Into<PathBuf>, tables: Vec<Table>) -> Domain {
        Domain {
            name: name.to_owned(),
            dir: dir.into(),
            tables,
            embedded: None,
            extensions: Vec::new(),
            objects: Vec::new(),
            elsewhere: Vec::new(),
        }
    }

    /// The database its migrations are applied to: its models'
    /// (`#[model(database = "…")]`), `default` for a domain without
    /// tables. A domain whose models are in several databases is refused
    /// by [`clashes`](super::clashes).
    pub fn database(&self) -> &'static str {
        self.tables
            .first()
            .map_or(zeste_query::DEFAULT_DATABASE, |t| t.database)
    }

    /// An extension the domain's tables need.
    pub fn extension(mut self, name: &str) -> Domain {
        self.extensions.push(name.to_owned());
        self
    }

    /// A type or a configuration the domain's tables need: `kind` is what
    /// follows `DROP` (`TYPE`), `sql` the statements that create it.
    pub fn object(mut self, kind: &str, name: &str, sql: &str) -> Domain {
        self.objects.push(ObjectState {
            kind: kind.to_owned(),
            name: name.to_owned(),
            sql: sql.to_owned(),
        });
        self
    }

    /// A model of this crate whose table is another crate's
    /// (`#[model(.., elsewhere)]`): a crate that holds a key to a table it
    /// cannot name reads that table by it. It has no migration here;
    /// `zeste check` compares it with the application's table of that name
    /// ([`misplaced`](super::misplaced)).
    pub fn elsewhere<M: zeste_query::Schema + zeste_query::ElsewhereTable>(mut self) -> Domain {
        self.elsewhere.push(Table::described_by::<M>());
        self
    }

    /// A materialized view of the domain, read as the model `M` (whose
    /// table is the view's name, and which no domain lists among its
    /// tables): `select` its query, `unique` the columns of the unique
    /// index a concurrent refresh needs ([`Db::refresh`](crate::Db::refresh)).
    /// Made by the domain's migrations after its tables, made again when
    /// its query or a table of the domain changes.
    pub fn materialized_view<M: zeste_query::Model>(self, select: &str, unique: &[&str]) -> Domain {
        let name = M::TABLE;
        let quoted = |n: &str| format!("\"{}\"", n.replace('"', ""));
        let columns: Vec<String> = unique.iter().map(|c| quoted(c)).collect();
        let mut sql = format!(
            "CREATE MATERIALIZED VIEW {} AS\n{}\nWITH DATA;",
            quoted(name),
            select.trim().trim_end_matches(';')
        );
        if !columns.is_empty() {
            sql.push_str(&format!(
                "\nCREATE UNIQUE INDEX {} ON {} ({});",
                quoted(&format!("{name}_unique")),
                quoted(name),
                columns.join(", ")
            ));
        }
        self.object("MATERIALIZED VIEW", name, &sql)
    }

    /// A function of the database its queries call, declared by
    /// `zeste::sql_function!` (`normalize_text::FUNCTION`), created by
    /// `sql` (`CREATE FUNCTION …`): an object named by its signature
    /// (`normalize_text(text)`), as PostgreSQL names it. So its migration
    /// creates it, `zeste check` says when none does yet, and `zeste
    /// dbcheck` when a database lacks it.
    pub fn function(self, function: zeste_query::func::SqlFunction, sql: &str) -> Domain {
        self.object("FUNCTION", &function.signature(), sql)
    }

    /// What [`domain!`](crate::migrations::domain) expands to.
    pub fn embedded(
        name: &str,
        dir: impl Into<PathBuf>,
        embedded: Embedded,
        tables: Vec<Table>,
    ) -> Domain {
        Domain {
            embedded: Some(embedded),
            ..Domain::new(name, dir, tables)
        }
    }
}

/// The domain of the crate it is written in, its migrations compiled in:
///
/// ```ignore
/// # // from: examples/hello/src/lib.rs#migrations
/// /// The migrations of those tables, in this crate's `migrations/`.
/// pub fn migrations() -> zeste::migrations::Domain {
///     zeste::migrations::domain!("hello", schema())
/// }
/// ```
///
/// The migrations are in the crate's `migrations` folder, with their index
/// (`embedded.rs`). A crate that has none yet starts with an index that
/// says so: a file `migrations/embedded.rs` containing `(&[], "")`.
#[doc(hidden)]
#[macro_export]
macro_rules! __migrations_domain {
    ($name:expr, $tables:expr) => {
        $crate::migrations::Domain::embedded(
            $name,
            concat!(env!("CARGO_MANIFEST_DIR"), "/migrations"),
            include!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/migrations/embedded.rs"
            )),
            $tables,
        )
    };
}
