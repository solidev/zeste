//! queries/writing.md: creating or updating one object (`get_or_create`,
//! `update_or_create`), and writing many rows (`bulk_create`,
//! `bulk_update`). The SQL each sends is recorded by an observer.

use std::sync::{Arc, Mutex};

use fleet_models::{Train, TrainColumn, TrainId, TrainUnique};
use network_models::StationId;
use zeste::db::Db;
use zeste::db::observe::{Observe, Statement};
use zeste::prelude::*;

use crate::show;

/// The SQL of the statements run while it records.
#[derive(Default)]
struct Recorder(Mutex<Option<Vec<String>>>);

impl Observe for Recorder {
    fn statement(&self, statement: &Statement<'_>) {
        if let Some(list) = self.0.lock().unwrap().as_mut() {
            list.push(statement.sql.to_owned());
        }
    }
}

impl Recorder {
    fn start(&self) {
        *self.0.lock().unwrap() = Some(Vec::new());
    }

    /// The statements recorded since `start`, in out/NAME.sql.
    fn show(&self, name: &str) {
        let list = self.0.lock().unwrap().take().unwrap_or_default();
        show::text_as(name, "sql", &list.join(";\n\n"));
    }
}

fn new_train(number: &str, name: &str) -> Train {
    Train {
        id: Id::new(0),
        number: number.into(),
        name: name.into(),
        kind: "passenger".into(),
        status: "active".into(),
        depot_id: StationId::new(1),
    }
}

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    let recorder = Arc::new(Recorder::default());
    db.observe(recorder.clone());
    let tx = db.begin().await?;
    let db = tx.db();

    recorder.start();
    // ANCHOR: get-or-create
    let wanted = new_train("TGV9", "L'Étoile du Nord");
    let (train, created): (Train, bool) = db.get_or_create(&wanted, TrainUnique::Number).await?;
    // ANCHOR_END: get-or-create
    recorder.show("writing-get-or-create");
    show::value("writing-get-or-create", (&train.number, created));

    recorder.start();
    // ANCHOR: update-or-create
    let renamed = Train {
        name: "Étoile du Nord".into(),
        ..wanted.clone()
    };
    let (train, created) = db
        .update_or_create(&renamed, TrainUnique::Number, &[TrainColumn::Name])
        .await?;
    // ANCHOR_END: update-or-create
    recorder.show("writing-update-or-create");
    show::value("writing-update-or-create", (&train.name, created));

    // ANCHOR: by-columns
    let (train, created) = db.get_or_create(&renamed, &[TrainColumn::Name]).await?;
    // ANCHOR_END: by-columns
    show::value("writing-by-columns", (&train.number, created));

    recorder.start();
    // ANCHOR: bulk-create
    let trains: Vec<Train> = (1..=3)
        .map(|n| new_train(&format!("RE{n}"), &format!("Regional {n}")))
        .collect();
    let made: Vec<Train> = db.bulk_create(&trains).await?;
    // ANCHOR_END: bulk-create
    recorder.show("writing-bulk-create");
    show::rows(
        "writing-bulk-create",
        made.iter().map(|t| (t.id, &t.number)),
    );

    recorder.start();
    // ANCHOR: bulk-conflicts
    let again = vec![
        new_train("RE1", "Regional One"),
        new_train("RE4", "Regional 4"),
    ];
    let conflicts = Conflicts::update(TrainUnique::Number, &[TrainColumn::Name]);
    let written = db.bulk_create_with(&again, conflicts).await?;
    // ANCHOR_END: bulk-conflicts
    recorder.show("writing-bulk-conflicts");
    show::rows(
        "writing-bulk-conflicts",
        written.iter().map(|t| (t.id, &t.number, &t.name)),
    );

    recorder.start();
    // ANCHOR: bulk-update
    let retired: Vec<Train> = made
        .into_iter()
        .map(|t| Train {
            status: "retired".into(),
            ..t
        })
        .collect();
    let changed: u64 = db.bulk_update(&retired, &[TrainColumn::Status]).await?;
    // ANCHOR_END: bulk-update
    recorder.show("writing-bulk-update");
    show::value("writing-bulk-update", changed);

    recorder.start();
    // ANCHOR: bulk-restore
    let imported = vec![
        Train {
            id: TrainId::new(4001),
            ..new_train("OLD1", "Le Mistral")
        },
        Train {
            id: TrainId::new(4002),
            ..new_train("OLD2", "Le Capitole")
        },
    ];
    let written: u64 = db.bulk_restore(&imported).await?;
    // ANCHOR_END: bulk-restore
    recorder.show("writing-bulk-restore");
    show::value("writing-bulk-restore", written);

    tx.rollback().await?;
    Ok(())
}
