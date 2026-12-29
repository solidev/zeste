//! The graph in Graphviz's `dot`: an HTML-like table per node, a port per
//! column for the keys' edges, the domains as clusters with `--group`.

use std::fmt::Write as _;

use super::{Col, Diagram, Edge, Graph, Kind, Node};

impl Graph {
    /// The graph in dot: the nodes, in a cluster per domain when grouped,
    /// then the edges.
    pub(super) fn dot(&self, diagram: &Diagram) -> String {
        let mut out = String::from(
            "digraph models {\n    \
             graph [rankdir=LR, fontname=\"Helvetica\"];\n    \
             node [shape=plain, fontname=\"Helvetica\"];\n    \
             edge [fontname=\"Helvetica\", fontsize=10, dir=both];\n",
        );
        for group in self.groups() {
            let indent = match (diagram.group, group) {
                (true, Some(domain)) => {
                    let _ = writeln!(
                        out,
                        "    subgraph \"cluster_{domain}\" {{\n        label=\"{domain}\";"
                    );
                    "        "
                }
                _ => "    ",
            };
            for node in self.nodes_of(group) {
                table(&mut out, node, indent, diagram);
            }
            if diagram.group && group.is_some() {
                out.push_str("    }\n");
            }
        }
        for edge in &self.edges {
            self.dot_edge(&mut out, edge, diagram);
        }
        out.push_str("}\n");
        out
    }

    /// An edge, from the key's port to the one it points to when both are
    /// shown, its arrows saying how many rows each end has.
    fn dot_edge(&self, out: &mut String, edge: &Edge, diagram: &Diagram) {
        let end = |table: &str, column: &str| {
            if self.has_column(table, column) {
                format!("\"{table}\":\"{column}\"")
            } else {
                format!("\"{table}\"")
            }
        };
        let (from, to) = match edge.columns {
            Some((key, target)) => (end(edge.from, key), end(edge.to, target)),
            None => (end(edge.from, ""), end(edge.to, "")),
        };
        let (tail, head) = match (edge.kind, edge.unique, edge.nullable) {
            (Kind::M2m, _, _) => ("crow", "crow"),
            (_, true, true) => ("tee", "teeodot"),
            (_, true, false) => ("tee", "teetee"),
            (_, false, true) => ("crow", "teeodot"),
            (_, false, false) => ("crow", "teetee"),
        };
        let style = match edge.kind {
            Kind::Declared => ", style=dashed",
            Kind::Unfollowed => ", style=dotted",
            Kind::Fk | Kind::M2m => "",
        };
        let label = edge.label(diagram).replace('"', "\\\"");
        let _ = writeln!(
            out,
            "    {from} -> {to} [label=\"{label}\", arrowtail={tail}, arrowhead={head}{style}];"
        );
    }
}

/// A node as an HTML-like table: its name, then a row per column, grey
/// when outside the choice.
fn table(out: &mut String, node: &Node, indent: &str, diagram: &Diagram) {
    let color = if node.outside { " color=\"grey\"" } else { "" };
    let _ = write!(
        out,
        "{indent}\"{}\" [label=<<table border=\"0\" cellborder=\"1\" \
         cellspacing=\"0\"{color}><tr><td bgcolor=\"lightgrey\"><b>{}</b></td></tr>",
        node.table, node.table
    );
    for col in &node.columns {
        row(out, col, diagram);
    }
    out.push_str("</table>>];\n");
}

/// A column's row, its port named after it: its name, its type with
/// `--types`, its keys in italics.
fn row(out: &mut String, col: &Col, diagram: &Diagram) {
    let mut text = col.name.to_owned();
    if diagram.types {
        let _ = write!(text, ": {}", html(col.sql_type));
        if col.nullable {
            text.push_str(" null");
        }
    }
    let keys: Vec<&str> = [
        (col.primary, "PK"),
        (col.foreign, "FK"),
        (col.unique && !col.primary, "UK"),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, k)| k)
    .collect();
    if !keys.is_empty() {
        let _ = write!(text, " <i>{}</i>", keys.join(", "));
    }
    let _ = write!(
        out,
        "<tr><td port=\"{}\" align=\"left\">{text}</td></tr>",
        col.name
    );
}

fn html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
