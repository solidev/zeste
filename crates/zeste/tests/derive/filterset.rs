//! `#[derive(FilterSet)]`: the filters it reads from a query string, and the SQL.

use zeste::FilterSet;
use zeste::api::{ApiError, QueryParams};
use zeste::prelude::*;

use super::{Book, request, sql};

fn thick(q: Query<Book>, min_pages: i64) -> Query<Book> {
    q.filter(Book::pages().ge(min_pages))
}

fn by_authors(q: Query<Book>, names: &[String]) -> Query<Book> {
    q.filter(Book::author().name().in_(names.iter().cloned()))
}

fn titled(q: Query<Book>, title: &str) -> Query<Book> {
    q.filter(Book::title().ilike(format!("%{title}%")))
}

#[derive(Debug, Default, FilterSet)]
#[filterset(model = Book)]
struct BookFilters {
    // Scalars compare with `eq` by default, lists with `in`.
    #[filter(path = Book::type_(), name = "type")]
    kind: Option<String>,
    #[filter(path = Book::author_id(), alias = "author", alias = "writer")]
    authors: Option<Vec<i64>>,
    #[filter(path = Book::pages(), lookup = lt)]
    max_pages: Option<i64>,
    #[filter(path = Book::keywords(), lookup = contains)]
    keywords: Option<Vec<String>>,
    // Methods: a number by value, a list and a string lent.
    #[filter(method = thick)]
    thick: Option<i64>,
    #[filter(method = by_authors)]
    author_names: Option<Vec<String>>,
    #[filter(method = titled)]
    title: Option<String>,
}

fn filtered(query: &str) -> Result<String, ApiError> {
    let params = QueryParams::parse(query);
    let mut parser = zeste::__private::raw_parser(&params);
    let filters = BookFilters::parse(&mut parser);
    parser.finish()?;
    Ok(sql(filters.apply(Query::new(), &params, &request(None))))
}

#[test]
fn no_parameter_no_condition() {
    assert!(!filtered("").unwrap().contains("WHERE"));
    assert!(
        !filtered("type=&authors=&unrelated=1")
            .unwrap()
            .contains("WHERE")
    );
}

#[test]
fn every_kind_of_filter() {
    insta::assert_snapshot!(
        filtered(
            "type=novel&writer=1,2&max_pages=300&keywords=sea,classic\
                 &thick=100&author_names=Verne,Hugo&title=island"
        )
        .unwrap()
    );
}

/// A method with `ctx` sees the request: here, who asks. With `params`
/// too, the filters' parameters come first.
#[test]
fn a_filter_reads_the_request() {
    fn mine(q: Query<Book>, value: bool, ctx: &zeste::api::Ctx) -> Query<Book> {
        match ctx.user.as_ref() {
            Some(user) if value && !user.is_staff => q.filter(Book::author_id().eq(user.id)),
            _ => q,
        }
    }
    fn longer(q: Query<Book>, value: i64, filters: &Mine, ctx: &zeste::api::Ctx) -> Query<Book> {
        // Another filter's value, read with the others.
        let pages = value + filters.extra.unwrap_or(0);
        match ctx.user {
            Some(_) => q.filter(Book::pages().gt(pages)),
            None => q,
        }
    }
    #[derive(Debug, Default, FilterSet)]
    #[filterset(model = Book)]
    struct Mine {
        #[filter(method = mine, ctx)]
        mine: Option<bool>,
        #[filter(method = longer, filters, ctx)]
        longer: Option<i64>,
        /// Read by `longer`; filters nothing by itself.
        #[filter(method = unchanged)]
        extra: Option<i64>,
    }
    fn unchanged(q: Query<Book>, _: i64) -> Query<Book> {
        q
    }
    let user = |is_staff| zeste::api::Identity {
        id: 7.into(),
        is_superuser: false,
        is_staff,
        groups: Vec::new(),
        group_ids: Default::default(),
        data: None,
        scope: None,
    };
    let run = |query: &str, who: Option<zeste::api::Identity>| {
        let params = QueryParams::parse(query);
        let mut parser = zeste::__private::raw_parser(&params);
        let filters = Mine::parse(&mut parser);
        parser.finish().unwrap();
        filters
            .apply(Query::new(), &params, &request(who))
            .to_sql()
            .unwrap()
    };
    let text = run("mine=1", Some(user(false))).to_string();
    assert!(
        text.contains(r#""t0"."author_id" = CAST($1 AS bigint)"#),
        "{text}"
    );
    assert!(
        !run("mine=1", Some(user(true)))
            .to_string()
            .contains("WHERE")
    );
    assert!(!run("mine=1", None).to_string().contains("WHERE"));
    let text = run("longer=100&extra=20", Some(user(false)));
    assert!(
        text.to_string()
            .contains(r#""t0"."pages" > CAST($1 AS bigint)"#),
        "{text:?}"
    );
    assert!(!run("longer=100", None).to_string().contains("WHERE"));
}

/// Django's case-insensitive lookups, as Django writes them on
/// PostgreSQL.
#[test]
fn case_insensitive_lookups() {
    #[derive(Debug, Default, FilterSet)]
    #[filterset(model = Book)]
    struct Insensitive {
        #[filter(path = Book::type_(), lookup = iexact)]
        r#type: Option<String>,
        #[filter(path = Book::title(), lookup = icontains)]
        title: Option<String>,
        #[filter(path = Book::title(), lookup = istartswith)]
        starts: Option<String>,
    }
    let params = QueryParams::parse("type=Novel&title=50%25&starts=L_");
    let mut parser = zeste::__private::raw_parser(&params);
    let filters = Insensitive::parse(&mut parser);
    parser.finish().unwrap();
    let query = filters
        .apply(Query::new(), &params, &request(None))
        .to_sql()
        .unwrap();
    let text = query.to_string();
    assert!(text.contains(r#"upper("t0"."type") = upper($1)"#), "{text}");
    assert!(
        text.contains(r#"upper("t0"."title") LIKE upper($2)"#),
        "{text}"
    );
    assert!(
        text.contains(r#"upper("t0"."title") LIKE upper($3)"#),
        "{text}"
    );
    // The wildcards a client sends are plain.
    let values = format!("{:?}", query.params);
    assert!(
        values.contains(r#""%50\\%%""#) && values.contains(r#""L\\_%""#),
        "{values}"
    );
}

/// Django's case-sensitive lookups (`LIKE`), and `iendswith`; each says
/// what it keeps in the OpenAPI document.
#[test]
fn case_sensitive_lookups() {
    #[derive(Debug, Default, FilterSet)]
    #[filterset(model = Book)]
    struct Sensitive {
        #[filter(path = Book::title(), lookup = contains)]
        title: Option<String>,
        #[filter(path = Book::title(), lookup = startswith)]
        starts: Option<String>,
        #[filter(path = Book::title(), lookup = endswith)]
        ends: Option<String>,
        #[filter(path = Book::title(), lookup = iendswith)]
        iends: Option<String>,
    }
    let params = QueryParams::parse("title=Sea&starts=L_&ends=end&iends=END");
    let mut parser = zeste::__private::raw_parser(&params);
    let filters = Sensitive::parse(&mut parser);
    parser.finish().unwrap();
    let query = filters
        .apply(Query::new(), &params, &request(None))
        .to_sql()
        .unwrap();
    let text = query.to_string();
    for n in 1..=3 {
        assert!(
            text.contains(&format!(r#""t0"."title" LIKE ${n}"#)),
            "{text}"
        );
    }
    assert!(
        text.contains(r#"upper("t0"."title") LIKE upper($4)"#),
        "{text}"
    );
    let values = format!("{:?}", query.params);
    assert!(
        values.contains(r#""%Sea%""#) && values.contains(r#""L\\_%""#),
        "{values}"
    );
    assert!(values.contains(r#""%end""#) && values.contains(r#""%END""#));
    let described: Vec<_> = Sensitive::parameters()
        .into_iter()
        .filter_map(|p| p.description)
        .collect();
    assert_eq!(
        described,
        [
            "The objects whose `title` contains this text.",
            "The objects whose `title` starts with this text.",
            "The objects whose `title` ends with this text.",
            "The objects whose `title` ends with this text, whatever the case.",
        ]
    );
}

#[test]
fn the_field_type_decides_the_parsing() {
    let Err(ApiError::Validation(errors)) = filtered("max_pages=many&author=1,x&thick=2") else {
        panic!("expected validation errors");
    };
    // The error is reported under the name the request used.
    assert_eq!(
        errors.keys().collect::<Vec<_>>(),
        vec!["author", "max_pages"]
    );
}
