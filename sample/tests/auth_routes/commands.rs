//! The commands `createsuperuser` and `changepassword`.

use super::*;

// ANCHOR: commands
#[zeste::test(app = railway(), seed = "../../seed.sql")]
async fn createsuperuser_without_input(t: Test) {
    let made = t
        .command(
            "createsuperuser",
            [
                "--noinput",
                "--username",
                "admin",
                "--email",
                "admin@railway.example",
            ],
        )
        .variable("ZESTE_SUPERUSER_PASSWORD", "admin-password")
        .await;
    assert_eq!(made, Ok(()));
    let admin = t.client().sign_in("admin", "admin-password").await;
    let me = admin.get("/auth/me").await.json();
    assert_eq!(me["email"], "admin@railway.example");
    // ANCHOR_END: commands
    let rows: Vec<(bool, bool)> =
        t.db.query_sql(
            "SELECT is_staff, is_superuser FROM accounts_user WHERE username = 'admin'",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(rows, [(true, true)]);
    // Taken, without a name, a password too short: said in words.
    let taken = t
        .command("createsuperuser", ["--noinput", "--username", "ADMIN"])
        .await;
    assert_eq!(
        taken,
        Err("Error: That username is already taken (`ADMIN`).".to_owned())
    );
    let nameless = t.command("createsuperuser", ["--noinput"]).await;
    assert!(
        nameless
            .unwrap_err()
            .starts_with("--noinput needs --username")
    );
    let short = t
        .command("createsuperuser", ["--noinput", "--username=eve"])
        .variable("ZESTE_SUPERUSER_PASSWORD", "short")
        .await;
    assert_eq!(
        short,
        Err("ZESTE_SUPERUSER_PASSWORD: This password is too short. It must contain at least 8 characters.".to_owned())
    );
    let unknown = t.command("createsuperuser", ["--nope"]).await;
    assert!(unknown.unwrap_err().starts_with("unknown option --nope"));
    // Without a password: created, it cannot sign in until one is given.
    let made = t
        .command("createsuperuser", ["--noinput", "--username", "eve"])
        .await;
    assert_eq!(made, Ok(()));
    let (status, _) = post(
        &t.client(),
        "/auth/token",
        json!({ "username": "eve", "password": "" }),
    )
    .await;
    assert_eq!(status, 400);
}

#[zeste::test(app = railway(), seed = "../../seed.sql")]
async fn createsuperuser_asks(t: Test) {
    let made = t
        .command("createsuperuser", Vec::<String>::new())
        .answers([
            "",      // blank: asked again
            "alice", // taken: asked again
            "carla",
            "carla@railway.example",
            "carla-password",
            "carla-pasword", // not the same: asked again
            "short",
            "short", // too short: asked again
            "carla-password",
            "carla-password",
        ])
        .await;
    assert_eq!(made, Ok(()));
    let carla = t.client().sign_in("carla", "carla-password").await;
    assert_eq!(
        carla.get("/auth/me").await.json()["email"],
        "carla@railway.example"
    );
    // The answers run out: an error, not a loop.
    let short = t
        .command("createsuperuser", ["--username", "dora"])
        .answers(["", "short", "short"])
        .await;
    assert!(short.unwrap_err().starts_with("no answer left"));
}

// ANCHOR: changepassword
#[zeste::test(app = railway(), seed = "../../seed.sql")]
async fn changepassword(t: Test) {
    ana(&t).await;
    let before = t.client().sign_in("ana", "ana-password").await;
    let changed = t
        .command("changepassword", ["ana"])
        .answers(["short", "short", "a-new-password", "a-new-password"])
        .await;
    assert_eq!(changed, Ok(()));
    // Signed out everywhere; the new password signs in.
    assert_eq!(before.logout().await.status(), 401);
    t.client().sign_in("ana", "a-new-password").await;
    // ANCHOR_END: changepassword
    let unknown = t.command("changepassword", ["nobody"]).answers(["x"]).await;
    assert_eq!(unknown, Err("user 'nobody' does not exist".to_owned()));
    let usage = t.command("changepassword", Vec::<String>::new()).await;
    assert_eq!(usage, Err("usage: changepassword <username>".to_owned()));
    let option = t.command("changepassword", ["ana", "--x"]).await;
    assert_eq!(option, Err("unknown option --x (it takes none)".to_owned()));
}

/// A user model of the application's own, without `is_staff` nor
/// `is_superuser`: it has no superuser, so `createsuperuser` is not
/// offered; `changepassword` is, it needs only the password.
mod without_staff {
    use zeste::prelude::*;

    #[zeste::with_fields(zeste_auth::user_base)]
    #[derive(Debug, Clone, Model)]
    #[model(table = "cmd_account")]
    pub struct Account {
        pub id: AccountId,
        #[column(max_length = 28, unique)]
        pub username: String,
    }

    impl zeste_auth::AuthUser for Account {
        const LOGIN: &'static [&'static str] = &["username"];
        const EMAIL: Option<&'static str> = None;

        fn username(&self) -> &str {
            &self.username
        }
        fn password_hash(&self) -> &str {
            &self.password
        }
        fn email(&self) -> Option<&str> {
            None
        }
        fn last_login(&self) -> Option<jiff::Timestamp> {
            self.last_login
        }
        fn is_active(&self) -> bool {
            self.is_active
        }
    }

    #[test]
    fn createsuperuser_is_left_out() {
        let app = zeste::Application::new("Accounts", "1")
            .with(zeste_auth::Auth::<Account>::new("test-secret"));
        let names: Vec<&str> = app
            .plugin_commands()
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        assert!(names.contains(&"changepassword"), "{names:?}");
        assert!(!names.contains(&"createsuperuser"), "{names:?}");
        let usage = zeste::cli::Cli::new(app).usage();
        assert!(!usage.contains("createsuperuser"), "{usage}");
    }
}

/// A user model whose name is its address: one column for both.
mod named_by_address {
    use super::*;

    #[derive(Debug, Clone, Model)]
    #[model(table = "cmd_member")]
    pub struct Member {
        pub id: MemberId,
        #[column(unique)]
        pub email: String,
        #[column(db_default = "''")]
        pub password: String,
        pub is_staff: bool,
        pub is_superuser: bool,
        #[column(db_default = "true")]
        pub is_active: bool,
    }

    impl zeste_auth::AuthUser for Member {
        const LOGIN: &'static [&'static str] = &["email"];
        const LAST_LOGIN: Option<&'static str> = None;

        fn username(&self) -> &str {
            &self.email
        }
        fn password_hash(&self) -> &str {
            &self.password
        }
        fn email(&self) -> Option<&str> {
            Some(&self.email)
        }
        fn is_active(&self) -> bool {
            self.is_active
        }
    }

    fn members() -> zeste::Application {
        sample::bare_app().with(zeste_auth::Auth::<Member>::new("test-secret").iterations(10))
    }

    #[zeste::test(app = members(), seed = "../../seed.sql")]
    async fn createsuperuser_writes_the_address_once(t: Test) {
        let table = zeste::schema::Table::of::<Member>();
        t.db.batch_execute(&zeste::schema::ddl(&[table]))
            .await
            .unwrap();
        let create = async |name: &str, email: &str| {
            let args = ["--noinput", "--username", name, "--email", email];
            t.command("createsuperuser", args).await
        };
        assert_eq!(create("a@b.example", "a@b.example").await, Ok(()));
        let two = create("c@b.example", "d@b.example").await.unwrap_err();
        assert!(two.contains("two were given"), "{two}");

        // On a terminal, the address is asked once.
        let asked = t
            .command("createsuperuser", Vec::<String>::new())
            .answers(["e@b.example", "a-good-password", "a-good-password"])
            .await;
        assert_eq!(asked, Ok(()));
        let members = t.db.all(&Query::<Member>::all()).await.unwrap();
        assert_eq!(members.len(), 2);
        assert!(members.iter().all(|member| member.is_superuser));
    }
}
