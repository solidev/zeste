//! Passwords: changing one's, guessing the old one limited, a name no
//! account has hashed off the async threads.

use super::*;

/// The railway's, with more attempts than this test makes.
fn roomy() -> zeste::Application {
    with(
        Auth::new("test-secret")
            .rotate_refresh()
            .attempts(50, std::time::Duration::from_secs(60)),
    )
}

#[zeste::test(app = roomy(), seed = "../../seed.sql")]
async fn changing_ones_password(t: Test) {
    ana(&t).await;
    let other_device = t.client().sign_in("ana", "ana-password").await;
    let (_, first) = post(
        &t.client(),
        "/auth/token",
        json!({ "username": "ana", "password": "ana-password" }),
    )
    .await;
    let client = t.client().token(first["access"].as_str().unwrap());

    // The fields, in DRF's shape.
    let (status, body) = post(&client, "/auth/password", json!({ "old_password": "x" })).await;
    assert_eq!(
        (status, body),
        (400, json!({ "new_password": ["This field is required."] }))
    );
    let (status, body) = post(
        &client,
        "/auth/password",
        json!({ "old_password": "wrong", "new_password": "a-new-password" }),
    )
    .await;
    assert_eq!(
        (status, body),
        (
            400,
            json!({ "old_password": ["Your old password was entered incorrectly. Please enter it again."] })
        )
    );
    let (status, body) = post(
        &client,
        "/auth/password",
        json!({ "old_password": "ana-password", "new_password": "short" }),
    )
    .await;
    assert_eq!(
        (status, body),
        (
            400,
            json!({ "new_password": ["This password is too short. It must contain at least 8 characters."] })
        )
    );
    // Anonymous: 401.
    let (status, _) = post(
        &t.client(),
        "/auth/password",
        json!({ "old_password": "ana-password", "new_password": "a-new-password" }),
    )
    .await;
    assert_eq!(status, 401);

    let (status, changed) = post(
        &client,
        "/auth/password",
        json!({ "old_password": "ana-password", "new_password": "a-new-password" }),
    )
    .await;
    assert_eq!(status, 200, "{changed}");
    assert_eq!(changed["detail"], "New password has been saved.");
    // The refresh tokens issued before are refused: this client's first
    // one, the other device's.
    let (status, body) = post(
        &t.client(),
        "/auth/token/refresh",
        json!({ "refresh": first["refresh"] }),
    )
    .await;
    assert_eq!(
        (status, body),
        (
            401,
            json!({ "detail": "Token is blacklisted", "code": "token_not_valid" })
        )
    );
    let answer = other_device.logout().await;
    assert_eq!(answer.status(), 401, "{}", answer.text());
    // The tokens the change answered are good.
    let (status, _) = post(
        &t.client(),
        "/auth/token/refresh",
        json!({ "refresh": changed["refresh"] }),
    )
    .await;
    assert_eq!(status, 200);
    let answer = t
        .client()
        .token(changed["access"].as_str().unwrap())
        .get("/auth/me")
        .await;
    assert_eq!(answer.status(), 200);
    // The old password no longer signs in; the new one does.
    let (status, _) = post(
        &t.client(),
        "/auth/token",
        json!({ "username": "ana", "password": "ana-password" }),
    )
    .await;
    assert_eq!(status, 401);
    t.client().sign_in("ana", "a-new-password").await;
}

#[zeste::test(app = railway(), seed = "../../seed.sql")]
async fn guessing_the_old_password_is_limited(t: Test) {
    ana(&t).await;
    let client = t.client().sign_in("ana", "ana-password").await;
    let mut statuses = Vec::new();
    for _ in 0..6 {
        let (status, _) = post(
            &client,
            "/auth/password",
            json!({ "old_password": "guess", "new_password": "a-new-password" }),
        )
        .await;
        statuses.push(status);
    }
    // Five refused, then too many (the right sign-in is not counted).
    assert_eq!(statuses, [400, 400, 400, 400, 400, 429]);
}

/// Many iterations: the time a hash takes shows.
fn slow() -> zeste::Application {
    sample::bare_app().with(Auth::<User>::new("test-secret").iterations(SLOW))
}

const SLOW: u32 = 200_000;

/// A sign-in for a name no account has takes the time of a check, off the
/// async threads: the test's runtime (one thread) goes on meanwhile.
#[zeste::test(app = slow(), seed = "../../seed.sql")]
async fn an_unknown_name_hashes_off_the_async_threads(t: Test) {
    let started = std::time::Instant::now();
    zeste_auth::password::Hashers::writing(zeste_auth::password::Pbkdf2 { iterations: SLOW })
        .dummy();
    let hash = started.elapsed();

    let done = std::sync::atomic::AtomicBool::new(false);
    let sign_in = async {
        let client = t.client();
        let answer = post(
            &client,
            "/auth/token",
            json!({ "username": "nobody", "password": "x" }),
        )
        .await;
        done.store(true, std::sync::atomic::Ordering::SeqCst);
        answer
    };
    // The longest the runtime went without running this.
    let ticks = async {
        let mut longest = std::time::Duration::ZERO;
        let mut last = std::time::Instant::now();
        while !done.load(std::sync::atomic::Ordering::SeqCst) {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            longest = longest.max(last.elapsed());
            last = std::time::Instant::now();
        }
        longest
    };
    let ((status, _), longest) = tokio::join!(sign_in, ticks);
    assert_eq!(status, 401);
    assert!(
        longest < hash / 2,
        "the runtime stood still {longest:?}, a hash takes {hash:?}"
    );
}
