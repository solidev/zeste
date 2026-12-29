use super::*;
use zeste_db::migrations::{ColumnState, ReferenceState, TableState};

fn column(name: &str, sql_type: &str, to: Option<(&str, Option<&str>)>) -> ColumnState {
    let mut column: ColumnState = serde_json::from_value(serde_json::json!({
        "name": name, "sql_type": sql_type, "nullable": true,
    }))
    .unwrap();
    column.primary_key = name == "id";
    column.references = to.map(|(table, rule)| ReferenceState {
        table: table.to_owned(),
        column: "id".to_owned(),
        on_delete: rule.map(str::to_owned),
        name: format!("{name}_fk"),
        index: format!("{name}_idx"),
        deferred: false,
        unindexed: false,
    });
    column
}

fn table(name: &str, columns: Vec<ColumnState>) -> TableState {
    TableState {
        name: name.to_owned(),
        columns,
        uniques: Vec::new(),
        indexes: Vec::new(),
        checks: Vec::new(),
    }
}

#[test]
fn what_a_deletion_reaches() {
    let id = || column("id", "bigint", None);
    let state = State {
        tables: vec![
            table("shop_order", vec![id()]),
            // Points to a model, cascades (the file): reached, deleted from.
            table(
                "sales_item",
                vec![
                    id(),
                    column("order_id", "bigint", Some(("shop_order", None))),
                ],
            ),
            // Points to a reached table: reached in turn.
            table(
                "sales_note",
                vec![
                    id(),
                    column("item_id", "bigint", Some(("sales_item", None))),
                ],
            ),
            // Emptied (the database's own rule): reached, not deleted from.
            table(
                "crm_lead",
                vec![
                    id(),
                    column("order_id", "bigint", Some(("shop_order", Some("set_null")))),
                ],
            ),
            table(
                "crm_call",
                vec![
                    id(),
                    column("lead_id", "bigint", Some(("crm_lead", Some("cascade")))),
                ],
            ),
            // Points to nothing deleted.
            table("misc", vec![id()]),
            // No primary key.
            table(
                "logs",
                vec![column("order_id", "bigint", Some(("shop_order", None)))],
            ),
        ],
        ..Default::default()
    };
    let rules = Rules::parse(
        r#"[["sales_item", "order_id", "shop_order", "id", "CASCADE"],
                ["sales_note", "item_id", "sales_item", "id", "PROTECT"]]"#,
    )
    .unwrap();
    let modelled = BTreeSet::from(["shop_order".to_owned()]);
    let (tables, cannot) = closure(&state, &modelled, &rules);
    let names: Vec<&str> = tables.iter().map(|t| t.table.as_str()).collect();
    assert_eq!(names, ["crm_lead", "sales_item", "sales_note"]);
    assert_eq!(cannot.len(), 1, "{cannot:?}");
    let source = source(&tables, "the test");
    assert!(
        source.contains("ColumnDef::key(\"order_id\", \"shop_order\", OnDelete::Cascade)"),
        "{source}"
    );
    assert!(
        source.contains("ColumnDef::key(\"item_id\", \"sales_item\", OnDelete::Restrict)"),
        "{source}"
    );
    assert!(
        source.contains("ColumnDef::key(\"order_id\", \"shop_order\", OnDelete::SetNull)"),
        "{source}"
    );
}
