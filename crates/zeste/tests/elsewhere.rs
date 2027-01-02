//! A model of a table that another crate describes (`elsewhere`): queried
//! as any model, never migrated here, compared by `zeste check`.

use zeste::migrations::{Domain, misplaced};
use zeste::prelude::*;
use zeste::schema::Table;

mod article {
    use super::*;

    #[derive(Debug, Clone, Model)]
    #[model(table = "article_article")]
    pub struct Article {
        pub id: ArticleId,
        #[column(max_length = 200)]
        pub title: String,
        #[column(max_length = 200)]
        pub subtitle: Option<String>,
    }
}

mod tag {
    use super::*;

    /// The articles' keys, and nothing else.
    #[derive(Debug, Clone, Model)]
    #[model(table = "article_article", elsewhere)]
    pub struct ArticleKey {
        pub id: ArticleKeyId,
    }

    /// What drifted.
    #[derive(Debug, Clone, Model)]
    #[model(table = "article_article", elsewhere)]
    pub struct Drifted {
        pub id: DriftedId,
        pub title: i32,
        #[column(max_length = 200)]
        pub subtitle: String,
        #[column(max_length = 20)]
        pub code: String,
    }

    #[derive(Debug, Clone, Model)]
    #[model(table = "article_articel", elsewhere)]
    pub struct Misspelt {
        pub id: MisspeltId,
    }
}

fn article() -> Domain {
    Domain::new("article", "a", vec![Table::of::<article::Article>()])
}

fn tag() -> Domain {
    Domain::new("tag", "t", vec![])
}

/// Its key is the other crate's: the same type, by the table's name.
#[test]
fn a_query_as_any_other() {
    let ids: Vec<article::ArticleId> = vec![article::ArticleId::new(3), article::ArticleId::new(4)];
    let query = Query::<tag::ArticleKey>::new()
        .filter(tag::ArticleKey::id().in_(ids))
        .select(tag::ArticleKey::id());
    assert!(query.to_sql().unwrap().text.contains("article_article"));
}

#[test]
fn compared_with_the_table() {
    let given = tag().elsewhere::<tag::ArticleKey>();
    assert!(given.tables.is_empty());
    assert_eq!(misplaced(&[given, article()]), Vec::<String>::new());

    let wrong = tag()
        .elsewhere::<tag::Drifted>()
        .elsewhere::<tag::Misspelt>();
    assert_eq!(
        misplaced(&[article(), wrong]),
        [
            "tag: the model `elsewhere` of article_article has title of type integer, and the \
             table character varying(200)",
            "tag: the model `elsewhere` of article_article has subtitle never null, and the \
             table lets it be: write an `Option`",
            "tag: the model `elsewhere` of article_article has a column code, which the table \
             has not",
            "tag: the model `elsewhere` of article_articel reads a table no model of the \
             application has",
        ]
    );
}
