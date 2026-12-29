//! A table's uniques as attributes: a unique index on columns, partial
//! or not, is a `#[unique(.., index)]`; a second unique of the same
//! columns is given its own variant.

use zeste_db::migrations::TableState;

use super::constraint_attrs;

#[test]
fn unique_indexes_on_columns_are_uniques() {
    let table: TableState = serde_json::from_value(serde_json::json!({
        "name": "edi_message",
        "columns": [
            {"name": "id", "sql_type": "bigint", "primary_key": true},
            {"name": "code", "sql_type": "text", "unique": "edi_message_code_key"},
            {"name": "partner_id", "sql_type": "bigint"},
            {"name": "number", "sql_type": "text"},
        ],
        "uniques": [
            {"name": "edi_message_partner_number", "columns": ["partner_id", "number"]},
        ],
        "indexes": [
            {"name": "edi_message_one_open", "columns": ["partner_id", "number"], "unique": true,
             "condition": "(number <> ''::text)"},
            {"name": "edi_message_code_upper", "unique": true, "sql": "USING btree (upper(code))"},
            {"name": "edi_message_number_idx", "columns": ["number"]},
        ],
        "checks": [],
    }))
    .unwrap();
    assert_eq!(
        constraint_attrs(&table).unwrap(),
        [
            "#[unique(name = \"edi_message_partner_number\", on(partner_id, number))]",
            "#[unique(name = \"edi_message_one_open\", on(partner_id, number), index, \
             where = \"(number <> ''::text)\", variant = EdiMessageOneOpen)]",
            "#[index(name = \"edi_message_code_upper\", unique, sql = \"USING btree (upper(code))\")]",
            "#[index(name = \"edi_message_number_idx\", on(number))]",
        ]
    );
}
