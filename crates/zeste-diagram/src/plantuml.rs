//! The graph as PlantUML's entities: the primary key above the line, the
//! other columns below, the domains as packages with `--group`.

use std::fmt::Write as _;

use super::{Col, Diagram, Edge, Graph, Node};

impl Graph {
    /// The graph in PlantUML: the entities, in a package per domain when
    /// grouped, then the relations.
    pub(super) fn plantuml(&self, diagram: &Diagram) -> String {
        let mut out = String::from("@startuml\nhide circle\nskinparam linetype ortho\n");
        for group in self.groups() {
            let indent = match (diagram.group, group) {
                (true, Some(domain)) => {
                    let _ = writeln!(out, "package {domain} {{");
                    "  "
                }
                _ => "",
            };
            for node in self.nodes_of(group) {
                entity(&mut out, node, indent, diagram);
            }
            if diagram.group && group.is_some() {
                out.push_str("}\n");
            }
        }
        for edge in &self.edges {
            relation(&mut out, edge, diagram);
        }
        out.push_str("@enduml\n");
        out
    }
}

/// A table as an entity, grey when outside the choice: its primary key,
/// a line, then its other columns.
fn entity(out: &mut String, node: &Node, indent: &str, diagram: &Diagram) {
    let color = if node.outside { " #lightgrey" } else { "" };
    if node.columns.is_empty() {
        let _ = writeln!(out, "{indent}entity {}{color}", node.table);
        return;
    }
    let _ = writeln!(out, "{indent}entity {}{color} {{", node.table);
    let (keys, others): (Vec<&Col>, Vec<&Col>) = node.columns.iter().partition(|c| c.primary);
    for (part, cols) in [keys, others].into_iter().enumerate() {
        if part == 1 && !cols.is_empty() {
            let _ = writeln!(out, "{indent}  --");
        }
        for col in cols {
            attribute(out, col, indent, diagram);
        }
    }
    let _ = writeln!(out, "{indent}}}");
}

/// A column: `*` when it may not be null, its name, its type with
/// `--types`, its keys as stereotypes.
fn attribute(out: &mut String, col: &Col, indent: &str, diagram: &Diagram) {
    let star = if col.nullable { "" } else { "* " };
    let _ = write!(out, "{indent}  {star}{}", col.name);
    if diagram.types {
        let _ = write!(out, " : {}", col.sql_type);
    }
    let stereotypes: Vec<&str> = [
        (col.primary, "<<PK>>"),
        (col.foreign, "<<FK>>"),
        (col.unique && !col.primary, "<<UK>>"),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, s)| s)
    .collect();
    if !stereotypes.is_empty() {
        let _ = write!(out, " {}", stereotypes.join(" "));
    }
    out.push('\n');
}

/// An edge as a relation, its ends' cardinalities, dotted when no
/// relation of the model's own follows the key.
fn relation(out: &mut String, edge: &Edge, diagram: &Diagram) {
    let (from, line, to) = edge.crow_feet();
    let _ = writeln!(
        out,
        "{} {from}{line}{to} {} : {}",
        edge.from,
        edge.to,
        edge.label(diagram)
    );
}
