//! The graph as Mermaid's `erDiagram`: an entity per table, its columns
//! typed (Mermaid wants a type), the domains as comments.

use std::fmt::Write as _;

use super::{Col, Diagram, Edge, Graph, Node};

impl Graph {
    /// The graph in Mermaid: the entities, a comment before each domain's
    /// when grouped, then the relations.
    pub(super) fn mermaid(&self, diagram: &Diagram) -> String {
        let mut out = String::from("erDiagram\n");
        for group in self.groups() {
            if diagram.group
                && let Some(domain) = group
            {
                let _ = writeln!(out, "    %% {domain}");
            }
            for node in self.nodes_of(group) {
                if node.columns.is_empty() {
                    // Named by its relations; alone, by its name.
                    let related = self
                        .edges
                        .iter()
                        .any(|e| e.from == node.table || e.to == node.table);
                    if !related {
                        let _ = writeln!(out, "    {}", node.table);
                    }
                    continue;
                }
                entity(&mut out, node);
            }
        }
        for edge in &self.edges {
            relation(&mut out, edge, diagram);
        }
        out
    }
}

/// A table with its columns, as an entity.
fn entity(out: &mut String, node: &Node) {
    let _ = writeln!(out, "    {} {{", node.table);
    for col in &node.columns {
        attribute(out, col);
    }
    out.push_str("    }\n");
}

/// A column: its type (without spaces or commas, which Mermaid does not
/// read), its name, its keys, and `"null"` when it may be.
fn attribute(out: &mut String, col: &Col) {
    let mut keys = Vec::new();
    if col.primary {
        keys.push("PK");
    }
    if col.foreign {
        keys.push("FK");
    }
    if col.unique && !col.primary {
        keys.push("UK");
    }
    let sql_type: String = col
        .sql_type
        .chars()
        .map(|c| {
            if c.is_whitespace() || c == ',' {
                '_'
            } else {
                c
            }
        })
        .collect();
    let _ = write!(out, "        {sql_type} {}", col.name);
    if !keys.is_empty() {
        let _ = write!(out, " {}", keys.join(", "));
    }
    if col.nullable {
        out.push_str(" \"null\"");
    }
    out.push('\n');
}

/// An edge as a relation, its ends' cardinalities, dotted when no
/// relation of the model's own follows the key.
fn relation(out: &mut String, edge: &Edge, diagram: &Diagram) {
    let (from, line, to) = edge.crow_feet();
    let label = edge.label(diagram).replace('"', "'");
    let _ = writeln!(
        out,
        "    {} {from}{line}{to} {} : \"{label}\"",
        edge.from, edge.to
    );
}
