//! `#[derive(Model)]`, checked on what it generates: metadata, typed paths
//! and the SQL they render. No database.
//!
//! The models shared by the tests are here; the larger subjects in
//! `derive/`: the filters, a client's dates, relations across crates, the schema's check,
//! field groups, the API's derives, inputs.

use zeste::prelude::*;

#[derive(Debug, Clone, Model)]
#[model(table = "lib_author")]
#[reverse(name = books, model = Book, fk = "author_id")]
pub struct Author {
    pub id: i64,
    pub name: String,
    pub born: Option<i32>,
}

#[derive(Debug, Clone, Model)]
#[model(table = "lib_tag", pk = "code")]
pub struct Tag {
    pub code: i64,
    pub label: String,
}

#[derive(Debug, Clone, Model)]
#[model(table = "lib_book")]
#[m2m(name = tags, model = Tag, through = "lib_book_tags", from = "book_id", to = "tag_code")]
pub struct Book {
    pub id: i64,
    pub title: String,
    // A keyword as field name: the column is `type`, the accessor `type_`.
    pub r#type: String,
    pub pages: i16,
    pub rating: Option<f32>,
    pub keywords: Vec<String>,
    #[fk(Author)]
    pub author_id: i64,
    // Nullable, and named after its role rather than its column.
    #[fk(Author, name = editor)]
    pub edited_by: Option<i64>,
}

#[derive(Debug, Clone, Model)]
#[allow(dead_code)]
#[model(table = "lib_shelf", tree = "parent_id")]
#[reverse(name = children, model = Shelf, fk = "parent_id")]
struct Shelf {
    id: i64,
    #[fk(Shelf)]
    parent_id: Option<i64>,
}

fn sql<M: Model, Out>(q: Query<M, Out>) -> String {
    q.to_sql().expect("renders").to_string()
}

#[test]
fn metadata() {
    assert_eq!(Author::TABLE, "lib_author");
    assert_eq!(Author::PK, "id");
    assert_eq!(Author::COLUMNS, ["id", "name", "born"]);
    assert_eq!(Tag::PK, "code");
    // Field order, raw identifier without its prefix.
    assert_eq!(
        Book::COLUMNS,
        [
            "id",
            "title",
            "type",
            "pages",
            "rating",
            "keywords",
            "author_id",
            "edited_by"
        ]
    );
}

#[test]
fn hops() {
    assert_eq!(
        (
            BOOK_AUTHOR.name,
            BOOK_AUTHOR.from_col,
            BOOK_AUTHOR.to_table,
            BOOK_AUTHOR.to_col
        ),
        ("author", "author_id", "lib_author", "id")
    );
    assert!(BOOK_AUTHOR.always_present(), "a non-Option foreign key");
    assert_eq!(
        (BOOK_EDITOR.name, BOOK_EDITOR.from_col),
        ("editor", "edited_by")
    );
    assert!(
        !BOOK_EDITOR.always_present(),
        "an Option foreign key is nullable"
    );
    assert!(!BOOK_EDITOR.multi());

    assert_eq!(
        (
            AUTHOR_BOOKS.from_col,
            AUTHOR_BOOKS.to_table,
            AUTHOR_BOOKS.to_col
        ),
        ("id", "lib_book", "author_id")
    );
    assert!(AUTHOR_BOOKS.multi());

    // The m2m lands on the target's own primary key.
    assert_eq!((BOOK_TAGS.to_table, BOOK_TAGS.to_col), ("lib_tag", "code"));
    assert!(matches!(
        BOOK_TAGS.kind,
        HopKind::M2m {
            through: "lib_book_tags",
            through_from: "book_id",
            through_to: "tag_code"
        }
    ));
}

#[test]
fn columns_are_typed_without_their_nullability_or_width() {
    // Each of these lines only compiles if the path has the expected type.
    let q = Query::<Book>::new()
        .filter(Book::type_().eq("novel"))
        .filter(Book::pages().gt(100))
        .filter(Book::rating().ge(4.5))
        .filter(Book::keywords().contains(["classic"]))
        .filter(Book::edited_by().is_null())
        .filter(Book::author().born().lt(1900));
    insta::assert_snapshot!(sql(q));
}

#[test]
fn relations_chain_and_nullable_ones_stay_left() {
    let q = Query::<Book>::new()
        .filter(Book::editor().name().eq("Hetzel") | Book::author().name().eq("Verne"))
        .select((Book::id(), Book::author().name(), Book::editor().name()));
    insta::assert_snapshot!(sql(q));
}

#[test]
fn multi_valued_relations() {
    let q = Query::<Author>::new()
        .filter(Author::books().any(|b| b.pages().gt(500) & b.type_().eq("novel")))
        .filter(Author::books().tags().label().eq("sea"));
    insta::assert_snapshot!(sql(q));
}

#[test]
fn tree_descendants() {
    let tree = Shelf::descendants(3);
    let q = Query::<Shelf>::new()
        .with(&tree)
        .filter(Shelf::id().in_sub(tree.values(|c| c.key())))
        .filter(Shelf::parent().parent().id().is_not_null());
    insta::assert_snapshot!(sql(q));
    // The reverse side of the same self-reference.
    let leaves = Query::<Shelf>::new().filter(!Shelf::children().any(|_| Cond::Const(true)));
    assert!(sql(leaves).contains("NOT EXISTS"));
}

/// A request for the filters' tests: no connection is opened (nothing is
/// read), a user or none.
fn request(user: Option<zeste::api::Identity>) -> zeste::api::Ctx {
    let db = zeste::db::Db::connect("postgres://nobody@127.0.0.1:1/none").expect("a pool");
    zeste::api::Ctx::new(db, user)
}

#[path = "derive/dates.rs"]
mod dates;
#[path = "derive/filterset.rs"]
mod filterset;

#[allow(dead_code)]
#[path = "derive/across_crates.rs"]
mod across_crates;

#[allow(dead_code)]
#[path = "derive/schema_check.rs"]
mod schema_check;

#[allow(dead_code)]
#[path = "derive/groups.rs"]
mod groups;

#[path = "derive/api.rs"]
mod api;

#[path = "derive/input.rs"]
mod input;

#[path = "derive/columns.rs"]
mod columns;

#[path = "derive/input_columns.rs"]
mod input_columns;

#[path = "derive/behaviour_writes.rs"]
mod behaviour_writes;

/// A scoped model: no default query, here or in a nested serializer field.
#[allow(dead_code)]
mod scoped {
    use zeste::Serializer;
    use zeste::prelude::*;

    use super::{Author, sql};

    #[derive(Debug, Clone, Model)]
    #[model(table = "lib_loan", scoped)]
    pub struct Loan {
        pub id: i64,
        #[fk(super::Author)]
        pub author_id: i64,
        pub returned: bool,
    }

    impl Loan {
        pub fn open() -> Query<Loan> {
            Query::all().filter(Loan::returned().eq(false))
        }
    }

    #[derive(Debug, Clone, Serializer)]
    #[serializer(model = Loan)]
    pub struct LoanOut {
        pub id: Option<i64>,
        // The target of a foreign key is read whatever its scope.
        #[nested(key = author_id)]
        pub author: Option<AuthorWithLoans>,
    }

    #[derive(Debug, Clone, Serializer)]
    #[serializer(model = Author)]
    pub struct AuthorWithLoans {
        pub id: Option<i64>,
        // A many relation to a scoped model names the rows it reads.
        #[nested(many, by = Loan::author_id(), query = Loan::open(), on_request)]
        pub open_loans: Option<Vec<LoanIdOut>>,
    }

    #[derive(Debug, Clone, Serializer)]
    #[serializer(model = Loan)]
    pub struct LoanIdOut {
        pub id: Option<i64>,
    }

    #[test]
    fn a_scope_or_every_row() {
        let open = sql(Loan::open().filter(Loan::author().name().eq("Verne")));
        assert!(
            open.contains(r#""t0"."returned" = $1 AND "author"."name" = $2"#),
            "{open}"
        );
        assert!(!sql(Query::<Loan>::all()).contains("WHERE"));
        // In a sub-query too.
        let borrowed = Query::<Author>::new().filter(
            Loan::open()
                .filter(Loan::author_id().eq(Author::id().outer()))
                .exists(),
        );
        assert!(sql(borrowed).contains(r#""t1"."returned" = $1"#));
    }
}

/// `#[fk(.., on_delete = set_null, in_code)]`: the rule is zeste's deletion's;
/// the key in the database does nothing, as a Django database's keys.
#[test]
fn a_rule_done_in_code() {
    #[derive(Debug, Clone, Model)]
    #[allow(dead_code)]
    #[model(table = "lib_loan")]
    struct Loan {
        id: i64,
        #[fk(Book, on_delete = set_null, in_code)]
        book_id: Option<i64>,
        #[fk(Author, on_delete = cascade)]
        author_id: i64,
    }
    let table = zeste::schema::Table::of::<Loan>();
    let book = table
        .columns
        .iter()
        .find(|c| c.name == "book_id")
        .unwrap()
        .references
        .unwrap();
    // What the deletion follows.
    assert_eq!(
        (book.on_delete, book.in_code),
        (zeste::query::OnDelete::SetNull, true)
    );
    // What the database is given: no ON DELETE for the rule done in code,
    // the other one as it is.
    let ddl = zeste::schema::ddl(&[table]);
    let book_key = ddl
        .lines()
        .find(|l| l.contains("FOREIGN KEY (\"book_id\")"))
        .unwrap_or_default()
        .to_owned();
    assert!(
        book_key.contains("REFERENCES") && !book_key.contains("ON DELETE"),
        "{ddl}"
    );
    assert!(ddl.contains("ON DELETE CASCADE"), "{ddl}");
}

/// `#[derive(Parameters)]` and `#[derive(ParamValue)]`: what they read and
/// what they describe.
mod parameters {
    use zeste::api::ApiError;
    use zeste::api::parameters::read_from;
    use zeste::{ParamValue, Parameters};

    #[derive(Debug, Default, Clone, Copy, PartialEq, ParamValue)]
    enum Show {
        #[default]
        False,
        True,
        #[value(name = "only")]
        OnlyThose,
    }

    #[derive(Debug, Parameters)]
    #[parameters(on(list, retrieve))]
    struct Mine {
        /// Which ones.
        #[parameter(default)]
        show: Show,
        #[parameter(default = true, alias = "filtered")]
        filter_relations: bool,
        near: Option<Vec<f64>>,
        #[parameter(present)]
        flat: bool,
    }

    #[test]
    fn read_with_defaults_aliases_and_values() {
        let mine: Mine = read_from("").unwrap();
        assert_eq!(mine.show, Show::False);
        assert!(mine.filter_relations);
        assert_eq!(mine.near, None);

        let mine: Mine = read_from("show=only&filtered=0&near=1.5,2").unwrap();
        assert_eq!(mine.show, Show::OnlyThose);
        assert!(!mine.filter_relations);
        assert_eq!(mine.near, Some(vec![1.5, 2.0]));
        // An empty value is not sent…
        assert_eq!(read_from::<Mine>("show=").unwrap().show, Show::False);
        // … but it is present.
        assert!(!read_from::<Mine>("").unwrap().flat);
        assert!(read_from::<Mine>("flat=").unwrap().flat);
        assert!(read_from::<Mine>("flat=0").unwrap().flat);
    }

    #[test]
    fn a_value_that_does_not_parse_is_named() {
        let Err(ApiError::Validation(errors)) = read_from::<Mine>("show=all&near=x&filtered=maybe")
        else {
            panic!("expected a validation error");
        };
        assert_eq!(
            errors.keys().collect::<Vec<_>>(),
            vec!["filtered", "near", "show"]
        );
    }

    #[test]
    fn described_for_the_document() {
        assert_eq!(
            Mine::NAMES,
            ["show", "filter_relations", "filtered", "near", "flat"]
        );
        assert_eq!(Mine::ON, ["list", "retrieve"]);
        let described: Vec<_> = Mine::describe()
            .into_iter()
            .map(|p| (p.name, p.schema, p.description))
            .collect();
        assert_eq!(described[0].0, "show");
        assert_eq!(
            described[0].1,
            zeste::__private::serde_json::json!({ "type": "string", "enum": ["false", "true", "only"] })
        );
        assert_eq!(described[0].2.as_deref(), Some("Which ones."));
        assert_eq!(described[2].0, "filtered");
        assert_eq!(
            described[2].2.as_deref(),
            Some("The same as `filter_relations`.")
        );
    }
}

/// `options(..)` checked against what the installed plugins read.
mod options {
    use zeste::{Resource, Serializer};

    use super::Book;

    #[derive(Debug, Clone, Serializer)]
    #[serializer(model = Book)]
    pub struct BookOut {
        pub id: Option<i64>,
    }

    #[derive(Resource)]
    #[resource(model = Book, path = "books", out = BookOut, options(cache_ttl = "30", cache_tll = 30, cache_by = "group"))]
    #[rule(anyone)]
    pub struct BookResource;

    #[test]
    fn misspelt_and_mistyped() {
        let app = zeste::Application::new("t", "1")
            .api(zeste::api::Api::new("lib").resource::<BookResource>())
            .with(zeste::cache::Cache::memory());
        let problems = app.option_problems();
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(
            problems[0]
                .starts_with("/books: the option `cache_ttl` is an integer, not Str(\"30\")"),
            "{problems:?}"
        );
        assert!(
            problems[1].starts_with("/books: the option `cache_tll` is read by no plugin of the application (known: cache_ttl, cache_by, cache_by_checked)"),
            "{problems:?}"
        );
        assert!(
            problems[2].starts_with(
                "/books: the option `cache_by` is one of: user, groups, mode, everyone, not Str(\"group\")"
            ),
            "{problems:?}"
        );
    }
}

/// `Tracking` on a resource: the dates are the application's, whatever
/// the client sent, as on a model.
mod tracking {
    use zeste::api::{Behaviour, Ctx};
    use zeste::behaviours::Tracking;
    use zeste::db::jiff::Timestamp;
    use zeste::prelude::*;
    use zeste::{Resource, Serializer};

    #[derive(Debug, Clone, Model)]
    #[model(table = "t_note")]
    #[allow(dead_code)] // read by the derive's code only
    pub struct Note {
        pub id: i64,
        pub created: Timestamp,
        pub updated: Timestamp,
    }

    #[derive(Debug, Clone, Serializer)]
    #[serializer(model = Note)]
    pub struct NoteOut {
        pub id: Option<i64>,
    }

    #[derive(Resource)]
    #[resource(model = Note, path = "notes", out = NoteOut, behaviours(Tracking))]
    #[rule(anyone)]
    pub struct NoteResource;

    #[tokio::test]
    async fn the_dates_sent_are_not_kept() {
        let db = zeste::prelude::Db::connect("postgres://nobody@127.0.0.1:1/none").unwrap();
        let ctx = Ctx::new(db, None);
        let old = "2001-01-01T00:00:00Z".parse::<Timestamp>().unwrap();
        let insert = Insert::<Note>::new()
            .value(Note::created(), old)
            .value(Note::updated(), old);
        let insert = <Tracking as Behaviour<NoteResource>>::creating(&ctx, insert)
            .await
            .unwrap();
        for column in ["created", "updated"] {
            assert_ne!(
                insert.literal(column),
                Some(&zeste::query::Value::from(old)),
                "{column}"
            );
            assert!(insert.sets(column));
        }
        let update = Update::<Note>::new().set(Note::created(), old);
        let current = Note {
            id: 1,
            created: old,
            updated: old,
        };
        let update = <Tracking as Behaviour<NoteResource>>::updating(&ctx, &current, update)
            .await
            .unwrap();
        assert!(!update.sets("created") && update.sets("updated"));
    }
}

/// A many-to-many relation walked from its target (`reverse = …`), and a
/// link table declared twice.
#[allow(dead_code)] // the models are read by the derives' code only
mod m2m_both_sides {
    use zeste::prelude::*;

    #[derive(Debug, Clone, Model)]
    #[model(table = "t_label")]
    pub struct Label {
        pub id: i64,
        pub name: String,
    }

    #[derive(Debug, Clone, Model)]
    #[model(table = "t_article")]
    #[m2m(name = labels, model = Label, through = "t_article_labels", from = "article_id", to = "label_id", reverse = articles)]
    pub struct Article {
        pub id: i64,
        pub title: String,
    }

    /// The same link table, declared again from the label's side.
    #[derive(Debug, Clone, Model)]
    #[model(table = "t_tag2")]
    #[m2m(name = articles, model = Article, through = "t_article_labels", from = "label_id", to = "article_id")]
    pub struct Twice {
        pub id: i64,
    }

    #[test]
    fn walked_from_the_target() {
        use super::sql;
        use LabelArticles as _;
        let q = Query::<Label>::new().filter(Label::articles().any(|a| a.title().eq("Rails")));
        let text = sql(q);
        assert!(
            text.contains(r#""t_article_labels""#)
                && text.contains(r#"."label_id" = "t0"."id""#)
                && text.contains(r#"."article_id""#),
            "{text}"
        );
        // One link table in the schema: the declaring side's.
        assert_eq!(<Label as zeste::query::Schema>::LINKS.len(), 0);
        assert_eq!(<Article as zeste::query::Schema>::LINKS.len(), 1);
    }

    #[test]
    fn declared_twice() {
        let problems = zeste::schema::lint(
            &[
                zeste::schema::Table::of::<Label>(),
                zeste::schema::Table::of::<Article>(),
                zeste::schema::Table::of::<Twice>(),
            ],
            &[],
        );
        assert!(
            problems.iter().any(|p| p.to_string().starts_with(
                "the link table `t_article_labels` is declared by `t_article` and by `t_tag2`"
            )),
            "{problems:?}"
        );
    }
}

/// A key of another SQL type than the key it points to is reported.
#[allow(dead_code)]
mod key_types {
    use zeste::prelude::*;

    #[derive(Debug, Clone, Model)]
    #[model(table = "t_country", pk = "code", manual_key)]
    pub struct Country {
        #[column(max_length = 2)]
        pub code: String,
    }

    #[derive(Debug, Clone, Model)]
    #[model(table = "t_city")]
    pub struct City {
        pub id: i64,
        #[fk(Country, name = country)]
        pub country_code: String,
        #[fk(Country, name = birth)]
        #[column(max_length = 2)]
        pub birth_code: Option<String>,
    }

    #[test]
    fn reported_with_what_to_write() {
        let problems: Vec<String> = zeste::schema::lint(
            &[
                zeste::schema::Table::of::<Country>(),
                zeste::schema::Table::of::<City>(),
            ],
            &[],
        )
        .iter()
        .map(ToString::to_string)
        .collect();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with(
            "t_city.country_code is `text`, and the key it points to, t_country.code, is `character varying(2)`"
        ));
    }
}

/// A unique foreign key has the index of its constraint, and none more.
#[allow(dead_code)]
mod unique_key_index {
    use zeste::prelude::*;

    #[derive(Debug, Clone, Model)]
    #[model(table = "t_person")]
    pub struct Person {
        pub id: i64,
    }

    #[derive(Debug, Clone, Model)]
    #[model(table = "t_passport")]
    pub struct Passport {
        pub id: i64,
        #[fk(Person, name = holder)]
        #[column(unique)]
        pub holder_id: i64,
        #[fk(Person, name = issuer)]
        pub issuer_id: i64,
    }

    #[test]
    fn one_index_for_a_unique_key() {
        let ddl = zeste::schema::ddl(&[
            zeste::schema::Table::of::<Person>(),
            zeste::schema::Table::of::<Passport>(),
        ]);
        assert!(!ddl.contains("t_passport_holder_id_idx"), "{ddl}");
        assert!(ddl.contains("t_passport_issuer_id_idx"), "{ddl}");
        assert!(ddl.contains("UNIQUE"), "{ddl}");
    }
}

/// The prelude's `Json` is a `jsonb` column; `SqlValue` a query's value.
#[allow(dead_code)]
mod prelude_names {
    use zeste::prelude::*;

    #[derive(Debug, Clone, Model)]
    #[model(table = "t_doc")]
    pub struct Doc {
        pub id: i64,
        pub data: Json,
        pub extra: Option<Json>,
    }

    #[test]
    fn json_is_jsonb() {
        let types: Vec<(&str, &str)> = <Doc as zeste::query::Schema>::COLUMN_DEFS
            .iter()
            .map(|c| (c.name, c.sql_type))
            .collect();
        assert_eq!(
            types,
            [("id", "bigint"), ("data", "jsonb"), ("extra", "jsonb")]
        );
        assert!(matches!(SqlValue::Int(3), zeste::query::Value::Int(3)));
    }
}
