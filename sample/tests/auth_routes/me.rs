//! Who am I (`/auth/me`): the basic identity, the application's serializer
//! and input, the model's hooks run on a change.

use super::*;

#[zeste::test(app = plain(), seed = "../../seed.sql")]
async fn me_answers_the_basic_identity(t: Test) {
    let ana = ana(&t).await;
    // Not signed in: 401, in DRF's words.
    let answer = t.client().get("/auth/me").await;
    assert_eq!(answer.status(), 401, "{}", answer.text());
    let client = t.client().sign_in("ana", "ana-password").await;
    let answer = client.get("/auth/me").await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    assert_eq!(
        answer.json(),
        json!({
            "id": ana.id,
            "username": "ana",
            "email": "ana@railway.example",
            "is_staff": false,
            "is_superuser": false,
            "groups": ["drivers"],
        })
    );
    // Without `.me(..)`, nothing changes it: the method is not served.
    let answer = client
        .patch("/auth/me")
        .json(&json!({ "email": "x@y.z" }))
        .unchecked()
        .await;
    assert_eq!(answer.status(), 405);
}

#[zeste::test(app = railway(), seed = "../../seed.sql")]
async fn me_by_the_applications_serializer_and_input(t: Test) {
    let ana = ana(&t).await;
    let client = t.client().sign_in("ana", "ana-password").await;
    let answer = client.get("/auth/me").await;
    assert_eq!(
        answer.json(),
        json!({
            "id": ana.id,
            "username": "ana",
            "email": "ana@railway.example",
            "is_staff": false,
            "home_station": null,
        })
    );
    // The fields asked for, as on a resource; an unknown one refused.
    let answer = client.get("/auth/me?fields=id,email").await;
    assert_eq!(
        answer.json(),
        json!({ "id": ana.id, "email": "ana@railway.example" })
    );
    let answer = client.get("/auth/me?fields=nope").await;
    assert_eq!(answer.status(), 400, "{}", answer.text());

    // Changed by the input: its fields only.
    let answer = client
        .patch("/auth/me")
        .json(&json!({ "email": "ana@elsewhere.example", "home_station": 1, "username": "root" }))
        .await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    assert_eq!(answer.json()["email"], "ana@elsewhere.example");
    assert_eq!(answer.json()["home_station"], 1);
    assert_eq!(answer.json()["username"], "ana", "not the input's");
    // Its validation: a station that is not there, an address too long.
    let answer = client
        .patch("/auth/me")
        .json(&json!({ "home_station": 999 }))
        .await;
    assert_eq!(answer.status(), 400);
    assert_eq!(
        answer.json(),
        json!({ "home_station": ["Invalid pk \"999\" - object does not exist."] })
    );
    let answer = client
        .patch("/auth/me")
        .json(&json!({ "email": "a".repeat(300) }))
        .await;
    assert_eq!(answer.status(), 400);
    assert!(answer.json()["email"][0].is_string(), "{}", answer.text());
    // Nothing written by a refusal.
    assert_eq!(
        client.get("/auth/me").await.json()["home_station"],
        json!(1)
    );
    // Anonymous: 401.
    let answer = t
        .client()
        .patch("/auth/me")
        .json(&json!({ "email": "x@y.z" }))
        .await;
    assert_eq!(answer.status(), 401);
}

// A user model of the test's, on the sample's table, whose model hook
// sees a change of its email: `PATCH /auth/me` runs the model's hooks.
static CHANGES: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[zeste::with_fields(zeste_auth::user_base)]
#[derive(Debug, Clone, Model)]
#[model(table = "accounts_user", hooks(Remember))]
pub struct Hooked {
    pub id: i64,
    #[column(max_length = 150, unique)]
    pub username: String,
    #[column(max_length = 254)]
    pub email: Option<String>,
}

pub struct Remember;

impl zeste::db::hooks::ModelHook<Hooked> for Remember {
    const OLD: bool = true;

    async fn updated(_: &Db, old: Option<&Hooked>, new: &Hooked) -> Result<(), zeste::db::Error> {
        let before = old.and_then(|o| o.email.clone()).unwrap_or_default();
        let after = new.email.clone().unwrap_or_default();
        CHANGES.lock().unwrap().push(format!("{before} -> {after}"));
        Ok(())
    }
}

impl zeste_auth::AuthUser for Hooked {
    fn username(&self) -> &str {
        &self.username
    }
    fn password_hash(&self) -> &str {
        &self.password
    }
    fn email(&self) -> Option<&str> {
        self.email.as_deref()
    }
}

#[derive(Debug, Clone, zeste::Serializer)]
#[serializer(model = Hooked)]
pub struct HookedOut {
    pub id: Option<i64>,
    pub email: Option<Option<String>>,
}

#[derive(Debug, zeste::Input)]
#[input(model = Hooked)]
pub struct HookedIn {
    #[input(max_length = 254)]
    pub email: Option<Option<String>>,
}

fn hooked() -> zeste::Application {
    sample::bare_app().with(
        Auth::<Hooked>::new("test-secret")
            .iterations(ITERATIONS)
            .without_codes()
            .without_reset()
            .me::<HookedOut, HookedIn>(),
    )
}

#[zeste::test(app = hooked(), seed = "../../seed.sql")]
async fn me_runs_the_models_hooks(t: Test) {
    t.user("ana")
        .email("ana@railway.example")
        .password("ana-password")
        .await;
    let client = t.client().sign_in("ana", "ana-password").await;
    let answer = client
        .patch("/auth/me")
        .json(&json!({ "email": "ana@hooked.example" }))
        .await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    assert!(
        CHANGES
            .lock()
            .unwrap()
            .contains(&"ana@railway.example -> ana@hooked.example".to_owned())
    );
}
