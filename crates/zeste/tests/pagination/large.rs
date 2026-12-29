//! A million rows: offset against cursor at depth, exact count against
//! estimate, when `ZESTE_TEST_LARGE` is set.

use super::*;

/// Offset against cursor at depth, exact count against estimate, on a
/// generated table (`ZESTE_TEST_LARGE` rows, an index on `(day, id)`).
#[tokio::test]
async fn large() {
    let Some(rows) = std::env::var("ZESTE_TEST_LARGE")
        .ok()
        .and_then(|n| n.parse::<u64>().ok())
    else {
        return;
    };
    let app = app();
    let Some(db) = zeste::testing::fresh_schema(&app, "paging_large").await else {
        return;
    };
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Place>(),
        zeste::schema::Table::of::<Event>(),
    ]))
    .await
    .unwrap();
    let started = std::time::Instant::now();
    db.batch_execute(&format!(
        "INSERT INTO paging_event (id, day, name, rank, place_id)
         SELECT n, DATE '2000-01-01' + (n / 500)::int, 'event ' || n, n % 7, NULL
         FROM generate_series(1, {rows}) AS n;
         ANALYZE paging_event;"
    ))
    .await
    .unwrap();
    println!("{rows} rows written in {:.1?}", started.elapsed());
    let client = Client::new(&app, &db);
    let time = |uri: String| {
        let client = client.clone();
        async move {
            // Warm, then the best of three.
            let _ = client.get(&uri).send().await;
            let mut best = std::time::Duration::MAX;
            for _ in 0..3 {
                let started = std::time::Instant::now();
                let answer = client.get(&uri).send().await;
                best = best.min(started.elapsed());
                assert_eq!(answer.status(), 200, "{uri}: {}", answer.text());
            }
            best
        }
    };
    let mut depths = vec![10, 100_000, rows - 200];
    depths.retain(|d| *d < rows);
    depths.dedup();
    println!("| depth | offset, exact count | offset, estimated count | cursor |");
    for depth in depths {
        // The row before the page, read once: the cursor's position.
        let before = get(
            &client,
            &format!("/counted_offsets?ordering=day&limit=1&offset={}", depth - 1),
        )
        .await;
        let row = &before["results"][0];
        let cursor = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(
            json!({ "o": "day", "k": "di", "v": [row["day"], row["id"]], "d": "n" }).to_string(),
        );
        let counted = time(format!(
            "/counted_offsets?ordering=day&limit=100&offset={depth}"
        ))
        .await;
        let uncounted = time(format!("/offsets?ordering=day&limit=100&offset={depth}")).await;
        let by_cursor = time(format!(
            "/events?ordering=day&page_size=100&cursor={cursor}"
        ))
        .await;
        let page = get(
            &client,
            &format!("/events?ordering=day&page_size=100&cursor={cursor}"),
        )
        .await;
        let offset = get(
            &client,
            &format!("/offsets?ordering=day&limit=100&offset={depth}"),
        )
        .await;
        assert_eq!(ids(&page), ids(&offset), "the same page at {depth}");
        println!("| {depth} | {counted:.1?} | {uncounted:.1?} | {by_cursor:.1?} |");
    }
    let started = std::time::Instant::now();
    let exact = db.count(&Query::<Event>::new()).await.unwrap();
    let counted = started.elapsed();
    let started = std::time::Instant::now();
    let estimate = db.estimate(&Query::<Event>::new()).await.unwrap();
    let estimated = started.elapsed();
    println!("count exact {exact} in {counted:.1?}, estimate {estimate} in {estimated:.1?}");
    let filter = Query::<Event>::new().filter(Event::rank().eq(3_i64));
    let started = std::time::Instant::now();
    let exact = db.count(&filter).await.unwrap();
    let counted = started.elapsed();
    let started = std::time::Instant::now();
    let estimate = db.estimate(&filter).await.unwrap();
    let estimated = started.elapsed();
    println!(
        "filtered (rank = 3): count exact {exact} in {counted:.1?}, estimate {estimate} in {estimated:.1?}"
    );
}
