//! zeste-auth on a user model keyed by a UUID: its tables of the `uuid`
//! variant (`migrations_uuid`), a sign-in, the identity's key and groups, a
//! refresh, a sign-out everywhere (the blacklist), `/auth/me`.

mod common;

use jiff::Timestamp;
use serde_json::{Value, json};
use zeste::db::types::Uuid;
use zeste::prelude::*;
use zeste::query::{GroupKeys, UserKey};
use zeste_auth::{Auth, AuthUser, SlugGroups};

/// A user keyed by a UUID.
#[derive(Debug, Clone, Model)]
#[model(table = "uu_user", key = Uuid)]
#[m2m(name = groups, model = Group, through = "uu_user_groups", from = "user_id", to = "group_id")]
pub struct User {
    pub id: UserId,
    #[column(max_length = 150, unique)]
    pub username: String,
    #[column(max_length = 254, db_default = "''")]
    pub email: String,
    #[column(max_length = 128, db_default = "''")]
    pub password: String,
    pub last_login: Option<Timestamp>,
    #[column(db_default = "true")]
    pub is_active: bool,
    #[column(db_default = "false")]
    pub is_staff: bool,
    #[column(db_default = "false")]
    pub is_superuser: bool,
}

/// A group keyed by a UUID.
#[derive(Debug, Clone, Model)]
#[model(table = "uu_group", key = Uuid)]
pub struct Group {
    pub id: GroupId,
    #[column(max_length = 150, unique)]
    pub slug: String,
}

impl AuthUser for User {
    fn username(&self) -> &str {
        &self.username
    }
    fn password_hash(&self) -> &str {
        &self.password
    }
    fn email(&self) -> Option<&str> {
        Some(self.email.as_str()).filter(|e| !e.is_empty())
    }
    fn last_login(&self) -> Option<Timestamp> {
        self.last_login
    }
    fn is_active(&self) -> bool {
        self.is_active
    }
    fn is_superuser(&self) -> bool {
        self.is_superuser
    }
    fn is_staff(&self) -> bool {
        self.is_staff
    }
}

const ANA: u128 = 0x0190_0000_0000_7000_8000_0000_0000_0001;
const DRIVERS: u128 = 0x0190_0000_0000_7000_8000_0000_0000_0050;

fn app() -> zeste::Application {
    zeste::Application::new("uuid-users", "0").with(
        Auth::<User>::new("uuid-secret")
            .iterations(1000)
            .groups(SlugGroups::new(
                "uu_user_groups",
                "user_id",
                "group_id",
                "uu_group",
                "slug",
            )),
    )
}

async fn call(
    state: &zeste::api::AppState,
    method: &str,
    uri: &str,
    bearer: Option<&str>,
    body: Value,
) -> (u16, Value) {
    let client = zeste::testing::Client::with_state(&app(), state.clone());
    let mut request = client.request(method, uri).json(&body);
    if let Some(token) = bearer {
        request = request.token(token);
    }
    let answer = request.await;
    (answer.status(), answer.json())
}

#[tokio::test]
async fn signing_in_a_uuid_user() {
    let Some(db) = common::fresh("auth_uuid").await else {
        return;
    };
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<User>(),
        zeste::schema::Table::of::<Group>(),
    ]))
    .await
    .unwrap();
    // The tables of zeste-auth, `user_id` a uuid.
    zeste::migrations::migrate(&db, &[zeste_auth::migrations_uuid()], false)
        .await
        .unwrap();
    let (ana, drivers) = (Uuid::from_u128(ANA), Uuid::from_u128(DRIVERS));
    db.batch_execute(&format!(
        "INSERT INTO uu_user (id, username, email) VALUES ('{ana}', 'ana', 'ana@example.org');
         INSERT INTO uu_group (id, slug) VALUES ('{drivers}', 'drivers');
         INSERT INTO uu_user_groups (user_id, group_id) VALUES ('{ana}', '{drivers}');"
    ))
    .await
    .unwrap();
    let app = app();
    zeste_auth::passwords::<User>(&app)
        .unwrap()
        .set(&db, ana, "ana-password")
        .await
        .unwrap();
    let state = app.state(db.clone());

    // Signed in: the identity's key is the UUID, its groups' keys too.
    let body = json!({ "username": "ana", "password": "ana-password" });
    let (status, pair) = call(&state, "POST", "/auth/token", None, body).await;
    assert_eq!(status, 200, "{pair}");
    let access = pair["access"].as_str().unwrap().to_owned();
    let identity = state
        .auth
        .authenticate(&state.db, Some(&format!("Bearer {access}")))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(identity.id, UserKey::Uuid(ana));
    assert_eq!(identity.id.key::<UserId>(), Some(UserId::new(ana)));
    assert_eq!(identity.groups, ["drivers"]);
    assert_eq!(identity.group_ids, GroupKeys::Uuid(vec![drivers]));

    // Who they are.
    let (status, me) = call(&state, "GET", "/auth/me", Some(&access), json!({})).await;
    assert_eq!(status, 200, "{me}");
    assert_eq!(me["id"], json!(ana.to_string()));

    // A refresh, then signed out everywhere: the refresh token refused.
    let refresh = pair["refresh"].as_str().unwrap().to_owned();
    let (status, _) = call(
        &state,
        "POST",
        "/auth/token/refresh",
        None,
        json!({ "refresh": refresh }),
    )
    .await;
    assert_eq!(status, 200);
    let (status, out) = call(&state, "POST", "/auth/logout/all", Some(&access), json!({})).await;
    assert!(status < 300, "{status} {out}");
    let (status, _) = call(
        &state,
        "POST",
        "/auth/token/refresh",
        None,
        json!({ "refresh": refresh }),
    )
    .await;
    assert_eq!(status, 401);
    let marks: Vec<(Uuid,)> = db
        .query_sql("SELECT user_id FROM zeste_auth_blacklist", &[])
        .await
        .unwrap();
    assert!(marks.iter().all(|(user,)| *user == ana), "{marks:?}");
}
