
#[tokio::test(flavor = "multi_thread")]
async fn every_resource_answers() {
    let (Ok(source), Ok(rebuild)) = (
        std::env::var("ZESTE_INSPECT_SOURCE"),
        std::env::var("ZESTE_INSPECT_REBUILD"),
    ) else {
        return;
    };
    let fresh = Db::connect_fresh_schema(&rebuild, SCHEMA).await.expect("a schema");
    zeste::migrations::migrate(&fresh, app::app().migrations(), false)
        .await
        .expect("the migrations");
    let separator = if rebuild.contains('?') { '&' } else { '?' };
    let to = Db::connect(&format!(
        "{rebuild}{separator}options=-csearch_path%3D{SCHEMA},public%20-csession_replication_role%3Dreplica"
    ))
    .expect("the rebuilt schema");
    let app = app::app().auth(Superuser);
    let from = app.router(app.state(Db::connect(&source).expect("the source")));
    let to = app.router(app.state(to));

    let mut failures = Vec::new();
    let mut rows = 0;
    for (path, key, identity, generated) in RESOURCES {
        let (status, _) = call(&from, "GET", &format!("/{path}"), false, None).await;
        if !matches!(status, 401 | 403) {
            failures.push(format!("{path}: anonymous, {status}"));
        }
        let (status, page) = call(&from, "GET", &format!("/{path}?page_size=5"), true, None).await;
        let Some(listed) = page["results"].as_array() else {
            failures.push(format!("{path}: listed, {status} {page}"));
            continue;
        };
        for row in listed {
            let body = written(row, key, *identity, generated);
            let (status, created) = call(&to, "POST", &format!("/{path}"), true, Some(&body)).await;
            if status != 201 {
                failures.push(format!("{path}: created, {status} {created}"));
                break;
            }
            if written(&created, key, *identity, generated) != body {
                failures.push(format!("{path}: created as {created}, sent {body}"));
                break;
            }
            // A key in a URL as it is: a number, or a UUID's text unquoted.
            let id = match &created[*key] {
                serde_json::Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            let at = format!("/{path}/{id}");
            let (status, changed) = call(&to, "PATCH", &at, true, Some(&body)).await;
            if status != 200 {
                failures.push(format!("{path}: changed, {status} {changed}"));
                break;
            }
            let (status, answer) = call(&to, "DELETE", &at, true, None).await;
            if !matches!(status, 200 | 204) {
                failures.push(format!("{path}: deleted, {status} {answer}"));
                break;
            }
            let (status, _) = call(&to, "GET", &at, true, None).await;
            if status != 404 {
                failures.push(format!("{path}: read after its deletion, {status}"));
                break;
            }
            rows += 1;
        }
    }
    Db::connect(&rebuild)
        .unwrap()
        .batch_execute(&format!("DROP SCHEMA {SCHEMA} CASCADE"))
        .await
        .unwrap();
    assert!(
        failures.is_empty(),
        "{} resources failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
    println!(
        "{rows} rows created, changed and deleted through {} resources",
        RESOURCES.len()
    );
}
