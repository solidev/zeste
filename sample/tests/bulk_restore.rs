//! `bulk_restore`: rows written as they are, their keys and their dates
//! kept; the identity past them; a second run in place; all or nothing.

mod common;

use network_models::{Line, LineId, Region, RegionId};
use zeste::prelude::*;
use zeste::testing::Test;

/// A date no write of today would stamp.
fn long_ago() -> jiff::Timestamp {
    "2009-03-01T10:00:00Z".parse().unwrap()
}

fn line(id: i64, code: &str) -> Line {
    Line {
        id: LineId::new(id),
        name: format!("Line {code}"),
        code: code.into(),
        logo_id: None,
        created: long_ago(),
        updated: long_ago(),
        flags: vec!["night".into()],
        content_src: "*Line*".into(),
        content_html: "<p>as it was</p>".into(),
    }
}

fn region(id: i64, parent: Option<i64>) -> Region {
    Region {
        id: RegionId::new(id),
        name: format!("Region {id}"),
        parent_id: parent.map(RegionId::new),
        restricted: false,
        shape: None,
    }
}

async fn lines(db: &Db) -> Vec<Line> {
    db.all(&Query::<Line>::new().order_by([Line::id().asc()]))
        .await
        .unwrap()
}

/// Keys, dates and what a behaviour would write are the objects'; the
/// next row the application inserts goes past them.
#[zeste::test(seed = "../seed.sql")]
async fn rows_are_kept_as_they_are(t: Test) {
    let db = t.db.clone();
    let rows = [line(900, "A"), line(40, "B")];
    assert_eq!(db.bulk_restore(&rows).await.unwrap(), 2);
    let stored = lines(&db).await;
    let keys: Vec<i64> = stored.iter().map(|l| l.id.into_raw()).collect();
    assert_eq!(keys, [40, 900]);
    assert!(stored.iter().all(|l| l.created == long_ago()));
    assert!(stored.iter().all(|l| l.updated == long_ago()));
    assert_eq!(stored[0].content_html, "<p>as it was</p>");

    let next = line(0, "C").insert(&db).await.unwrap();
    assert!(next.id.into_raw() > 900, "{:?}", next.id);
    assert_eq!(db.bulk_restore::<Line>(&[]).await.unwrap(), 0);
}

/// Run again, the rows are replaced in place; the identity never goes
/// back, even when the rows of its last keys are gone.
#[zeste::test(seed = "../seed.sql")]
async fn again_replaces_in_place(t: Test) {
    let db = t.db.clone();
    db.bulk_restore(&[line(900, "A"), line(40, "B")])
        .await
        .unwrap();
    let gone = Delete::<Line>::new().filter(Line::id().eq(LineId::new(900)));
    db.delete(&gone).await.unwrap();
    let renamed = Line {
        name: "Renamed".into(),
        ..line(40, "B2")
    };
    assert_eq!(db.bulk_restore(&[renamed]).await.unwrap(), 1);
    let stored = lines(&db).await;
    assert_eq!(stored.len(), 1);
    assert_eq!((&*stored[0].name, &*stored[0].code), ("Renamed", "B2"));
    let next = line(0, "C").insert(&db).await.unwrap();
    assert!(next.id.into_raw() > 900, "{:?}", next.id);
}

/// More rows than a statement's: a refused one leaves nothing; a parent
/// may come after its child among the rows of one statement.
#[zeste::test(seed = "../seed.sql")]
async fn all_or_nothing(t: Test) {
    let db = t.db.clone();
    let mut rows: Vec<Line> = (1..=20_500).map(|n| line(n, &format!("L{n}"))).collect();
    rows.push(line(30_000, "L7"));
    assert!(db.bulk_restore(&rows).await.is_err());
    assert!(lines(&db).await.is_empty());
    rows.pop();
    assert_eq!(db.bulk_restore(&rows).await.unwrap(), 20_500);

    let tree = [region(501, Some(500)), region(500, None)];
    assert_eq!(db.bulk_restore(&tree).await.unwrap(), 2);

    let twice = [line(1, "X"), line(1, "Y")];
    let refused = db.bulk_restore(&twice).await.unwrap_err().to_string();
    assert!(refused.contains("two rows of (id)"), "{refused}");
    assert!(db.read_only().bulk_restore(&[line(1, "X")]).await.is_err());
}
