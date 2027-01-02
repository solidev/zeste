//! The rules, the JSON, the HTML, a table cut and walked.

use serde_json::{Value, json};
use zeste_query::i18n::{Langs, Language};

use crate::{Align, Cell, Column, Limits, Merge, OneLanguage, Table, TableError, Texts};

/// French, the master, and English.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lang {
    Fr,
    En,
}

impl Language for Lang {
    const ALL: &'static [Lang] = &[Lang::Fr, Lang::En];
    const CODES: &'static [&'static str] = &["fr", "en"];
    fn index(self) -> usize {
        self as usize
    }
}

/// Two header rows, the first cell over both, a title over two columns.
fn prices() -> Value {
    json!({
        "head": 2,
        "columns": [{}, {"align": "right"}, {"align": "center", "width": 20}],
        "rows": [
            [{"fr": "Produit", "en": "Product"}, {"fr": "Taux"}, ""],
            ["", "Min", "Max"],
            [{"fr": "Après-rasage", "en": "Aftershave"}, "< 1 %", "2,15 %"],
            ["INCI", "0", ""],
            ["", "1", "2"],
        ],
        "merges": [
            {"row": 0, "col": 0, "rows": 2, "cols": 1},
            {"row": 0, "col": 1, "rows": 1, "cols": 2},
            {"row": 3, "col": 0, "rows": 2, "cols": 1},
        ],
    })
}

fn read(json: Value) -> Table<Lang> {
    serde_json::from_value(json).expect("a table")
}

/// What is said of `prices()` once `change`d.
fn refused(change: impl FnOnce(&mut Value)) -> String {
    let mut json = prices();
    change(&mut json);
    let error = serde_json::from_value::<Table<Lang>>(json).unwrap_err();
    error.to_string().replace(zeste_query::FOR_THE_CLIENT, "")
}

fn grid(rows: usize, cols: usize) -> Table {
    Table::from_rows(vec![vec![""; cols]; rows]).expect("a grid")
}

#[test]
fn it_is_written_as_it_was_read() {
    assert_eq!(serde_json::to_value(read(prices())).unwrap(), prices());
    // What is not said is not written.
    let plain = json!({"rows": [["a", "b"]]});
    assert_eq!(serde_json::to_value(read(plain.clone())).unwrap(), plain);
    assert_eq!(read(json!({"rows": []})), Table::default());
}

#[test]
fn each_mistake_says_its_row_and_its_column() {
    let merge = |row: u64, col: u64, rows: u64, cols: u64| json!([{"row": row, "col": col, "rows": rows, "cols": cols}]);
    let said = [
        refused(|t| t["rows"][3] = json!(["a"])),
        refused(|t| t["columns"] = json!([{}])),
        refused(|t| t["columns"][1]["width"] = json!(0)),
        refused(|t| t["columns"][1]["width"] = json!(101)),
        refused(|t| t["head"] = json!(4)),
        refused(|t| *t = json!({"head": 2, "rows": [["a"]]})),
        refused(|t| t["merges"] = merge(3, 0, 1, 1)),
        refused(|t| t["merges"] = merge(3, 0, 0, 2)),
        refused(|t| t["merges"] = merge(3, 0, 3, 1)),
        refused(|t| t["merges"] = merge(3, u64::MAX, 1, 2)),
        refused(|t| t["merges"] = merge(1, 0, 2, 1)),
        refused(|t| t["merges"][2]["cols"] = json!(3)),
        refused(|t| t["rows"][0][0] = json!({"fr": "Produit", "de": "Produkt"})),
    ];
    assert_eq!(
        said,
        [
            "The first row has 3 cells, row 4 has 1.",
            "The rows have 3 cells, the columns described are 1.",
            "Column 2: a width is 1 to 100.",
            "Column 2: a width is 1 to 100.",
            "4 header rows: 3 at most.",
            "2 header rows, 1 in all.",
            "The merge at row 4, column 1 covers less than two cells.",
            "The merge at row 4, column 1 covers less than two cells.",
            "The merge at row 4, column 1 leaves the table.",
            format!("The merge at row 4, column {} leaves the table.", u64::MAX).as_str(),
            "The merge at row 2, column 1 leaves the header.",
            "Row 4, column 2 is hidden by a merge and holds a text.",
            "\"de\" is not one of fr, en.",
        ]
    );
    let typo = refused(|t| t["merge"] = json!([]));
    assert!(typo.starts_with("unknown field `merge`"), "{typo}");
}

#[test]
fn merges_touch_and_do_not_overlap() {
    let merge = |row, col, rows, cols| Merge {
        row,
        col,
        rows,
        cols,
    };
    let side_by_side = vec![merge(0, 0, 2, 2), merge(0, 2, 2, 2), merge(2, 0, 2, 4)];
    assert!(grid(4, 4).with_merges(side_by_side).is_ok());
    let crossed = vec![merge(0, 0, 2, 2), merge(1, 1, 2, 2)];
    let error = grid(4, 4).with_merges(crossed).unwrap_err();
    assert_eq!(error, TableError::Overlap { row: 1, col: 1 });
    assert_eq!(error.to_string(), "Two merges cover row 2, column 2.");
    // Alike, however many: it ends at the first one.
    let alike = vec![merge(0, 0, 200, 200); 100_000];
    assert!(grid(200, 200).with_merges(alike).is_err());
}

#[test]
fn one_language_has_texts_alone() {
    let by = json!({"rows": [[{"fr": "Prix"}]]});
    assert!(serde_json::from_value::<Table>(by).is_err());
    let rows = vec![vec!["Prix".to_owned()], vec!["3".to_owned()]];
    let table: Table = Table::from_rows(rows).unwrap().with_head(1).unwrap();
    assert_eq!(
        serde_json::to_value(&table).unwrap(),
        json!({"head": 1, "rows": [["Prix"], ["3"]]})
    );
    let ragged = Table::<OneLanguage>::from_rows(vec![vec!["a", "b"], vec!["c"]]);
    assert!(ragged.is_err());
}

#[test]
fn its_html() {
    let table = read(prices());
    assert_eq!(
        table.html(Lang::En),
        "<table>\n\
         <colgroup><col><col><col width=\"20%\"></colgroup>\n\
         <thead>\n\
         <tr><th scope=\"col\" rowspan=\"2\">Product</th>\
         <th scope=\"colgroup\" colspan=\"2\" class=\"align-right\">Taux</th></tr>\n\
         <tr><th scope=\"col\" class=\"align-right\">Min</th>\
         <th scope=\"col\" class=\"align-center\">Max</th></tr>\n\
         </thead>\n\
         <tbody>\n\
         <tr><td>Aftershave</td><td class=\"align-right\">&lt; 1 %</td>\
         <td class=\"align-center\">2,15 %</td></tr>\n\
         <tr><td rowspan=\"2\">INCI</td><td class=\"align-right\">0</td>\
         <td class=\"align-center\"></td></tr>\n\
         <tr><td class=\"align-right\">1</td><td class=\"align-center\">2</td></tr>\n\
         </tbody>\n\
         </table>\n"
    );
    // The application's, written as it is, told the language it reads.
    let html = table.html_with(Lang::En, |cell| {
        format!("<b lang=\"{}\">{}</b>", cell.lang.code(), cell.text)
    });
    assert!(html.contains("<b lang=\"fr\">Taux</b>") && html.contains("<b lang=\"en\">< 1 %</b>"));
    // Neither asked for nor the master's: the one there is.
    let only = Texts::new().with(Lang::En, "Price");
    let only = Table::from_rows(vec![vec![Cell::By(only)]]).unwrap();
    assert!(only.html(Langs::<Lang>::master()).contains("Price"));
    assert_eq!(Table::default().html(OneLanguage), "<table>\n</table>\n");
}

#[test]
fn a_table_is_cut_with_its_merges() {
    let table = read(prices());
    let right = |cut: &Table<Lang>| read(serde_json::to_value(cut).unwrap()) == *cut;
    // In the middle of the last merge, which is then of one cell.
    let cut = table.cut_after(2);
    assert_eq!((cut.rows().len(), cut.merges().len()), (4, 2));
    assert!(right(&cut) && !cut.html(Lang::Fr).contains("rowspan=\"2\">INCI"));
    // The header alone; more than there is.
    assert_eq!(table.cut_after(0).rows().len(), 2);
    assert_eq!(table.cut_after(usize::MAX), table);
    // In two directions: shortened, not dropped.
    let square = Merge {
        row: 1,
        col: 0,
        rows: 3,
        cols: 2,
    };
    let cut = grid(4, 2).with_merges(vec![square]).unwrap().cut_after(2);
    assert_eq!(cut.merges(), [Merge { rows: 1, ..square }]);
}

#[test]
fn its_texts_are_walked() {
    let mut table = read(prices());
    let texts: Vec<_> = table.texts(Lang::En).map(|cell| cell.text).collect();
    // "Taux" is not there: nobody translated it.
    let expected = [
        "Product",
        "Min",
        "Max",
        "Aftershave",
        "< 1 %",
        "2,15 %",
        "INCI",
        "0",
        "1",
        "2",
    ];
    assert_eq!(texts, expected);
    let first = table.texts(Lang::En).nth(3).unwrap();
    assert_eq!((first.row, first.col, first.is_header), (2, 0, false));
    assert_eq!(table.untranslated(Lang::En).collect::<Vec<_>>(), [(0, 1)]);
    assert_eq!(table.untranslated(Lang::Fr).count(), 0);
    for text in table.texts_mut() {
        *text = text.replace("Min", "Least").replace("Produit", "Nom");
    }
    let html = table.html(Lang::Fr);
    assert!(html.contains("Least") && html.contains("Nom"));
    // No hidden cell was given: it is right still.
    for text in table.texts_mut() {
        text.push('.');
    }
    assert_eq!(read(serde_json::to_value(&table).unwrap()), table);
}

#[test]
fn an_empty_text_is_wanted() {
    let cell = Cell::By(Texts::new().with(Lang::Fr, "franco").with(Lang::En, ""));
    let table = Table::from_rows(vec![vec![cell]]).unwrap();
    assert_eq!(table.untranslated(Lang::En).count(), 0);
    assert!(table.html(Lang::En).contains("<td></td>"));
}

#[test]
fn limits_are_the_applications() {
    let table = read(prices());
    let said = |limits: Limits| limits.check(&table).unwrap_err();
    assert!(
        Limits::new()
            .rows(5)
            .columns(3)
            .text(12)
            .check(&table)
            .is_ok()
    );
    assert_eq!(said(Limits::new().rows(4)), "5 rows: 4 at most.");
    assert_eq!(said(Limits::new().columns(2)), "3 columns: 2 at most.");
    assert_eq!(
        said(Limits::new().text(11)),
        "Row 3, column 1: 11 characters at most."
    );
}

#[test]
fn columns_are_described() {
    let right = Column {
        align: Some(Align::Right),
        width: None,
    };
    let table = grid(1, 2)
        .with_columns(vec![right, Column::default()])
        .unwrap();
    assert_eq!(table.html(OneLanguage).matches("align-right").count(), 1);
    assert!(grid(1, 2).with_columns(vec![right]).is_err());
}

/// The longest one an application met: read, checked and shown.
#[test]
fn a_long_one() {
    let rows = vec![vec!["a text of a cell, as long as most are"; 7]; 1_190];
    let table: Table = Table::from_rows(rows).unwrap().with_head(1).unwrap();
    let json = serde_json::to_string(&table).unwrap();
    let started = std::time::Instant::now();
    let read: Table = serde_json::from_str(&json).unwrap();
    let after = started.elapsed();
    let html = read.html(OneLanguage);
    println!(
        "{} kB read in {after:?}, {} kB shown in {:?}",
        json.len() / 1000,
        html.len() / 1000,
        started.elapsed() - after
    );
    assert_eq!(html.matches("<td>").count(), 1_189 * 7);
}
