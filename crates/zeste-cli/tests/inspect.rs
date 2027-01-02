//! `zeste inspect` from a database to a project, and back: the sample's
//! migrations build a schema; its plan is written and applied unedited into
//! a new project; the project builds, its migrations are made, every check
//! of the round trip finds nothing, and the sample's rows are read and
//! written back through the models, and through the API it writes over
//! them.
//!
//! Slow, as the project test: it runs only with `ZESTE_CLI_E2E=1`, and needs
//! `ZESTE_TEST_DATABASE_URL`. The build goes to `target/e2e`.

use std::path::{Path, PathBuf};
use std::process::Command;

const SOURCE: &str = "zeste_cli_inspect";
/// An old application's database, read beside the application's own.
const OLD: &str = "zeste_cli_inspect_old";

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn in_schema(url: &str, schema: &str) -> String {
    let separator = if url.contains('?') { '&' } else { '?' };
    format!("{url}{separator}options=-csearch_path%3D{schema},public")
}

fn run(command: &mut Command) -> String {
    let output = command.output().expect("it runs");
    let out = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "{command:?}:\n{out}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    out
}

fn zeste(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_zeste"));
    command
        .current_dir(dir)
        .env("CARGO_TARGET_DIR", checkout().join("target/e2e"));
    command
}

/// The plan with `booking`'s tables and `fleet_wagon` left out, for later.
fn later(plan: &str) -> String {
    let is_later = |line: &str| line.starts_with("booking_") || line.starts_with("fleet_wagon ");
    let mut out = String::new();
    let mut skipped = Vec::new();
    let mut in_tables = false;
    for line in plan.lines() {
        if line.starts_with('[') {
            in_tables = line == "[tables]";
        }
        if in_tables && is_later(line) {
            let table = line.split_whitespace().next().unwrap();
            skipped.push(format!("{table} = \"later\""));
            continue;
        }
        out.push_str(line);
        out.push('\n');
        if line == "[skip]" {
            for line in skipped.drain(..) {
                out.push_str(&line);
                out.push('\n');
            }
        }
    }
    assert!(skipped.is_empty(), "the plan has a [skip] after [tables]");
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn a_database_to_a_project_and_back() {
    if std::env::var("ZESTE_CLI_E2E").is_err() {
        eprintln!("ZESTE_CLI_E2E not set: the inspect test is skipped");
        return;
    }
    // Asked for (ZESTE_CLI_E2E) and without a database: it fails.
    let Some(url) = zeste_db::testing::database_url() else {
        return;
    };
    // The source: the sample's schema, built by its migrations.
    let db = zeste_db::Db::connect_fresh_schema(&url, SOURCE)
        .await
        .expect("a schema of its own");
    db.batch_execute(
        "SELECT pg_advisory_xact_lock(7226392130127071);
         CREATE EXTENSION IF NOT EXISTS unaccent WITH SCHEMA public;",
    )
    .await
    .unwrap();
    let source = in_schema(&url, SOURCE);
    run(Command::new(env!("CARGO"))
        .args(["run", "-q", "-p", "sample", "--", "migrate"])
        .current_dir(checkout())
        .env("DATABASE_URL", &source));
    db.batch_execute(include_str!("../../../sample/seed.sql"))
        .await
        .expect("the sample's rows");
    // A column's comment: the field's doc comment in the model written.
    db.batch_execute("COMMENT ON COLUMN network_station.city IS 'Where it is: the city''s name.'")
        .await
        .expect("a comment");

    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("inspect");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();

    // 1. The plan, then the project.
    let plan = run(zeste(&root).args(["inspect", &source, "--schema", SOURCE]));
    assert!(
        plan.contains("accounts_user_groups = { model = \"UserGroups\", m2m = \"User.groups\" }")
    );
    assert!(plan.contains("zeste_migrations = \"zeste's record of the migrations applied\""));
    // First without `booking` (a whole domain) and `fleet_wagon` (a table
    // of a domain that is written): they are added to the project after.
    std::fs::write(root.join("inspect.toml"), later(&plan)).unwrap();
    run(zeste(&root)
        .args([
            "inspect",
            &source,
            "--schema",
            SOURCE,
            "--apply",
            "inspect.toml",
        ])
        .args(["--new", "railway", "--zeste"])
        .arg(checkout()));
    let project = root.join("railway");
    assert!(!project.join("crates/booking").exists());
    // What is left out and a deletion reaches: foreign tables, given to
    // the application. A wagon goes with its train (the database's
    // `ON DELETE CASCADE`), a reservation with its journey, and through
    // the wagon.
    let foreign_lib = project.join("crates/foreign/foreign-tables/src/lib.rs");
    let foreign = std::fs::read_to_string(&foreign_lib).unwrap();
    assert!(
        foreign.contains("ColumnDef::key(\"train_id\", \"fleet_train\", OnDelete::Cascade)"),
        "{foreign}"
    );
    assert!(
        foreign.contains("ColumnDef::key(\"wagon_id\", \"fleet_wagon\", OnDelete::Restrict)"),
        "{foreign}"
    );
    let app_lib = std::fs::read_to_string(project.join("app/src/lib.rs")).unwrap();
    assert!(
        app_lib.contains(".foreign_tables(foreign_tables::tables())"),
        "{app_lib}"
    );
    // The application's own edit of a domain's lib.rs, which the second
    // apply keeps.
    let fleet_lib = project.join("crates/fleet/fleet-models/src/lib.rs");
    let edited = format!(
        "{}\n/// The application's own.\npub const KEPT: bool = true;\n",
        std::fs::read_to_string(&fleet_lib).unwrap()
    );
    std::fs::write(&fleet_lib, &edited).unwrap();
    // 1b. The whole plan, applied to the project: only what it does not have.
    std::fs::write(root.join("inspect.toml"), &plan).unwrap();
    let added = run(zeste(&project).args([
        "inspect",
        &source,
        "--schema",
        SOURCE,
        "--apply",
        "../inspect.toml",
    ]));
    assert!(
        added.contains("wrote crates/fleet/fleet-models/src/wagon.rs"),
        "{added}"
    );
    assert!(!added.contains("NOT edited"), "{added}");
    // Everything modelled now: no foreign table left.
    let foreign = std::fs::read_to_string(&foreign_lib).unwrap();
    assert!(!foreign.contains("Table::foreign("), "{foreign}");
    // 1c. The first plan again: `fleet_wagon` and `booking`'s tables are
    // in its `[skip]`, and the project models them now. A table a model
    // describes is not foreign, whichever section of the plan has it.
    std::fs::write(root.join("inspect.toml"), later(&plan)).unwrap();
    run(zeste(&project).args([
        "inspect",
        &source,
        "--schema",
        SOURCE,
        "--apply",
        "../inspect.toml",
    ]));
    let foreign = std::fs::read_to_string(&foreign_lib).unwrap();
    assert!(!foreign.contains("Table::foreign("), "{foreign}");
    std::fs::write(root.join("inspect.toml"), &plan).unwrap();
    let fleet = std::fs::read_to_string(&fleet_lib).unwrap();
    assert!(fleet.contains("pub const KEPT: bool = true;"), "{fleet}");
    assert!(fleet.contains("pub use wagon::*;") && fleet.contains("Table::of::<Wagon>()"));
    assert!(
        project
            .join("crates/booking/booking-models/src/lib.rs")
            .is_file()
    );
    let models =
        std::fs::read_to_string(project.join("crates/network/network-models/src/station.rs"))
            .unwrap();
    assert!(
        models.contains("    /// Where it is: the city's name.\n"),
        "the column's comment"
    );
    // A JSON column: any JSON, and how to type it.
    assert!(
        models.contains(
            "    // any JSON: type it, Json<T> with #[zeste::json] on T (zeste inspect json TABLE.COLUMN drafts T)\n"
        ),
        "{models}"
    );
    assert!(models.contains("    pub facilities: Json,\n"), "{models}");
    // Its draft, from its rows.
    let draft = run(zeste(&root)
        .args(["inspect", "json", "network_station.facilities"])
        .env("DATABASE_URL", &source));
    assert!(
        draft.contains("pub struct NetworkStationFacilities {"),
        "{draft}"
    );
    assert!(
        draft.contains("    pub languages: Option<Vec<String>>,"),
        "{draft}"
    );

    // 2. It builds; 3. its migrations.
    assert!(run(zeste(&project).arg("doctor")).contains("Nothing to report."));
    run(zeste(&project).arg("make"));
    assert!(run(zeste(&project).arg("check")).contains("Every model has its migration."));

    // 4. The models are the source.
    let database = ["--database", source.as_str()];
    assert!(run(zeste(&project).arg("dbcheck").args(database)).contains("tables and columns"));
    assert!(run(zeste(&project).arg("constraints").args(database)).contains("0 differences."));

    // 5 and 6. The migrations are the models, and the source.
    let verified = run(zeste(&project).args([
        "verify",
        "--database",
        &url,
        "--against",
        &source,
        "--schema",
        SOURCE,
    ]));
    assert!(
        verified.contains("21 tables compared with the source"),
        "{verified}"
    );
    assert!(verified.contains("what they build is the database the models were written from"));

    // 7. The models read the rows, and write them back the same.
    let copied = run(Command::new(env!("CARGO"))
        .args(["test", "-q", "-p", "app", "--", "--nocapture"])
        .current_dir(&project)
        .env("CARGO_TARGET_DIR", checkout().join("target/e2e"))
        .env("ZESTE_INSPECT_SOURCE", &source)
        .env("ZESTE_INSPECT_REBUILD", &url));
    assert!(copied.contains("rows read from 21 tables"), "{copied}");
    assert!(
        copied.contains("rows copied from 21 tables and read back the same"),
        "{copied}"
    );
    assert!(
        copied.contains("rows created, changed and deleted through 21 resources"),
        "{copied}"
    );

    // 8. Another database, beside the application's own.
    another_database(&url, &project).await;
}

/// The models of an old application's database, in the project: read by
/// name, never migrated, without an API; a table named as one of the
/// application's is another table.
async fn another_database(url: &str, project: &Path) {
    let db = zeste_db::Db::connect_fresh_schema(url, OLD)
        .await
        .expect("a schema of its own");
    db.batch_execute(
        "CREATE TABLE old_article (id bigserial PRIMARY KEY, title text NOT NULL);
         CREATE TABLE fleet_train (id bigserial PRIMARY KEY, name text NOT NULL,
             article_id bigint REFERENCES old_article (id));
         CREATE INDEX fleet_train_both ON fleet_train (article_id, name);
         CREATE INDEX fleet_train_name ON fleet_train (name);
         INSERT INTO old_article (title) VALUES ('one'), ('two');
         INSERT INTO fleet_train (name, article_id) VALUES ('three', 1);",
    )
    .await
    .unwrap();
    let source = in_schema(url, OLD);
    let plan = run(zeste(project).args(["inspect", &source, "--schema", OLD]))
        .replace("\"fleet\"", "\"old\"")
        .replace("[databases]\n", "[databases]\nold = \"old-site\"\n");
    std::fs::write(project.join("old.toml"), &plan).unwrap();
    let app_lib = project.join("app/src/lib.rs");
    let before = std::fs::read_to_string(&app_lib).unwrap();
    run(zeste(project).args(["inspect", &source, "--schema", OLD, "--apply", "old.toml"]));
    assert_eq!(std::fs::read_to_string(&app_lib).unwrap(), before);
    let krate = project.join("crates/old/old-models");
    let train = std::fs::read_to_string(krate.join("src/train.rs")).unwrap();
    assert!(
        train.contains("#[model(table = \"fleet_train\", database = \"old-site\""),
        "{train}"
    );
    // A `bigserial` key is a plain one: the database numbers it.
    assert!(
        !train.contains("manual_key") && !train.contains("nextval"),
        "{train}"
    );
    assert!(
        train.contains("#[allow(clippy::duplicated_attributes)]"),
        "{train}"
    );
    assert!(!project.join("crates/old/old-api").exists());

    assert!(run(zeste(project).arg("doctor")).contains("Nothing to report."));
    assert!(run(zeste(project).arg("check")).contains("Every model has its migration."));
    let read = run(Command::new(env!("CARGO"))
        .args(["test", "-q", "-p", "old-models", "--", "--nocapture"])
        .current_dir(project)
        .env("CARGO_TARGET_DIR", checkout().join("target/e2e"))
        .env("ZESTE_INSPECT_SOURCE_OLD_SITE", &source));
    assert!(read.contains("3 rows read from 2 tables"), "{read}");
}
