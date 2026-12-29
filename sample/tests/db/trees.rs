//! Trees: their walks, read and in a sub-query.

use super::*;

#[zeste::test(seed = "../../seed.sql")]
async fn trees(t: Test) {
    let db = t.db.clone();
    // Depth-first, siblings by name: each region, then what is below it.
    let tree = Region::tree_by_text(Region::name().expr());
    let listed = Query::<Region>::new()
        .with_tree(&tree)
        .select((Region::id(), tree.depth(), tree.path()))
        .order_by([tree.asc()]);
    insta::assert_snapshot!("tree_depth_first", listed.to_sql().unwrap().to_string());
    let rows = db.rows(&listed).await.unwrap(); // Vec<(RegionId, i64, Vec<RegionId>)>
    let raw = |ids: Vec<RegionId>| ids.into_iter().map(Id::into_raw).collect::<Vec<_>>();
    let rows: Vec<_> = rows
        .into_iter()
        .map(|(id, depth, path)| (id.into_raw(), depth, raw(path)))
        .collect();
    assert_eq!(
        rows,
        vec![
            (1, 0, vec![1]),
            (2, 1, vec![1, 2]),
            (3, 2, vec![1, 2, 3]),
            (4, 1, vec![1, 4]),
            (5, 0, vec![5]),
        ]
    );
    // The stations of each region and of the regions below it, for several
    // regions in one query.
    let down = Region::descendants_of(vec![Id::new(1), Id::new(2), Id::new(5)]);
    let select = Query::<Region>::new()
        .with(&down)
        .filter(Region::id().raw().in_([1, 2, 5]))
        .select((
            Region::id(),
            Query::<Station>::new()
                .join_cte(&down.r(), Station::region_id().eq(down.c().key()))
                .filter(down.c().start().eq(Region::id().outer()))
                .scalar_count(),
        ))
        .order_by([Region::id().asc()]);
    let rows = db.rows(&select).await.unwrap();
    assert_eq!(
        rows,
        vec![(Id::new(1), 5), (Id::new(2), 3), (Id::new(5), 1)]
    );
    // The walk's own rows, typed: the depth below each starting row.
    let mut walked: Vec<_> = db
        .rows(&down.rows())
        .await
        .unwrap()
        .into_iter()
        .map(|d| (d.start.into_raw(), d.key.into_raw(), d.depth, d.level))
        .collect();
    walked.sort();
    assert_eq!(
        walked,
        vec![
            (1, 1, 0, None),
            (1, 2, 1, None),
            (1, 3, 2, None),
            (1, 4, 1, None),
            (2, 2, 0, None),
            (2, 3, 1, None),
            (5, 5, 0, None),
        ]
    );
    let up = Region::ancestors_of([Id::new(3)]);
    let mut climbed: Vec<_> = db
        .rows(&up.rows())
        .await
        .unwrap()
        .into_iter()
        .map(|a| (a.key.into_raw(), a.parent.map(Id::into_raw), a.height))
        .collect();
    climbed.sort();
    assert_eq!(
        climbed,
        vec![(1, None, 2), (2, Some(1), 1), (3, Some(2), 0)]
    );

    // Nothing in the database forbids a region from being above itself:
    // the tree queries still end.
    db.batch_execute("UPDATE network_region SET parent_id = 3 WHERE id = 1")
        .await
        .unwrap();
    let below = Region::descendants(Id::new(2));
    let select = Query::<Region>::new()
        .with(&below)
        .join_cte(&below.r(), Region::id().eq(below.c().key()))
        .select(Region::id().raw())
        .order_by([Region::id().asc()]);
    let rows = db.rows(&select).await.unwrap();
    assert_eq!(rows, vec![(1,), (2,), (3,), (4,)]);
}

#[zeste::test(seed = "../../seed.sql")]
async fn walks_of_a_tree_in_a_sub_query(t: Test) {
    let db = t.db.clone();
    // France (1) > Bretagne (2) > Finistère (3); France > Occitanie (4);
    // Italia (5), a second root. Levels: France and Italia 0.
    assert_eq!(keys(&db, Region::subtree(vec![1])).await, [1, 2, 3, 4]);
    assert_eq!(
        keys(&db, Region::subtree(1).without_self()).await,
        [2, 3, 4]
    );
    assert_eq!(keys(&db, Region::subtree(1).max_down(1)).await, [1, 2, 4]);
    assert_eq!(keys(&db, Region::subtree(2).max_down(0)).await, [2]);
    assert_eq!(
        keys(&db, Region::subtree(vec![1, 5]).down_to_level(1)).await,
        [1, 2, 4, 5]
    );
    assert_eq!(
        keys(&db, Region::subtree(vec![1, 5]).at_level(2)).await,
        [3]
    );
    // Bretagne is not entered, nor what is below it.
    let bretagne = || Region::name().eq("Bretagne");
    assert_eq!(
        keys(&db, Region::subtree(1).stop_at(bretagne())).await,
        [1, 4]
    );
    // The rows whose region, or an ancestor, is named so: one walk down.
    assert_eq!(
        keys(&db, Region::subtree_where(Region::name().like("Bre%"))).await,
        [2, 3]
    );

    assert_eq!(keys(&db, Region::ancestry(vec![3])).await, [1, 2, 3]);
    assert_eq!(keys(&db, Region::ancestry(3).max_up(1)).await, [2, 3]);
    assert_eq!(keys(&db, Region::ancestry(3).without_self()).await, [1, 2]);
    assert_eq!(keys(&db, Region::ancestry(3).up_to_level(1)).await, [2, 3]);
    assert_eq!(
        keys(&db, Region::ancestry(vec![3, 4]).at_level(1)).await,
        [2, 4]
    );
    assert_eq!(
        keys(
            &db,
            Region::ancestry_where(Region::name().eq("Finistère")).at_level(0)
        )
        .await,
        [1]
    );
    // A walk started from another: Finistère's level-1 ancestor, and below.
    assert_eq!(
        keys(&db, Region::subtree(Region::ancestry(3).at_level(1))).await,
        [2, 3]
    );

    // In a sub-query, as a filter of another model.
    let stations = Query::<Station>::new()
        .filter(Station::region_id().in_sub(Region::subtree_where(Region::name().eq("Bretagne"))))
        .select(Station::id().raw())
        .order_by([Station::id().asc()]);
    let rows = db.rows(&stations).await.unwrap();
    assert_eq!(rows, vec![(2,), (3,), (4,)]);

    // The nearest starting row of each: France and Bretagne both start,
    // each stops at the other.
    let both = || Region::name().in_(["France", "Bretagne"]);
    let pairs = |rows: Vec<(RegionId, RegionId)>| {
        let mut raw: Vec<_> = rows
            .into_iter()
            .map(|(s, k)| (s.into_raw(), k.into_raw()))
            .collect();
        raw.sort();
        raw
    };
    let rows = db
        .rows(&Region::subtree_where(both()).stop_at(both()).with_start())
        .await
        .unwrap();
    assert_eq!(pairs(rows), vec![(1, 1), (1, 4), (2, 2), (2, 3)]);
    let rows = db
        .rows(&Region::ancestry(vec![3, 4]).with_start())
        .await
        .unwrap();
    assert_eq!(pairs(rows), vec![(3, 1), (3, 2), (3, 3), (4, 1), (4, 4)]);

    // Paths from the root, for a page's rows.
    let paths = Region::paths(&db, [3, 4, 5, 99].map(Id::new).to_vec(), Region::name())
        .await
        .unwrap();
    let names =
        |id: i64| -> Vec<String> { paths[&Id::new(id)].iter().map(|(_, n)| n.clone()).collect() };
    assert_eq!(names(3), ["France", "Bretagne", "Finistère"]);
    assert_eq!(names(4), ["France", "Occitanie"]);
    assert_eq!(names(5), ["Italia"]);
    assert_eq!(paths[&Id::new(3)][0].0, 1);
    assert!(!paths.contains_key(&Id::new(99)));

    // A cycle: the walks end; a row without a root has no level.
    db.batch_execute("UPDATE network_region SET parent_id = 5 WHERE id = 5")
        .await
        .unwrap();
    assert_eq!(keys(&db, Region::subtree(5)).await, [5]);
    assert_eq!(keys(&db, Region::ancestry(5)).await, [5]);
    assert!(keys(&db, Region::subtree(5).at_level(0)).await.is_empty());
}
