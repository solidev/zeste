//! A workbook of several sheets, with totals, made by a job and kept in the
//! storage: no request asks for it.

use std::io::Cursor;

use calamine::{Data, Reader};
use jiff::civil::date;
use serde::{Deserialize, Serialize};
use zeste::api::export::{Cell, Sheet, SheetColumn};
use zeste::export::{Style, Xlsx};
use zeste::jobs::{Job, JobCtx, JobError, Jobs, Outcome};
use zeste::storage::Storage;
use zeste::testing::Test;

// ANCHOR: sheets
/// What was sold, and its total below.
fn sales() -> Sheet {
    let column = |label: &str, width: f64, style: Option<&str>| SheetColumn {
        label: label.to_owned(),
        width: Some(width),
        style: style.map(str::to_owned),
        ..SheetColumn::default()
    };
    let sold = [(date(2026, 12, 1), 1250.5), (date(2026, 12, 2), 980.0)];
    Sheet {
        name: "Sales".to_owned(),
        columns: vec![
            column("Day", 12.0, None),
            column("Amount", 14.0, Some("money")),
        ],
        rows: sold
            .iter()
            .map(|(day, amount)| vec![Cell::Date(*day), Cell::Number(*amount)])
            .collect(),
        footer: vec![
            Cell::from("Total"),
            Cell::Number(sold.iter().map(|(_, amount)| amount).sum()),
        ],
    }
}
// ANCHOR_END: sheets

fn refunds() -> Sheet {
    Sheet {
        name: "Refunds".to_owned(),
        columns: vec![SheetColumn {
            label: "Day".to_owned(),
            ..SheetColumn::default()
        }],
        rows: vec![vec![Cell::Date(date(2026, 12, 3))]],
        footer: Vec::new(),
    }
}

// ANCHOR: job
#[derive(Debug, Serialize, Deserialize)]
struct MonthlyAccounts {
    month: String,
}

impl Job for MonthlyAccounts {
    const NAME: &'static str = "accounts.monthly";

    async fn run(self, ctx: &JobCtx) -> Result<(), JobError> {
        let storage = ctx
            .service::<Storage>()
            .ok_or_else(|| JobError::fatal("no storage"))?;
        let bytes = Xlsx::new()
            .style("money", Style::new().number_format("#,##0.00"))
            .workbook(&[sales(), refunds()])?;
        let key = format!("accounts/{}.xlsx", self.month);
        storage.put(&key, &bytes).await?;
        Ok(())
    }
}
// ANCHOR_END: job

fn app() -> zeste::Application {
    let folder = concat!(env!("CARGO_TARGET_TMPDIR"), "/workbook");
    sample::bare_app()
        .with(Jobs::new().job::<MonthlyAccounts>())
        .with(Storage::local(folder).unwrap())
}

#[zeste::test(app = app())]
async fn a_job_keeps_a_workbook_of_two_sheets(t: Test) {
    let month = "2026-12".to_owned();
    let jobs = t.jobs().jobs().clone();
    jobs.queue(&t.db, MonthlyAccounts { month }).await.unwrap();
    let ran = t.jobs().run_all().await;
    assert_eq!(ran, [("accounts.monthly".to_owned(), Outcome::Done)]);

    let storage = Storage::local(concat!(env!("CARGO_TARGET_TMPDIR"), "/workbook")).unwrap();
    let bytes = storage.get("accounts/2026-12.xlsx").await.unwrap().unwrap();
    let mut book: calamine::Xlsx<_> = calamine::Xlsx::new(Cursor::new(bytes)).unwrap();
    assert_eq!(book.sheet_names(), ["Sales", "Refunds"]);

    let sales = book.worksheet_range("Sales").unwrap();
    assert_eq!(
        sales.height(),
        5,
        "a header, two rows, an empty one, the total"
    );
    assert_eq!(sales.get((2, 1)), Some(&Data::Float(980.0)));
    assert_eq!(sales.get((3, 0)), Some(&Data::Empty));
    assert_eq!(sales.get((4, 0)), Some(&Data::String("Total".to_owned())));
    assert_eq!(sales.get((4, 1)), Some(&Data::Float(2230.5)));
    let refunds = book.worksheet_range("Refunds").unwrap();
    assert_eq!(refunds.height(), 2);
}
