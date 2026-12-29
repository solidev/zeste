//! Signing an account out from code (`Passwords::set`, `Passwords::sign_out`):
//! an admin's command. The refresh tokens issued before are refused; a
//! sign-in right after keeps its own; an access token lives until it
//! expires; a transaction rolled back undoes both.

use super::*;

fn passwords(t: &Test) -> zeste_auth::Passwords<User> {
    zeste_auth::passwords::<User>(&t.app).unwrap()
}

/// A sign-in's tokens: (refresh, access).
async fn pair(t: &Test, password: &str) -> (String, String) {
    let (status, body) = post(
        &t.client(),
        "/auth/token",
        json!({ "username": "ana", "password": password }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let text = |k: &str| body[k].as_str().unwrap().to_owned();
    (text("refresh"), text("access"))
}

async fn refreshed(t: &Test, refresh: &str) -> u16 {
    post(
        &t.client(),
        "/auth/token/refresh",
        json!({ "refresh": refresh }),
    )
    .await
    .0
}

#[zeste::test(seed = "../../seed.sql")]
async fn setting_a_password_signs_out(t: Test) {
    let ana = ana(&t).await;
    let (before, access) = pair(&t, "ana-password").await;
    passwords(&t)
        .set(&t.db, ana.id.as_i64().unwrap(), "a-new-password")
        .await
        .unwrap();
    assert_eq!(refreshed(&t, &before).await, 401);
    // Right after, in the same second: the new sign-in keeps its token.
    let (after, _) = pair(&t, "a-new-password").await;
    assert_eq!(refreshed(&t, &after).await, 200);
    // The access token of before serves until it expires.
    let me = t.client().token(&access).get("/auth/me").await;
    me.assert_status(200);
}

#[zeste::test(seed = "../../seed.sql")]
async fn signing_out_from_code(t: Test) {
    let ana = ana(&t).await;
    let (first, _) = pair(&t, "ana-password").await;
    let passwords = passwords(&t);
    let id = ana.id.as_i64().unwrap();
    passwords.sign_out(&t.db, id).await.unwrap();
    passwords.sign_out(&t.db, id).await.unwrap();
    assert_eq!(refreshed(&t, &first).await, 401);
    // The mark replaced, not stacked.
    let marks: Vec<(i64,)> =
        t.db.query_sql(
            "SELECT count(*) FROM zeste_auth_blacklist WHERE jti IS NULL",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(marks[0].0, 1);
    let (again, _) = pair(&t, "ana-password").await;
    assert_eq!(refreshed(&t, &again).await, 200);
    // Signed in after a mark and out again, within a second: refused too.
    let (between, _) = pair(&t, "ana-password").await;
    passwords.sign_out(&t.db, id).await.unwrap();
    assert_eq!(refreshed(&t, &between).await, 401);
}

#[zeste::test(seed = "../../seed.sql")]
async fn a_password_set_in_a_rolled_back_transaction(t: Test) {
    let ana = ana(&t).await;
    let (before, _) = pair(&t, "ana-password").await;
    let tx = t.db.begin().await.unwrap();
    passwords(&t)
        .set(tx.db(), ana.id.as_i64().unwrap(), "a-new-password")
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(refreshed(&t, &before).await, 200);
    pair(&t, "ana-password").await;
}
