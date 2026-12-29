//! A list of choices: models/custom-types.md, queries/lookups.md.

use zeste::db::Db;
use zeste::prelude::*;
use zeste::schema::Table;

use crate::lab::*;
use crate::show;

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    show::text("ddl-note", &zeste::db::schema::ddl(&[Table::of::<Note>()]));
    db.batch_execute(&zeste::db::schema::ddl(&[Table::of::<Note>()]))
        .await?;
    db.batch_execute(
        "INSERT INTO lab_note (labels) VALUES ('{urgent}'), ('{urgent,later}'),
             ('{old,later,old}'), ('{}'), ('{older}')",
    )
    .await?;

    // ANCHOR: read
    let notes = db
        .all(&Query::<Note>::new().order_by([Note::id().asc()]))
        .await?;
    // ANCHOR_END: read
    show::rows(
        "arrays-read",
        notes.iter().map(|n| (n.id, n.labels.clone())),
    );

    // ANCHOR: lookups
    let any = Query::<Note>::new().filter(Note::labels().overlaps([NoteLabel::Later]));
    let every =
        Query::<Note>::new().filter(Note::labels().contains([NoteLabel::Urgent, NoteLabel::Later]));
    // ANCHOR_END: lookups
    show::cond("arrays-overlaps", any.to_sql());
    show::cond("arrays-contains", every.to_sql());
    show::value(
        "arrays-counts",
        (db.count(&any).await?, db.count(&every).await?),
    );

    // ANCHOR: strict-read
    let refused = db.all(&Query::<StrictNote>::new()).await;
    // ANCHOR_END: strict-read
    show::refused(
        "arrays-strict-read",
        refused.err().map(|e| e.to_string()).unwrap_or_default(),
    );

    let strict = db.check_choices(&[Table::of::<StrictNote>()]).await?;
    let kept = db.check_choices(&[Table::of::<Note>()]).await?;
    show::text("arrays-dbcheck", &format!("{}\n{}\n", strict[0], kept[0]));

    // ANCHOR: input
    let body = zeste::api::serde_json::json!({ "labels": ["urgent", "old"] });
    let refused = <NoteIn as zeste::api::Input>::parse(&body, false);
    // ANCHOR_END: input
    show::text(
        "arrays-input",
        &format!(
            "{}\n",
            refused
                .err()
                .map(|e| e.body().to_string())
                .unwrap_or_default()
        ),
    );

    let mut components = zeste::api::openapi::Components::default();
    let schema = <Vec<StrictLabel> as zeste::api::openapi::JsonSchema>::schema(&mut components);
    show::text(
        "arrays-schema",
        &format!("{}\n", zeste::api::serde_json::to_string_pretty(&schema)?),
    );
    Ok(())
}
