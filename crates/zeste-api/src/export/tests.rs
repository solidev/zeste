use super::*;
use serde_json::json;

#[test]
fn json_values_as_cells() {
    assert_eq!(
        Cell::from_json(&json!("2026-11-16")),
        Cell::Date(jiff::civil::date(2026, 11, 16))
    );
    assert!(matches!(
        Cell::from_json(&json!("2026-11-16T10:00:00Z")),
        Cell::DateTime(_)
    ));
    // A moment is its time at UTC; an RFC 3339 text only.
    let at = Cell::DateTime(jiff::civil::date(2026, 11, 16).at(9, 0, 0, 500_000_000));
    assert_eq!(Cell::from_json(&json!("2026-11-16T10:00:00.5+01:00")), at);
    assert_eq!(Cell::from_json(&json!("2026-11-16T09:00:00.500")), at);
    assert_eq!(at.text(), "2026-11-16 09:00:00");
    for text in [
        "2026-11-16T10:00:00+01:00[Europe/Paris]",
        "2026-11-16T10:00:00+01",
    ] {
        assert_eq!(Cell::from_json(&json!(text)), Cell::Text(text.into()));
    }
    assert_eq!(
        Cell::from_json(&json!(["a", "b"])),
        Cell::Text("a, b".into())
    );
    assert_eq!(Cell::from_json(&json!(3)), Cell::Int(3));
    assert_eq!(Cell::from_json(&json!(2.5)), Cell::Number(2.5));
    assert_eq!(
        Cell::from_json(&json!({ "url": "/media/a.pdf", "name": "a.pdf", "size": 3 })),
        Cell::link("/media/a.pdf", "a.pdf")
    );
    assert_eq!(
        Cell::from_json(&json!("2026-11")),
        Cell::Text("2026-11".into())
    );
}

#[test]
fn times_and_durations_as_cells() {
    let time = Cell::from_json(&json!("14:30:00.250"));
    assert_eq!(time, Cell::Time(jiff::civil::time(14, 30, 0, 250_000_000)));
    assert_eq!(time.text(), "14:30:00");
    let length = Cell::from_json(&json!("PT2H30M"));
    assert_eq!(length, Cell::Duration(Interval::minutes(150)));
    assert_eq!(length.text(), "PT2H30M");
    // A text that only looks like one is a text.
    assert_eq!(Cell::from_json(&json!("Paris")), Cell::Text("Paris".into()));
    assert_eq!(Cell::from_json(&json!("PAR")), Cell::Text("PAR".into()));
    assert_eq!(
        Cell::from_json(&json!("12:3x:00")),
        Cell::Text("12:3x:00".into())
    );
}

#[test]
fn csv() {
    let sheet = Sheet {
        name: "s".into(),
        columns: vec![
            SheetColumn {
                key: "a".into(),
                label: "Nom".into(),
                width: None,
                style: None,
                header_style: None,
            },
            SheetColumn {
                key: "b".into(),
                label: "Dit".into(),
                width: None,
                style: None,
                header_style: None,
            },
        ],
        rows: vec![vec![Cell::Text("La Porée, \"vraie\"".into()), Cell::Int(3)]],
        // A row of totals is no row of data: left out.
        footer: vec![Cell::Text("Total".into()), Cell::Int(3)],
    };
    let out = String::from_utf8(Csv::new().write(&sheet).unwrap()).unwrap();
    assert_eq!(out, "Nom,Dit\r\n\"La Porée, \"\"vraie\"\"\",3\r\n");
    let excel = String::from_utf8(Csv::excel().write(&sheet).unwrap()).unwrap();
    assert!(excel.starts_with('\u{feff}'));
    assert!(excel.contains("La Porée, \"\"vraie\"\"") && excel.contains(";3"));
}

#[test]
fn negotiation() {
    let formats = Formats(Arc::from(vec![Arc::new(Csv::new()) as Arc<dyn Format>]));
    assert!(formats.chosen(Some("csv"), None).is_some());
    assert!(formats.chosen(Some("xlsx"), None).is_none());
    assert!(
        formats
            .chosen(None, Some("text/csv;q=0.9, application/json"))
            .is_some()
    );
    assert!(formats.chosen(None, Some("application/json")).is_none());
    // Every type an operation answers, JSON first: JSON.
    assert!(
        formats
            .chosen(None, Some("application/json, text/csv"))
            .is_none()
    );
    assert!(formats.chosen(None, None).is_none());
}
