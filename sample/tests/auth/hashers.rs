//! Passwords hashed with argon2: read whatever writes, a pbkdf2 hash made
//! argon2 when argon2 writes, an argon2 hash kept when pbkdf2 writes.

use super::*;
use zeste_auth::password::{Argon2, Hasher, Pbkdf2};

/// Root's stored hash.
async fn stored(db: &zeste::prelude::Db) -> String {
    let rows: Vec<(String,)> = db
        .query_sql("SELECT password FROM accounts_user WHERE id = 1", &[])
        .await
        .unwrap();
    rows[0].0.clone()
}

/// Root signs in with `auth`: the answer's status.
async fn sign_in(db: &zeste::prelude::Db, auth: Auth<User>, password: &str) -> u16 {
    let app = app(&Memory::new(), auth);
    let state = app.state(db.clone());
    let body = json!({ "username": "root", "password": password });
    call(&app, &state, "POST", "/auth/token", None, body, None)
        .await
        .0
}

async fn store(db: &zeste::prelude::Db, hash: String) {
    db.execute_sql(
        "UPDATE accounts_user SET password = $1 WHERE id = 1",
        &[zeste::query::Value::Text(hash)],
    )
    .await
    .unwrap();
}

#[zeste::test(schema, seed = "../../seed.sql")]
async fn argon2_read_written_and_kept(t: Test) {
    let db = t.db.clone();
    let argon2 = || auth().hasher(Argon2::test());

    // argon2 writes: a pbkdf2 hash signs in, and is made argon2.
    store(&db, Pbkdf2::test().hash("root-password").unwrap()).await;
    assert_eq!(sign_in(&db, argon2(), "root-password").await, 200);
    let made = stored(&db).await;
    assert!(made.starts_with("$argon2id$v=19$m=8,t=1,p=1$"), "{made}");
    assert_eq!(sign_in(&db, argon2(), "wrong-password").await, 401);

    // pbkdf2 writes (the default): the argon2 hash signs in, and is kept.
    assert_eq!(sign_in(&db, auth(), "root-password").await, 200);
    assert_eq!(stored(&db).await, made);

    // Django's shape (argon2-cffi, `Argon2PasswordHasher`'s costs made
    // small: m=8, t=1, p=1), with its prefix.
    store(
        &db,
        "argon2$argon2id$v=19$m=8,t=1,p=1$YWJjZGVmZ2hpamtsbW5vcA$RdI2vjqzNIWbF+KqsyegN7hwtWLm15aau97P202q/GQ".to_owned(),
    )
    .await;
    assert_eq!(sign_in(&db, auth(), "root-password").await, 200);
    assert_eq!(sign_in(&db, argon2(), "root-password").await, 200);
}
