//! A project made by the tool, from `zeste new` to a request: it builds
//! against this checkout, passes `check`, is migrated and serves; then a
//! domain, a layer, a model and a resource are added, migrated and read.
//!
//! It builds a whole project (zeste and a web framework), so it is slow: it
//! runs only with `ZESTE_CLI_E2E=1`, and needs `ZESTE_TEST_DATABASE_URL`
//! (it works in a schema of its own). The build goes to `target/e2e`,
//! shared from one run to the next.
#![cfg(unix)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const SCHEMA: &str = "zeste_cli_e2e";

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct Project {
    dir: PathBuf,
    database: String,
}

impl Project {
    fn zeste(&self, args: &[&str]) -> String {
        let output = self.command(args).output().expect("zeste runs");
        let out = String::from_utf8_lossy(&output.stdout).into_owned();
        assert!(
            output.status.success(),
            "zeste {}:\n{out}\n{}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
        out
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_zeste"));
        command
            .args(args)
            .current_dir(&self.dir)
            .env("CARGO_TARGET_DIR", checkout().join("target/e2e"))
            .env("DATABASE_URL", &self.database);
        command
    }
}

/// Stops the server when the test ends, passed or not. `zeste serve` runs
/// `cargo run`, which runs the application: they are a process group of
/// their own, and the whole group is stopped (killing `zeste` alone would
/// leave the application serving).
struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = Command::new("kill")
            .args(["-TERM", "--", &format!("-{}", self.0.id())])
            .status();
        // Never hang the test on it: a few seconds, then by force.
        let start = Instant::now();
        while matches!(self.0.try_wait(), Ok(None)) {
            if start.elapsed() > Duration::from_secs(10) {
                let _ = Command::new("kill")
                    .args(["-KILL", "--", &format!("-{}", self.0.id())])
                    .status();
                let _ = self.0.wait();
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn get(bind: &str, path: &str) -> Option<(u16, String)> {
    request(bind, "GET", path, None)
}

fn request(bind: &str, method: &str, path: &str, body: Option<&str>) -> Option<(u16, String)> {
    let mut stream = TcpStream::connect(bind).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .ok()?;
    let body = body.unwrap_or("");
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {bind}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .ok()?;
    let mut response = String::new();
    stream.read_to_string(&mut response).ok()?;
    let status = response.split(' ').nth(1)?.parse().ok()?;
    let body = response.split("\r\n\r\n").nth(1).unwrap_or("").to_owned();
    Some((status, body))
}

/// Serves the project, and waits for it to answer (the first run builds).
fn serve(project: &Project, bind: &str) -> Server {
    let server = Server(
        project
            .command(&["serve", "--bind", bind])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .expect("serve"),
    );
    let start = Instant::now();
    while get(bind, "/").is_none() {
        assert!(
            start.elapsed() < Duration::from_secs(600),
            "the server did not start"
        );
        std::thread::sleep(Duration::from_millis(300));
    }
    server
}

fn database(url: &str) -> String {
    let separator = if url.contains('?') { '&' } else { '?' };
    format!("{url}{separator}options=-csearch_path%3D{SCHEMA}")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_from_new_to_a_request() {
    if std::env::var("ZESTE_CLI_E2E").is_err() {
        eprintln!("ZESTE_CLI_E2E not set: the project test is skipped");
        return;
    }
    // Asked for (ZESTE_CLI_E2E) and without a database: it fails.
    let Some(url) = zeste_db::testing::database_url() else {
        return;
    };
    zeste_db::Db::connect_fresh_schema(&url, SCHEMA)
        .await
        .expect("a schema of its own");

    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("e2e");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let new = Command::new(env!("CARGO_BIN_EXE_zeste"))
        .args(["new", "railway", "--domain", "network", "--zeste"])
        .arg(checkout())
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(
        new.status.success(),
        "{}",
        String::from_utf8_lossy(&new.stderr)
    );
    let project = Project {
        dir: root.join("railway"),
        database: database(&url),
    };

    // Step 4: it builds, passes check, is migrated, serves.
    assert!(
        project
            .zeste(&["check"])
            .contains("Every model has its migration.")
    );
    assert!(project.zeste(&["migrate"]).contains("Nothing to apply."));
    {
        let _server = serve(&project, "127.0.0.1:18741");
        let (status, _) = get("127.0.0.1:18741", "/nothing").unwrap();
        assert_eq!(status, 404);
    }

    // Step 5: one of each, made, migrated, read.
    project.zeste(&["add", "domain", "fleet"]);
    project.zeste(&["add", "layer", "fleet", "ops"]);
    project.zeste(&[
        "add",
        "model",
        "fleet",
        "Train",
        "number:i32",
        "name:String",
        "commissioned:Option<Date>",
    ]);
    // A length on the model, by hand: the resource's input repeats it.
    let models = project.dir.join("crates/fleet/fleet-models/src/train.rs");
    let text = std::fs::read_to_string(&models).unwrap();
    std::fs::write(
        &models,
        text.replace(
            "    pub name: String,",
            "    #[column(max_length = 40)]\n    pub name: String,",
        ),
    )
    .unwrap();
    let added = project.zeste(&["add", "resource", "fleet", "Train"]);
    assert!(added.contains("signs nobody in"), "{added}");
    // Open, for the test: the rule is said, not found.
    let views = project
        .dir
        .join("crates/fleet/fleet-api/src/trains/views.rs");
    let text = std::fs::read_to_string(&views).unwrap();
    std::fs::write(&views, text.replace("#[rule(staff)]", "#[rule(anyone)]")).unwrap();

    assert!(project.zeste(&["make"]).contains("fleet 0001_initial"));
    assert!(
        project
            .zeste(&["check"])
            .contains("Every model has its migration.")
    );
    assert!(
        project
            .zeste(&["migrate"])
            .contains("applied fleet 0001_initial")
    );
    assert!(project.zeste(&["doctor"]).contains("Nothing to report."));
    let routes = project.zeste(&["routes"]);
    assert!(routes.contains("/trains/{id}"), "{routes}");

    let bind = "127.0.0.1:18742";
    let _server = serve(&project, bind);
    let (status, body) = request(
        bind,
        "POST",
        "/trains",
        Some(r#"{"number": 7, "name": "Le Mistral", "commissioned": "1950-05-15"}"#),
    )
    .unwrap();
    assert_eq!(status, 201, "{body}");
    let long = "x".repeat(41);
    let (status, body) = request(
        bind,
        "POST",
        "/trains",
        Some(&format!(r#"{{"number": 8, "name": "{long}"}}"#)),
    )
    .unwrap();
    assert_eq!(status, 400, "{body}");
    assert!(body.contains(r#""name""#), "{body}");
    let (status, body) = get(bind, "/trains").unwrap();
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("Le Mistral"), "{body}");
    assert!(body.contains("1950-05-15"), "{body}");

    // Step 6: the project's own tests, as `zeste new` wrote them: the
    // checks, and the migrations applied to a schema of their own.
    let tests = |reachable: bool| {
        let mut cargo = Command::new(env!("CARGO"));
        cargo
            .args(["test", "--workspace", "--test", "schema"])
            .current_dir(&project.dir)
            .env("CARGO_TARGET_DIR", checkout().join("target/e2e"))
            .env_remove("ZESTE_TEST_SKIP_DATABASE")
            .env("ZESTE_TEST_DATABASE_URL", &url);
        if !reachable {
            // An address nothing answers at.
            cargo.env(
                "ZESTE_TEST_DATABASE_URL",
                "postgres://nobody@127.0.0.1:1/none",
            );
        }
        let output = cargo.output().expect("cargo runs");
        (
            output.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        )
    };
    let (passed, said) = tests(true);
    assert!(passed, "{said}");
    assert!(said.contains("test result: ok. 3 passed"), "{said}");
    // A database that does not answer is a failure, not a pass.
    let (passed, said) = tests(false);
    assert!(!passed, "{said}");
}
