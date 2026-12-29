//! permissions-objects.md

use network_models::{Line, LineId, LineLevel};
use zeste::api::Identity;
use zeste::db::Db;
use zeste::prelude::*;

use crate::show;

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // Alice (3), in the group `shippers` (2); Line 901 hers to edit, 902
    // her group's to read.
    db.batch_execute(
        "INSERT INTO network_line (id, code, name, created, updated)
           VALUES (901, 'G1', 'Granted', now(), now()), (902, 'G2', 'Shared', now(), now());
         INSERT INTO network_line_grant (target_id, user_id, group_id, permission)
           VALUES (901, 3, NULL, 'EDIT'), (902, NULL, 2, 'READ');",
    )
    .await?;
    let alice = Identity {
        id: 3.into(),
        group_ids: vec![2].into(),
        ..Identity::default()
    };
    // ANCHOR: granted
    let editable = Query::<Line>::new().filter(Line::granted(&alice, LineLevel::Edit));
    // ANCHOR_END: granted
    show::cond("grants-granted", editable.to_sql());
    let ids: Vec<(LineId,)> = db.rows(&editable.clone().select((Line::id(),))).await?;
    show::value(
        "grants-granted",
        ids.into_iter().map(|(id,)| id).collect::<Vec<_>>(),
    );
    // ANCHOR: levels
    let ctx = zeste::api::Ctx::new(db.clone(), Some(alice.clone()));
    let ids = [LineId::new(901), LineId::new(902)];
    let levels = Line::levels(&ctx, &ids).await?;
    // ANCHOR_END: levels
    let mut levels: Vec<_> = levels.into_iter().collect();
    levels.sort_by_key(|(id, _)| id.into_raw());
    show::rows("grants-levels", levels);
    db.batch_execute("DELETE FROM network_line WHERE id IN (901, 902)")
        .await?;
    Ok(())
}
