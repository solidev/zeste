//! Where the routes are: a prefix of the application's, none (as
//! simplejwt's), parts left out; what `zeste check` and the OpenAPI document
//! say.

use super::*;

fn prefixed() -> zeste::Application {
    with(Auth::new("test-secret").prefix("/api/v3/auth/"))
}

#[zeste::test(app = prefixed(), seed = "../../seed.sql")]
async fn a_prefix_of_the_applications(t: Test) {
    ana(&t).await;
    // `sign_in` and `logout` find the routes where the plugin put them.
    let client = t.client().sign_in("ana", "ana-password").await;
    assert_eq!(client.get("/api/v3/auth/me").await.status(), 200);
    assert_eq!(client.logout().await.status(), 200);
    let answer = t
        .client()
        .post("/auth/token")
        .json(&json!({}))
        .unchecked()
        .await;
    assert_eq!(answer.status(), 404);
    let paths = t.app.openapi()["paths"].clone();
    for path in [
        "/api/v3/auth/token",
        "/api/v3/auth/token/refresh",
        "/api/v3/auth/me",
        "/api/v3/auth/password",
        "/api/v3/auth/logout",
        "/api/v3/auth/logout/all",
        "/api/v3/auth/code",
        "/api/v3/auth/pwreset/process",
    ] {
        assert!(paths.get(path).is_some(), "{path}");
    }
}

fn simplejwts() -> zeste::Application {
    with(Auth::new("test-secret").prefix("")).trailing_slash(zeste::api::TrailingSlash::Always)
}

#[zeste::test(app = simplejwts(), seed = "../../seed.sql")]
async fn no_prefix_as_simplejwts_urls(t: Test) {
    ana(&t).await;
    let (status, pair) = post(
        &t.client(),
        "/token/",
        json!({ "username": "ana", "password": "ana-password" }),
    )
    .await;
    assert_eq!(status, 200, "{pair}");
    let (status, _) = post(
        &t.client(),
        "/token/refresh/",
        json!({ "refresh": pair["refresh"] }),
    )
    .await;
    assert_eq!(status, 200);
    let client = t.client().sign_in("ana", "ana-password").await;
    assert_eq!(client.get("/me/").await.status(), 200);
    assert_eq!(client.logout().await.status(), 200);
    let answer = t.client().post("/token").json(&json!({})).unchecked().await;
    assert_eq!(answer.status(), 404);
}

fn reduced() -> zeste::Application {
    sample::bare_app().with(
        Auth::<User>::new("test-secret")
            .iterations(ITERATIONS)
            .groups(accounts_models::auth_groups())
            .without_codes()
            .without_reset()
            .without_me()
            .without_password_change()
            .without_logout(),
    )
}

#[zeste::test(app = reduced(), seed = "../../seed.sql")]
async fn parts_left_out(t: Test) {
    ana(&t).await;
    // Signing in stays; `logout` has no route to call.
    let client = t.client().sign_in("ana", "ana-password").await;
    for (method, path) in [
        ("GET", "/auth/me"),
        ("POST", "/auth/password"),
        ("POST", "/auth/logout"),
        ("POST", "/auth/logout/all"),
        ("POST", "/auth/code"),
        ("POST", "/auth/code/token"),
        ("POST", "/auth/pwreset"),
        ("POST", "/auth/pwreset/process"),
        ("POST", "/auth/activate"),
    ] {
        let answer = client
            .request(method, path)
            .json(&json!({}))
            .unchecked()
            .await;
        assert_eq!(answer.status(), 404, "{method} {path}");
    }
    let paths = t.app.openapi()["paths"].clone();
    let auth: Vec<&String> = paths
        .as_object()
        .unwrap()
        .keys()
        .filter(|p| p.starts_with("/auth"))
        .collect();
    assert_eq!(auth, ["/auth/token", "/auth/token/refresh"]);
    // Nothing sends a mail: no mailer is needed.
    assert!(t.app.plugin_problems().is_empty());
}

#[test]
fn check_says_a_mailer_is_missing() {
    let app = sample::bare_app().with(Auth::<User>::new("s"));
    let problems = zeste::testing::problems(&app);
    assert!(
        problems.iter().any(|p| p
            == "zeste_auth: sign-in codes (.without_codes()), password reset (.without_reset()) \
                send mails, and the application has no zeste::mail::Mailer: add one \
                (`.with(Mailer::from_env()?)`), or leave them out"),
        "{problems:#?}"
    );
    let app = sample::bare_app().with(
        Auth::<User>::new("s")
            .with_activation()
            .without_codes()
            .without_reset(),
    );
    assert_eq!(
        app.plugin_problems(),
        [
            "zeste_auth: activation (.with_activation()) send mails, and the application has no \
          zeste::mail::Mailer: add one (`.with(Mailer::from_env()?)`), or leave them out"
        ]
    );
    assert!(plain().plugin_problems().is_empty());
}

#[test]
fn the_document_describes_the_routes() {
    let document = railway().openapi();
    let paths = &document["paths"];
    let me = &paths["/auth/me"];
    assert_eq!(me["get"]["x-allowed"], json!(["authenticated"]));
    assert_eq!(me["get"]["tags"], json!(["auth"]));
    assert!(me["get"]["responses"]["401"].is_object());
    // The application's serializer and input.
    let answer = &me["get"]["responses"]["200"]["content"]["application/json"]["schema"];
    assert_eq!(answer["$ref"], "#/components/schemas/MeOut");
    let body = &me["patch"]["requestBody"]["content"]["application/json"]["schema"];
    assert_eq!(body["$ref"], "#/components/schemas/MeIn");
    let schemas = &document["components"]["schemas"];
    assert!(schemas["MeOut"]["properties"]["home_station"].is_object());
    assert!(schemas["MeIn"]["properties"]["home_station"].is_object());
    assert_eq!(
        paths["/auth/password"]["post"]["requestBody"]["content"]["application/json"]["schema"]["required"],
        json!(["old_password", "new_password"])
    );
    assert_eq!(
        paths["/auth/logout"]["post"]["x-allowed"],
        json!(["anyone"])
    );
    assert_eq!(
        paths["/auth/logout/all"]["post"]["x-allowed"],
        json!(["authenticated"])
    );
    // Rotated: the refresh answers both tokens.
    let refreshed = &paths["/auth/token/refresh"]["post"]["responses"]["200"]["content"]["application/json"]
        ["schema"]["required"];
    assert_eq!(refreshed, &json!(["access", "refresh"]));
    // Without `.me(..)`: the basic identity, and no PATCH.
    let document = plain().openapi();
    assert!(document["paths"]["/auth/me"].get("patch").is_none());
    // In `zeste routes`, by the document.
    let routes = zeste::cli::routes(&railway());
    for line in ["/auth/me", "/auth/logout/all", "/auth/password"] {
        assert!(routes.contains(line), "{routes}");
    }
}
