//! A GiST index by default on every geographic column (GeoDjango's
//! `spatial_index=True`): a column whose SQL type is a `geography` or a
//! `geometry` gets `USING gist ("column")`, named as zeste names an index
//! (`<table>_<column>_idx`), unless the field says `#[column(spatial_index
//! = false)]` or the model declares a GiST index on it itself
//! (`#[index(gist(column), name = "…")]`, or `sql = "USING gist
//! (column)"`: a database's own name).

use proc_macro2::TokenStream;
use quote::quote;

/// Is `sql_type` a PostGIS type (`geography(Point,4326)`, `geometry`)?
pub(super) fn is_spatial(sql_type: &str) -> bool {
    let lower = sql_type.trim().to_ascii_lowercase();
    lower.starts_with("geography") || lower.starts_with("geometry")
}

/// The column a hand-written index's SQL puts a GiST index on, when it
/// is one column (`USING gist ("position")`, `using GIST (shape)`).
pub(super) fn gist_column(sql: &str) -> Option<String> {
    let lower = sql.to_ascii_lowercase();
    let rest = lower.trim().strip_prefix("using")?.trim_start();
    let rest = rest.strip_prefix("gist")?.trim_start();
    let inside = rest.strip_prefix('(')?;
    let column = inside.split(')').next()?.trim().trim_matches('"');
    let plain = !column.is_empty() && column.chars().all(|c| c.is_alphanumeric() || c == '_');
    // The text, as written: a column's name is case-sensitive when quoted.
    let at = lower.find(column)?;
    plain.then(|| sql[at..at + column.len()].to_owned())
}

/// The default index of the geographic column `column`.
pub(super) fn default_index(column: &str) -> TokenStream {
    let sql = format!("USING gist (\"{column}\")");
    quote! {
        ::zeste::query::IndexDef {
            name: ::core::option::Option::None,
            columns: &[#column],
            unique: false,
            sql: ::core::option::Option::Some(#sql),
            condition: ::core::option::Option::None,
            vector: ::core::option::Option::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gist_index_on_one_column() {
        assert_eq!(
            gist_column("USING gist (\"position\")").as_deref(),
            Some("position")
        );
        assert_eq!(gist_column("using GIST (shape)").as_deref(), Some("shape"));
        assert_eq!(gist_column("USING gist (a, b)"), None);
        assert_eq!(gist_column("USING btree (shape)"), None);
        assert!(is_spatial("geography(Point,4326)"));
        assert!(is_spatial("GEOMETRY"));
        assert!(!is_spatial("text"));
    }
}
