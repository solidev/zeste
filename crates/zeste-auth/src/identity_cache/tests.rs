//! The map's own rules, without a database: room made, generations of the
//! process raised by its writes.

use super::*;
use zeste::db::observe::Observe as _;

fn cache(capacity: usize) -> IdentityCache {
    let settings = Settings {
        ttl: Some(Duration::from_secs(60)),
        capacity,
        ..Settings::default()
    };
    IdentityCache::new(settings, "users")
}

fn entry(built: Instant) -> Entry {
    Entry {
        identity: Identity::default(),
        built,
        database: "default".into(),
        tables: vec!["users".into()],
        generations: vec!["0".into()],
    }
}

#[test]
fn a_full_map_drops_its_oldest() {
    let cache = cache(2);
    let now = Instant::now();
    let mut map = cache.map.held();
    map.entries
        .insert(1.into(), entry(now - Duration::from_secs(3)));
    map.entries
        .insert(2.into(), entry(now - Duration::from_secs(1)));
    cache.make_room(&mut map);
    assert_eq!(
        map.entries.keys().collect::<Vec<_>>(),
        [&zeste::query::UserKey::Int(2)]
    );
}

#[tokio::test]
async fn the_process_writes_raise_its_generations() {
    let cache = cache(10);
    let tables = vec!["users".to_owned(), "groups".to_owned()];
    assert_eq!(cache.source.read("default", &tables).await, ["0", "0"]);
    cache.source.local.committed("default", &["groups"]);
    assert_eq!(cache.source.read("default", &tables).await, ["0", "1"]);
    assert_eq!(cache.source.read("other", &tables).await, ["0", "0"]);
}
