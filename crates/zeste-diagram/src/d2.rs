//! The graph in [D2](https://d2lang.com): a `sql_table` shape per table,
//! the domains as containers with `--group`, crow's feet as arrowheads.

use std::fmt::Write as _;

use super::{Col, Diagram, Edge, Graph, Kind, Node};

/// A D2 key, quoted: a column may be named as one of D2's words (`label`).
fn q(name: &str) -> String {
    format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
}

impl Graph {
    /// The graph in D2: the tables, by domain when grouped, then the edges.
    pub(super) fn d2(&self, diagram: &Diagram) -> String {
        let mut out = String::from("# zeste diagram\n");
        for group in self.groups() {
            let indent = match (diagram.group, group) {
                (true, Some(domain)) => {
                    let _ = writeln!(out, "{}: {{", q(domain));
                    "  "
                }
                _ => "",
            };
            for node in self.nodes_of(group) {
                table(&mut out, node, indent, diagram);
            }
            if diagram.group && group.is_some() {
                out.push_str("}\n");
            }
        }
        for edge in &self.edges {
            self.d2_edge(&mut out, edge, diagram);
        }
        out
    }

    /// An edge, from the key's column to the one it points to when both
    /// are shown, its arrowheads saying how many rows each end has.
    fn d2_edge(&self, out: &mut String, edge: &Edge, diagram: &Diagram) {
        let path = |table: &str| match (diagram.group, self.domain_of(table)) {
            (true, Some(domain)) => format!("{}.{}", q(domain), q(table)),
            _ => q(table),
        };
        let end = |table: &'static str, column: &'static str| {
            if self.has_column(table, column) {
                format!("{}.{}", path(table), q(column))
            } else {
                path(table)
            }
        };
        let (from, to) = match edge.columns {
            Some((key, target)) => (end(edge.from, key), end(edge.to, target)),
            None => (path(edge.from), path(edge.to)),
        };
        let (source, target) = match (edge.kind, edge.unique, edge.nullable) {
            (Kind::M2m, _, _) => ("cf-many", "cf-many"),
            (_, true, true) => ("cf-one", "cf-one"),
            (_, true, false) => ("cf-one", "cf-one-required"),
            (_, false, true) => ("cf-many", "cf-one"),
            (_, false, false) => ("cf-many", "cf-one-required"),
        };
        let _ = writeln!(out, "{from} -> {to}: {} {{", q(&edge.label(diagram)));
        let _ = writeln!(out, "  source-arrowhead.shape: {source}");
        let _ = writeln!(out, "  target-arrowhead.shape: {target}");
        match edge.kind {
            Kind::Declared => out.push_str("  style.stroke-dash: 5\n"),
            Kind::Unfollowed => out.push_str("  style.stroke-dash: 2\n"),
            Kind::Fk | Kind::M2m => {}
        }
        out.push_str("}\n");
    }
}

/// A table as a `sql_table` shape, faint when outside the choice.
fn table(out: &mut String, node: &Node, indent: &str, diagram: &Diagram) {
    let _ = writeln!(out, "{indent}{}: {{", q(node.table));
    let _ = writeln!(out, "{indent}  shape: sql_table");
    if node.outside {
        let _ = writeln!(out, "{indent}  style.opacity: 0.5");
    }
    for col in &node.columns {
        column(out, col, indent, diagram);
    }
    let _ = writeln!(out, "{indent}}}");
}

/// A column, its type with `--types`, its keys as D2's constraints.
fn column(out: &mut String, col: &Col, indent: &str, diagram: &Diagram) {
    let mut constraints = Vec::new();
    if col.primary {
        constraints.push("primary_key");
    }
    if col.foreign {
        constraints.push("foreign_key");
    }
    if col.unique {
        constraints.push("unique");
    }
    let _ = write!(out, "{indent}  {}", q(col.name));
    if diagram.types {
        let null = if col.nullable { " null" } else { "" };
        let _ = write!(out, ": {}", q(&format!("{}{null}", col.sql_type)));
    }
    match constraints.as_slice() {
        [] => {}
        [one] => {
            let _ = write!(out, " {{constraint: {one}}}");
        }
        many => {
            let _ = write!(out, " {{constraint: [{}]}}", many.join("; "));
        }
    }
    out.push('\n');
}
