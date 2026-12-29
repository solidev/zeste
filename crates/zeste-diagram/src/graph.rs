//! What is drawn, read from the application: `Graph::of` chooses the
//! tables the options name, makes an edge of each key (`keys`) and of each
//! link table, drops the excluded ones, and adds, faint, the tables
//! outside the choice the edges point to.
//!
//! The four formats (`d2.rs`, `mermaid.rs`, `dot.rs`, `plantuml.rs`) only
//! write the graph: what it holds is decided here.

use std::collections::{BTreeSet, HashMap};

use zeste::api::Application;
use zeste::query::{HopKind, Table};

use super::{Col, Columns, Diagram, Edge, Graph, Kind, Node};

impl Graph {
    /// The graph of `app`'s models the options of `diagram` choose, or
    /// what in them names nothing.
    pub(super) fn of(app: &Application, diagram: &Diagram) -> Result<Graph, String> {
        let all: Vec<(&str, &Table)> = app
            .migrations()
            .iter()
            .flat_map(|d| d.tables.iter().map(move |t| (d.name.as_str(), t)))
            .collect();
        named(app, diagram, &all)?;
        let domain_of: HashMap<&str, &str> = all.iter().map(|(d, t)| (t.name, *d)).collect();
        let by_name: HashMap<&str, &Table> = all.iter().map(|(_, t)| (t.name, *t)).collect();
        let chosen = chosen(&all, diagram);
        let mut edges = Vec::new();
        for table in &chosen {
            edges.extend(keys(table, app, &by_name));
            edges.extend(links(table));
        }
        edges.retain(|edge| !edge.excluded(&diagram.exclude));
        let nodes = nodes(&chosen, &edges, &domain_of, diagram.columns);
        let domains = app.migrations().iter().map(|d| d.name.clone()).collect();
        Ok(Graph {
            nodes,
            edges,
            domains,
        })
    }
}

/// An error for the first domain or table of the options no model has.
fn named(app: &Application, diagram: &Diagram, all: &[(&str, &Table)]) -> Result<(), String> {
    for domain in &diagram.domains {
        if !app.migrations().iter().any(|d| d.name == *domain) {
            let names: Vec<&str> = app.migrations().iter().map(|d| d.name.as_str()).collect();
            return Err(format!(
                "no domain is named `{domain}`: the domains are {}",
                names.join(", ")
            ));
        }
    }
    for table in &diagram.tables {
        if !all.iter().any(|(_, t)| t.name == *table) {
            return Err(format!(
                "no model has the table `{table}` (a table is named as in the database: \
                 `zeste schema` lists them)"
            ));
        }
    }
    Ok(())
}

/// The tables of the domains and the tables the options name (all of
/// them without either), in the domains' order.
fn chosen<'a>(all: &[(&str, &'a Table)], diagram: &Diagram) -> Vec<&'a Table> {
    all.iter()
        .filter(|(domain, table)| {
            (diagram.domains.is_empty() || diagram.domains.iter().any(|d| d == domain))
                && (diagram.tables.is_empty() || diagram.tables.iter().any(|t| t == table.name))
        })
        .map(|(_, t)| *t)
        .collect()
}

/// The link tables of a table, as many-to-many edges, named by the
/// relation that goes through each, when one does.
fn links(table: &Table) -> Vec<Edge> {
    table
        .links
        .iter()
        .map(|link| {
            let named = table.relations.iter().find(
                |r| matches!(r.hop.kind, HopKind::M2m { through, .. } if through == link.name),
            );
            Edge {
                from: table.name,
                to: link.to_table,
                columns: None,
                name: named.map(|r| r.hop.name),
                back: named.and_then(|r| r.back),
                kind: Kind::M2m,
                nullable: false,
                unique: false,
                on_delete: None,
                through: Some(link.name),
            }
        })
        .collect()
}

/// A node per chosen table, then, faint and without columns, one per
/// table outside the choice an edge points to, in the edges' order.
fn nodes(
    chosen: &[&Table],
    edges: &[Edge],
    domain_of: &HashMap<&str, &str>,
    shown: Columns,
) -> Vec<Node> {
    let inside: BTreeSet<&str> = chosen.iter().map(|t| t.name).collect();
    let mut nodes: Vec<Node> = chosen
        .iter()
        .map(|table| Node {
            table: table.name,
            domain: domain_of.get(table.name).map(|d| (*d).to_owned()),
            columns: columns(table, shown),
            outside: false,
        })
        .collect();
    let mut outside = BTreeSet::new();
    for edge in edges {
        if !inside.contains(edge.to) && outside.insert(edge.to) {
            nodes.push(Node {
                table: edge.to,
                domain: domain_of.get(edge.to).map(|d| (*d).to_owned()),
                columns: Vec::new(),
                outside: true,
            });
        }
    }
    nodes
}

impl Edge {
    fn excluded(&self, exclude: &[String]) -> bool {
        exclude.iter().any(|item| {
            let item = item.as_str();
            item == self.kind.name()
                || Some(item) == self.name
                || Some(item) == self.back
                || Some(item) == self.through
                || self
                    .columns
                    .is_some_and(|(column, _)| item == format!("{}.{column}", self.from))
        })
    }
}

/// The keys of a table, as edges, with the relations that follow them.
fn keys(table: &Table, app: &Application, by_name: &HashMap<&str, &Table>) -> Vec<Edge> {
    let mut edges = Vec::new();
    for column in table.columns {
        let Some(reference) = column.references else {
            continue;
        };
        let own = table
            .relations
            .iter()
            .find(|r| matches!(r.hop.kind, HopKind::Fk { .. }) && r.hop.from_col == column.name);
        let declared = app
            .declared_relations()
            .iter()
            .find(|r| r.table == table.name && r.column == column.name);
        let (kind, name, mut back) = match (own, declared) {
            (Some(own), _) => (Kind::Fk, Some(own.hop.name), own.back),
            (None, Some(declared)) => (Kind::Declared, Some(declared.name), declared.back),
            (None, None) => (Kind::Unfollowed, None, None),
        };
        // A reverse relation the target declares (`#[reverse(..)]`).
        if back.is_none()
            && let Some(target) = by_name.get(reference.table)
        {
            back = target
                .relations
                .iter()
                .find(|r| {
                    matches!(r.hop.kind, HopKind::Reverse)
                        && r.hop.to_table == table.name
                        && r.hop.to_col == column.name
                })
                .map(|r| r.hop.name);
        }
        edges.push(Edge {
            from: table.name,
            to: reference.table,
            columns: Some((column.name, reference.column)),
            name,
            back,
            kind,
            nullable: column.nullable,
            unique: column.unique || column.primary_key,
            on_delete: Some(reference.on_delete),
            through: None,
        });
    }
    edges
}

fn columns(table: &Table, shown: Columns) -> Vec<Col> {
    table
        .columns
        .iter()
        .filter(|c| match shown {
            Columns::All => true,
            Columns::Keys => c.primary_key || c.references.is_some(),
            Columns::None => false,
        })
        .map(|c| Col {
            name: c.name,
            sql_type: c.sql_type,
            primary: c.primary_key,
            foreign: c.references.is_some(),
            unique: c.unique,
            nullable: c.nullable,
        })
        .collect()
}
