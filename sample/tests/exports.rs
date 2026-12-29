//! Lists as spreadsheets: the stations' export serializers, xlsx read
//! back, CSV, and a resource without one.

use std::io::Cursor;

use calamine::{Data, Reader, Xlsx};
use jiff::ToSpan as _;
use jiff::civil::{Date, date};
use zeste::testing::Test;

/// The date a spreadsheet's number of days is, before 1900 too (calamine's
/// own reading stops there).
fn day(serial: f64) -> Date {
    // Excel has a 29 February 1900: the days after it count one more.
    let first = date(1899, 12, if serial > 59.0 { 30 } else { 31 });
    first + (serial as i64).days()
}

/// The sheet's cells, as text: what a person sees.
fn sheet(bytes: &[u8], name: &str) -> Vec<Vec<String>> {
    let mut workbook: Xlsx<_> = Xlsx::new(Cursor::new(bytes.to_vec())).expect("a workbook");
    let range = workbook.worksheet_range(name).expect("the sheet");
    range
        .rows()
        .map(|row| {
            row.iter()
                .map(|cell| match cell {
                    Data::Empty => String::new(),
                    Data::String(s) => s.clone(),
                    Data::Float(f) => f.to_string(),
                    Data::Int(i) => i.to_string(),
                    Data::Bool(b) => b.to_string(),
                    // A spreadsheet's time is a fraction of a day, its
                    // duration a number of days.
                    Data::DateTime(d) if (0.0..1.0).contains(&d.as_f64()) => {
                        let (_, _, _, h, m, s, _) = d.to_ymd_hms_milli();
                        format!("time {h:02}:{m:02}:{s:02}")
                    }
                    Data::DateTime(d) => format!("date {}", day(d.as_f64())),
                    other => format!("{other:?}"),
                })
                .collect()
        })
        .collect()
}

#[zeste::test(seed = "../seed.sql")]
async fn stations_as_a_spreadsheet(t: Test) {
    let staff = t.client().token("staff-token");

    let answer = staff.get("/stations?format=xlsx&ordering=code").await;
    answer.assert_status(200);
    assert_eq!(
        answer.header("content-type"),
        Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
    );
    assert!(
        answer
            .header("content-disposition")
            .unwrap()
            .starts_with("attachment; filename=\"stations-")
    );
    let rows = sheet(answer.bytes(), "Stations");
    // The region is a nested output asked for: not here. A column per
    // service, in the order they first appear.
    assert_eq!(
        rows[0],
        [
            "Code",
            "Nom",
            "Ville",
            "Ouverte le",
            "Ouvre à",
            "Quais",
            "Photo",
            "Position",
            "WIFI",
            "LIFT",
            "BIKES"
        ]
    );
    assert_eq!(rows.len(), 7, "a header and six stations");
    assert_eq!(
        rows[1],
        ["BRE", "Brest", "Brest", "", "", "6", "", "", "x", "", ""]
    );
    // A date is a date, a time a time; every service of Paris.
    assert_eq!(
        rows[3][..6],
        [
            "PAR",
            "Paris Montparnasse",
            "Paris",
            "date 1840-09-10",
            "time 05:30:00",
            "28"
        ]
    );
    assert_eq!(rows[3][8..], ["x", "x", "x"]);

    // The fields asked for: their columns only; a nested one brings its own.
    let answer = staff
        .get("/stations?format=xlsx&ordering=code&fields=code,name,region_details")
        .await;
    let rows = sheet(answer.bytes(), "Stations");
    assert_eq!(rows[0], ["Code", "Nom", "Région"]);
    assert_eq!(rows[1], ["BRE", "Brest", "Finistère"]);

    // Another export, by its name; an unknown one is refused.
    let answer = staff
        .get("/stations?format=xlsx&export=short&city=Rennes")
        .await;
    assert_eq!(
        sheet(answer.bytes(), "Stations"),
        [vec!["Code", "Nom"], vec!["REN", "Rennes"]]
    );
    staff
        .get("/stations?format=xlsx&export=nope")
        .await
        .assert_status(400);
    // A format the application does not have: 404, as DRF; `json` is known.
    staff.get("/stations?format=yaml").await.assert_status(404);
    staff
        .get("/stations/1?format=yaml")
        .await
        .assert_status(404);
    let answer = staff.get("/stations?format=json").await;
    assert!(
        answer
            .assert_status(200)
            .header("content-type")
            .unwrap()
            .contains("json")
    );

    // Asked for by `Accept`, as a real Django application's front end does.
    let answer = staff
        .get("/stations")
        .header("accept", "application/xlsx")
        .await;
    assert!(
        answer
            .assert_status(200)
            .header("content-type")
            .unwrap()
            .contains("spreadsheetml")
    );
    // JSON stays JSON.
    let answer = staff
        .get("/stations")
        .header("accept", "application/json")
        .await;
    assert_eq!(answer.header("content-type"), Some("application/json"));

    // CSV, as Excel opens it in French: `;` and a byte-order mark.
    let answer = staff
        .get("/stations?format=csv&ordering=code&fields=code,name,services")
        .await;
    assert_eq!(
        answer.assert_status(200).header("content-type"),
        Some("text/csv; charset=utf-8")
    );
    let text = answer.text();
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
    assert_eq!(lines[0], "Code;Nom;WIFI;LIFT;BIKES");
    assert_eq!(lines[1], "BRE;Brest;x;;");

    // One object.
    let answer = staff.get("/stations/1?format=csv&fields=code,name").await;
    assert!(
        answer
            .assert_status(200)
            .header("content-disposition")
            .unwrap()
            .contains("stations-1.csv")
    );
    assert_eq!(
        answer
            .text()
            .trim_start_matches('\u{feff}')
            .lines()
            .collect::<Vec<_>>(),
        ["Code;Nom", "PAR;Paris Montparnasse"]
    );

    // A resource without an export serializer: a column per field.
    let text = staff
        .get("/regions?format=csv&ordering=id")
        .await
        .assert_status(200)
        .text();
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
    assert_eq!(lines[0], "id;name;restricted;parent");
    assert_eq!(lines[1], "1;France;false;");
    assert_eq!(lines.len(), 6);

    // A time and an interval: their text in CSV; a time cell and a
    // duration (`[h]:mm:ss`) in a spreadsheet. The columns in the
    // serializer's order: its key, its fields written, then the model's.
    let text = staff
        .get("/journeys?format=csv&ordering=code&fields=code,duration")
        .await
        .assert_status(200)
        .text();
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
    assert_eq!(
        lines[..3],
        [
            "id;duration;code;status",
            "1;PT4H;J100;planned",
            "2;PT10H;J200;planned"
        ]
    );
    let text = staff
        .get("/stations?format=csv&ordering=code&fields=code,opens_at")
        .await
        .text();
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
    assert_eq!(
        lines[..4],
        [
            "Code;Nom;Ouvre à",
            "BRE;Brest;",
            "MIL;Milano Centrale;06:15:30",
            "PAR;Paris Montparnasse;05:30:00"
        ]
    );
    let answer = staff
        .get("/journeys?format=xlsx&ordering=code&fields=code,duration")
        .await;
    let bytes = answer.assert_status(200).bytes().to_vec();
    let mut workbook: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).expect("a workbook");
    let name = workbook.sheet_names()[0].clone();
    let range = workbook.worksheet_range(&name).expect("the sheet");
    let duration = range.get((2, 1)).expect("J200's duration");
    // Ten hours: 10/24 of a day, shown as `[h]:mm:ss`.
    assert!(
        matches!(duration, Data::DateTime(d) if (d.as_f64() - 10.0 / 24.0).abs() < 1e-9)
            || matches!(duration, Data::Float(f) if (f - 10.0 / 24.0).abs() < 1e-9),
        "{duration:?}"
    );
}
