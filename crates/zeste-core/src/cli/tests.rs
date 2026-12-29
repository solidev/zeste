use zeste_query::{ColumnDef, OnDelete, Table};

#[test]
fn keys_compared_with_the_rules() {
    static TABLES: &[Table] = &[
        Table::foreign("shop_order", "id", &[]),
        Table::foreign("auth_user", "id", &[]),
        Table::foreign("shop_kind", "id", &[]),
        Table::foreign(
            "shop_item",
            "id",
            &[
                ColumnDef::key("order_id", "shop_order", OnDelete::Cascade),
                ColumnDef::key("owner_id", "auth_user", OnDelete::NoAction),
                ColumnDef::key("kind_id", "shop_kind", OnDelete::Restrict),
                // To a table it does not know: not compared.
                ColumnDef::key("other_id", "shop_other", OnDelete::Cascade),
            ],
        ),
    ];
    let path = std::env::temp_dir().join(format!("zeste-rules-{}.json", std::process::id()));
    std::fs::write(
        &path,
        r#"[["shop_item", "order_id", "shop_order", "id", "CASCADE"],
            ["shop_item", "owner_id", "auth_user", "id", "SET_NULL"],
            ["shop_item", "kind_id", "shop_kind", "id", "PROTECT"],
            ["shop_item", "gone_id", "shop_kind", "id", "SET_DEFAULT"],
            ["shop_item", "other_id", "shop_other", "id", "SET_NULL"]]"#,
    )
    .unwrap();
    let disagree = super::rules::rules_check(TABLES, path.to_str().unwrap()).unwrap();
    std::fs::remove_file(&path).unwrap();
    // Agreeing keys, and a key the file does not have: nothing said.
    assert_eq!(
        disagree,
        [
            "shop_item.owner_id: on_delete = no_action in the models, set_null in the rules (SET_NULL)"
        ]
    );
}

#[test]
fn the_domains_of_a_database() {
    use zeste_query::{ColumnDef, Table};
    static ID: &[ColumnDef] = &[];
    let table = |name: &'static str, database: &'static str| Table {
        database,
        ..Table::new(name, ID)
    };
    let main = super::migrations::Domain::new("main", "m", vec![table("a", "default")]);
    let stats = super::migrations::Domain::new("stats", "s", vec![table("b", "stats")]);
    let mixed = super::migrations::Domain::new(
        "mixed",
        "x",
        vec![table("c", "default"), table("d", "stats")],
    );
    let domains = [main, stats];
    let names = |database: &str| -> Vec<String> {
        super::of_database(&domains, database)
            .unwrap()
            .iter()
            .map(|d| d.name.clone())
            .collect()
    };
    assert_eq!(names("default"), ["main"]);
    assert_eq!(names("stats"), ["stats"]);
    assert!(super::of_database(&domains, "nowhere").is_err());
    // A domain mixing two databases is refused.
    let clashes = super::migrations::clashes(&[mixed]);
    assert!(
        clashes
            .iter()
            .any(|c| c.contains("several databases (default, stats)")),
        "{clashes:?}"
    );
}

#[test]
fn database_urls_by_name() {
    let options = |args: &[&str]| {
        super::Options::parse(&args.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>()).unwrap()
    };
    assert_eq!(options(&[]).target(), "default");
    assert_eq!(options(&["--to", "stats"]).target(), "stats");
    assert_eq!(options(&["--to=stats"]).target(), "stats");
    let mut given = options(&["--to", "stats", "--database", "postgres://x/y"]);
    assert_eq!(given.database().unwrap(), "postgres://x/y");
    // SAFETY: a variable of this test's own.
    unsafe { std::env::remove_var("DATABASE_URL_ZESTE_TEST_NONE") };
    let error = options(&["--to", "zeste-test-none"])
        .database()
        .unwrap_err()
        .to_string();
    assert!(error.contains("DATABASE_URL_ZESTE_TEST_NONE"), "{error}");
    assert!(options(&["--to", "stats"]).every_database().is_err());
}

#[tokio::test]
async fn an_application_command_is_given_what_a_plugin_command_is() {
    use std::sync::{Arc, Mutex};
    let seen = Arc::new(Mutex::new(Vec::new()));
    let cli = {
        let seen = seen.clone();
        super::Cli::new(crate::Application::new("t", "1")).command(
            "probe",
            "probes",
            async move |cmd: zeste_api::CommandInput| {
                let url = cmd.database_url().map(str::to_owned).unwrap_or_default();
                seen.lock().unwrap().push((cmd.args.clone(), url));
                Ok(())
            },
        )
    };
    let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    cli.run(&args(&["probe", "a", "--database", "postgres://x/y", "b"]))
        .await
        .unwrap();
    // SAFETY: a variable of this test's own.
    unsafe { std::env::remove_var("DATABASE_URL_ZESTE_PROBE") };
    // No database named: a command that does not ask for one runs.
    cli.run(&args(&["probe", "--to", "zeste-probe"]))
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0], (args(&["a", "b"]), "postgres://x/y".to_owned()));
    assert_eq!(seen[1], (Vec::new(), String::new()));
}

#[test]
fn a_long_description_is_wrapped_under_itself() {
    let about = "run a job now, here, in the process that was started, and print how it went, \
                 with its notes and its error";
    let text = super::usage::described("jobs-run", about);
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.len() > 1, "{text}");
    assert!(lines.iter().all(|l| l.len() <= 100), "{text}");
    assert!(lines[0].starts_with("  jobs-run "));
    assert!(lines[1].starts_with(&" ".repeat(45)) && !lines[1][45..].starts_with(' '));
    assert_eq!(
        super::usage::described("short", "one line"),
        format!("  {:<43}one line\n", "short")
    );
}

/// `DATABASE_REPLICA_URLS`: the default database's replicas, for `serve`.
#[test]
fn replicas_from_the_environment() {
    use zeste_db::{Cluster, Db};
    let primary = || Cluster::new(Db::connect("postgres://zeste@localhost/a").unwrap());
    let urls = "postgres://zeste@r1/a, postgres://zeste@r2/a";
    let cluster = super::serve::with_replicas(primary(), urls).unwrap();
    assert_eq!(cluster.replica_count(), 2);
    assert_eq!(
        super::serve::with_replicas(primary(), "")
            .unwrap()
            .replica_count(),
        0
    );
    let wrong = super::serve::with_replicas(primary(), "not a url")
        .err()
        .unwrap();
    assert!(
        wrong.to_string().starts_with("DATABASE_REPLICA_URLS: "),
        "{wrong}"
    );
}

/// A database that does not answer is said before the application's
/// server runs (`others`), never as migrations not applied (`pending`,
/// said by zeste's server once an application's own `serve` has migrated).
#[tokio::test]
async fn a_database_that_does_not_answer_is_said_before_serving() {
    let nowhere = zeste_db::Db::connect("postgres://zeste:zeste@127.0.0.1:9/none").unwrap();
    let found = super::database::Found::of(&nowhere, &[]).await;
    assert_eq!(found.others.len(), 1);
    assert!(found.others[0].starts_with("the database does not answer"));
    assert!(found.pending.is_none());
}
