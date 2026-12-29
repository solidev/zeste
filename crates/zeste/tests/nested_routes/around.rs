//! What works around a call: the cache (each form kept apart), the hooks
//! (`Call::parents`), the test client's forms.

use super::*;

#[tokio::test]
async fn the_cache_keeps_each_form_and_a_write_makes_them_stale() {
    let app = app();
    let Some(db) = database(&app, "nest_cache").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let first = client.get("/stations/st_1/notes").await;
    assert_eq!(first.header("x-zeste-cache"), Some("miss"));
    let again = client.get("/stations/st_1/notes").await;
    assert_eq!(again.header("x-zeste-cache"), Some("hit"));
    // Another parent, another form: answers of their own.
    let other = client.get("/stations/st_2/notes").await;
    assert_eq!(other.header("x-zeste-cache"), Some("miss"));
    let chained = client.get("/regions/1/stations/st_1/notes").await;
    assert_eq!(chained.header("x-zeste-cache"), Some("miss"));
    // A write through the flat routes: every form stale.
    client
        .post("/notes")
        .json(&json!({ "text": "new", "station": "st_1" }))
        .await
        .assert_status(201);
    let after = client.get("/stations/st_1/notes").await;
    assert_eq!(after.header("x-zeste-cache"), Some("miss"));
    assert_eq!(ids(&after.json()).len(), 3);
    let chained = client.get("/regions/1/stations/st_1/notes").await;
    assert_eq!(chained.header("x-zeste-cache"), Some("miss"));
    assert_eq!(ids(&chained.json()).len(), 3);
    // A write to a parent: the forms below it stale too.
    client.get("/regions/1/stations/st_1/notes").await;
    db.batch_execute("UPDATE nest_station SET hidden = true WHERE id = 1")
        .await
        .unwrap();
    let _ = client
        .patch("/stations/st_2")
        .as_identity(staff())
        .json(&json!({ "name": "Quimper" }))
        .await;
    let hidden = client
        .get("/regions/1/stations/st_1/notes")
        .unchecked()
        .await;
    assert_eq!(hidden.status(), 404);
}

#[tokio::test]
async fn a_form_is_not_kept_by_mode() {
    // Kept per rule, a form's answer would go from a user who may see
    // the region to one who may not: the notes' rule is everyone's.
    let app = Application::new("Nested", "1")
        .with(
            zeste::cache::Cache::memory()
                .resource_by::<NoteResource>(Duration::from_secs(60), zeste::cache::By::Mode),
        )
        .api(
            Api::new("network")
                .resource::<RegionResource>()
                .resource::<StationResource>()
                .resource::<NoteResource>(),
        );
    let Some(db) = database(&app, "nest_cache_mode").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let path = "/regions/2/stations/st_3/notes";
    let seen = client.get(path).as_identity(staff()).await;
    assert_eq!(seen.status(), 200);
    let again = client.get(path).as_identity(staff()).await;
    assert_eq!(again.header("x-zeste-cache"), Some("hit"));
    let anonymous = client.get(path).unchecked().await;
    assert_eq!(anonymous.status(), 404);
    // The resource's own list is kept by rule, as before.
    client.get("/notes").await;
    let flat = client.get("/notes").as_identity(staff()).await;
    assert_eq!(flat.header("x-zeste-cache"), Some("hit"));
}

/// A call's form and its parents, as a hook is told them.
type Told = (Option<&'static str>, Vec<(String, String)>);

/// What the hooks were told of each call's parents.
#[derive(Clone, Default)]
struct Hooked(Arc<Mutex<Vec<Told>>>);

impl Around for Hooked {
    fn around<'a>(
        &'a self,
        call: &'a Call<'a>,
        next: Next<'a>,
    ) -> BoxFuture<'a, zeste::api::Answer> {
        let parents = call
            .parents()
            .into_iter()
            .map(|(segment, key)| (segment.to_owned(), key.to_owned()))
            .collect();
        self.0.lock().unwrap().push((call.form(), parents));
        next.run(call)
    }
}

impl zeste::api::Plugin for Hooked {
    fn install(self, setup: &mut zeste::api::Setup) {
        setup.around(self);
    }
}

#[tokio::test]
async fn the_hooks_are_given_the_parents() {
    let seen = Hooked::default();
    let app = app().with(seen.clone());
    let Some(db) = database(&app, "nest_hooks").await else {
        return;
    };
    let client = Client::new(&app, &db);
    client.get("/regions/1/stations/st_2/notes/3").await;
    client.get("/notes/3").await;
    let calls = seen.0.lock().unwrap().clone();
    assert_eq!(
        calls,
        [
            (
                Some("in_region_station"),
                vec![
                    ("region".to_owned(), "1".to_owned()),
                    ("station".to_owned(), "st_2".to_owned())
                ]
            ),
            (None, vec![]),
        ]
    );
}

#[tokio::test]
async fn the_test_client_targets_a_form() {
    let app = app();
    let Some(db) = database(&app, "nest_client").await else {
        return;
    };
    let client = Client::new(&app, &db);
    // One parent: its key, typed (another table's does not compile) or raw.
    let notes = client
        .nested(NoteResource::station, StationId::new(1))
        .list()
        .await;
    assert_eq!(notes.results.len(), 2);
    let notes = client.nested(NoteResource::station, 2).list().await;
    assert_eq!(notes.results.len(), 1);
    // Two levels: a tuple, the outermost first.
    let chain = client.nested(NoteResource::in_region_station, (1, 1));
    assert_eq!(chain.path(), "/regions/1/stations/st_1/notes");
    let note = chain.retrieve(2).await;
    assert_eq!(note.text.as_deref(), Some("rainy"));
    let created = chain.create(&json!({ "text": "calm" })).await;
    assert_eq!(created.station_id, Some(StationId::new(1)));
    let id = created.id.unwrap();
    let changed = chain.partial_update(id, &json!({ "text": "still" })).await;
    assert_eq!(changed.text.as_deref(), Some("still"));
    let shout = chain.action("shout").on(id).send().await;
    assert_eq!(shout.json(), json!("STILL"));
    let count = chain.action("count").send().await;
    assert_eq!(count.json(), json!(3));
    chain.destroy(id).await.assert_status(204);
    let missing = chain.retrieve(3).send().await;
    assert_eq!(missing.status(), 404);
    // A form of the stations themselves, and the cursor's pages.
    let stations = client.nested(StationResource::in_region, 1).list().await;
    assert_eq!(stations.results.len(), 2);
    let page = client
        .nested(ReservationResource::passenger, PassengerId::new(1))
        .list()
        .await;
    assert_eq!(page.results.len(), 2);
    let wagons = client.nested(WagonResource::train, 1).list().await;
    assert_eq!(wagons.results.len(), 2);
}
