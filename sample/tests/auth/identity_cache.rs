//! Identities kept a few seconds (`cache_identity`): a second request
//! reads no table to know who it is; a write zeste commits to the user's
//! row makes the identity stale at once, in another process sharing the
//! cache plugin's store too; a write by hand waits for the time to live,
//! or `forget`; many requests at once build it once.

use std::time::Duration;

use super::*;
use zeste::api::Authenticate;
use zeste::prelude::*;

/// Alice's access token, from `app`.
async fn token(app: &zeste::Application, state: &zeste::api::AppState) -> String {
    let body = json!({ "username": "alice", "password": "alice-password" });
    let (status, pair) = call(app, state, "POST", "/auth/token", None, body, None).await;
    assert_eq!(status, 200, "{pair}");
    format!("Bearer {}", pair["access"].as_str().unwrap())
}

/// Who `bearer` is, through `auth`, and the statements it took.
async fn who(
    auth: &dyn Authenticate,
    db: &Db,
    bearer: &str,
) -> (
    Result<Option<zeste::api::Identity>, zeste::api::ApiError>,
    usize,
) {
    let (recording_db, recording) = db.recording();
    let identity = auth.authenticate(&recording_db, Some(bearer)).await;
    (identity, recording.statements().len())
}

fn staff(identity: &Result<Option<zeste::api::Identity>, zeste::api::ApiError>) -> bool {
    identity.as_ref().unwrap().as_ref().unwrap().is_staff
}

/// Alice made staff, by zeste (a write the observers see) or by hand.
async fn make_staff(db: &Db, by_zeste: bool, staff: bool) {
    match by_zeste {
        true => {
            let update = Update::<User>::new()
                .set(User::is_staff(), staff)
                .filter(User::username().eq("alice"));
            db.execute(&update).await.unwrap();
        }
        false => {
            let sql =
                format!("UPDATE accounts_user SET is_staff = {staff} WHERE username = 'alice'");
            db.execute_sql(&sql, &[]).await.unwrap();
        }
    }
}

#[zeste::test(schema, seed = "../../seed.sql")]
async fn identities_kept_and_made_stale(t: Test) {
    let db = t.db.clone();
    passwords(&db).await;
    let app = app(
        &Memory::new(),
        auth().cache_identity(Duration::from_secs(60)),
    );
    let state = app.state(db.clone());
    let bearer = token(&app, &state).await;
    let auth = state.auth.clone();

    // Built once, then kept: no statement.
    let (first, built) = who(&*auth, &db, &bearer).await;
    assert!(built > 0 && !staff(&first));
    let (_, kept) = who(&*auth, &db, &bearer).await;
    assert_eq!(kept, 0);

    // A write by zeste to her row: built again, staff.
    make_staff(&db, true, true).await;
    let (again, built) = who(&*auth, &db, &bearer).await;
    assert!(built > 0 && staff(&again));

    // A write by hand: not seen, until forgotten.
    make_staff(&db, false, false).await;
    let (kept, statements) = who(&*auth, &db, &bearer).await;
    assert_eq!(statements, 0);
    assert!(staff(&kept));
    let cache = app
        .services()
        .shared::<zeste_auth::IdentityCache>()
        .unwrap();
    cache.forget(3);
    let (forgotten, _) = who(&*auth, &db, &bearer).await;
    assert!(!staff(&forgotten));

    // Ten requests at once: one build.
    cache.clear();
    let (recording_db, recording) = db.recording();
    let mut calls = tokio::task::JoinSet::new();
    for _ in 0..10 {
        let (auth, db, bearer) = (auth.clone(), recording_db.clone(), bearer.clone());
        calls.spawn(async move {
            auth.authenticate(&db, Some(&bearer))
                .await
                .map(|i| i.is_some())
        });
    }
    while let Some(identity) = calls.join_next().await {
        assert!(identity.unwrap().unwrap());
    }
    assert_eq!(recording.statements().len(), built);

    // Deactivated by zeste: refused at once.
    let update = Update::<User>::new()
        .set(User::is_active(), false)
        .filter(User::username().eq("alice"));
    db.execute(&update).await.unwrap();
    let (refused, _) = who(&*auth, &db, &bearer).await;
    assert!(refused.is_err());
}

#[zeste::test(schema, seed = "../../seed.sql")]
async fn kept_for_the_time_to_live(t: Test) {
    let db = t.db.clone();
    passwords(&db).await;
    let app = app(
        &Memory::new(),
        auth().cache_identity(Duration::from_millis(50)),
    );
    let state = app.state(db.clone());
    let bearer = token(&app, &state).await;
    let auth = state.auth.clone();
    let _ = who(&*auth, &db, &bearer).await;
    make_staff(&db, false, true).await;
    let (kept, _) = who(&*auth, &db, &bearer).await;
    assert!(!staff(&kept));
    tokio::time::sleep(Duration::from_millis(60)).await;
    let (later, built) = who(&*auth, &db, &bearer).await;
    assert!(built > 0 && staff(&later));
}

#[zeste::test(schema, seed = "../../seed.sql")]
async fn two_processes_share_the_cache_plugins_generations(t: Test) {
    let db = t.db.clone();
    passwords(&db).await;
    // Two "processes": a pool each on the same schema, one cache plugin
    // (one store) for both, as two servers on one Redis.
    let url = zeste::db::testing::database_url().unwrap();
    let schema = t.schema().unwrap().to_owned();
    let other = Db::connect_with_schema(&url, &schema).unwrap();
    let shared = zeste::cache::Cache::memory();
    let kept = || auth().cache_identity(Duration::from_secs(60));
    let a = app(&Memory::new(), kept()).with(shared.clone());
    let b = app(&Memory::new(), kept()).with(shared.clone());
    let (state_a, state_b) = (a.state(db.clone()), b.state(other.clone()));
    let bearer = token(&a, &state_a).await;
    // The sign-in wrote her `last_login`: its generation raised by a task.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let _ = who(&*state_b.auth, &other, &bearer).await;
    let (_, kept) = who(&*state_b.auth, &other, &bearer).await;
    assert_eq!(kept, 0);
    // A write in a: b's identity is stale.
    make_staff(&db, true, true).await;
    // The cache plugin raises the generations in a task of its own.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let (seen, built) = who(&*state_b.auth, &other, &bearer).await;
    assert!(built > 0 && staff(&seen));
}
