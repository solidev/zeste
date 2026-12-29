//! The models drawn: `zeste diagram` (zeste's feature `diagram`, on by
//! default: the crate `zeste-diagram`, re-exported as `zeste::diagram`, its
//! command given to the application's line by the facade).
//!
//! What zeste knows of an application's models, as a diagram's source:
//! the tables, their columns (and their types), their keys, and the
//! relations between them, those of the models' own (`#[fk]`, `#[reverse]`,
//! `#[m2m]`) and those declared apart between domains (`zeste::relations!`).
//! Written for [D2](https://d2lang.com), [Mermaid](https://mermaid.js.org),
//! [Graphviz](https://graphviz.org) or [PlantUML](https://plantuml.com),
//! to draw with their own tools.
//!
//! ```no_run
//! # fn app() -> zeste::Application { unimplemented!() }
//! use zeste::diagram::{Diagram, Format};
//! let source = Diagram::new(Format::Mermaid).domains(&["network"]).draw(&app())?;
//! # Ok::<(), String>(())
//! ```
//!
//! An edge goes from the table that holds the key to the table it points
//! to. It is labelled with the relation's name, and its name from the
//! other model in parentheses: `region (stations)`. Its ends say how many
//! rows each side has (crow's feet): a key that may be null leads to zero
//! or one row, a unique key is one-to-one, a many-to-many has many at both
//! ends and is labelled with its link table. A relation declared apart is
//! dashed, a key no relation follows (`unfollowed`) dotted.
//!
//! This file holds the options ([`Diagram`]) and what is drawn (`Graph`,
//! its nodes and edges); its children:
//!
//! - `graph.rs`: `Graph::of`, the graph read from the application and the
//!   options;
//! - `d2.rs`, `mermaid.rs`, `dot.rs`, `plantuml.rs`: the graph written in
//!   each format.

// What the derives write, `::zeste::…`, is zeste's core: this crate is a
// plugin outside it (the book, "Plugins").
extern crate zeste_core as zeste;

mod command;
mod d2;
mod dot;
mod graph;
mod mermaid;
mod plantuml;

pub use command::Command;

use std::fmt::Write as _;

use zeste::api::Application;
use zeste::query::OnDelete;

/// The language a diagram is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// D2's `sql_table` shapes (<https://d2lang.com>).
    D2,
    /// Mermaid's `erDiagram`. Its attributes must have a type: the
    /// columns always have theirs, and the domains are comments.
    Mermaid,
    /// Graphviz's `dot`, a table per node.
    Dot,
    /// PlantUML's entities.
    PlantUml,
}

impl Format {
    /// By its name on the command line: `d2`, `mermaid`, `dot`, `plantuml`.
    pub fn parse(name: &str) -> Option<Format> {
        match name {
            "d2" => Some(Format::D2),
            "mermaid" => Some(Format::Mermaid),
            "dot" | "graphviz" => Some(Format::Dot),
            "plantuml" => Some(Format::PlantUml),
            _ => None,
        }
    }
}

/// Which columns a table shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Columns {
    /// Every column.
    All,
    /// The primary key and the foreign keys.
    Keys,
    /// None: the tables' names, and the edges between them.
    None,
}

/// What to draw, and how: built, then drawn ([`Diagram::draw`]).
#[derive(Debug, Clone)]
pub struct Diagram {
    format: Format,
    domains: Vec<String>,
    tables: Vec<String>,
    exclude: Vec<String>,
    columns: Columns,
    types: bool,
    on_delete: bool,
    group: bool,
}

impl Diagram {
    /// Every model, every relation, every column without its type.
    pub fn new(format: Format) -> Diagram {
        Diagram {
            format,
            domains: Vec::new(),
            tables: Vec::new(),
            exclude: Vec::new(),
            columns: Columns::All,
            types: false,
            on_delete: false,
            group: false,
        }
    }

    /// Only the models of these domains (and, faint and without columns,
    /// the tables outside them their keys point to).
    pub fn domains<S: AsRef<str>>(mut self, domains: &[S]) -> Diagram {
        self.domains = domains.iter().map(|x| x.as_ref().to_owned()).collect();
        self
    }

    /// Only these tables, by name (`network_station`).
    pub fn tables<S: AsRef<str>>(mut self, tables: &[S]) -> Diagram {
        self.tables = tables.iter().map(|x| x.as_ref().to_owned()).collect();
        self
    }

    /// Without these relations: a kind (`fk`, `m2m`, `declared`,
    /// `unfollowed`), a relation's name (from either side), a key
    /// (`table.column`) or a link table.
    pub fn exclude<S: AsRef<str>>(mut self, relations: &[S]) -> Diagram {
        self.exclude = relations.iter().map(|x| x.as_ref().to_owned()).collect();
        self
    }

    /// Which columns each table shows: [`Columns::All`] by default.
    pub fn columns(mut self, columns: Columns) -> Diagram {
        self.columns = columns;
        self
    }

    /// The columns' SQL types.
    pub fn types(mut self, types: bool) -> Diagram {
        self.types = types;
        self
    }

    /// What deleting the row a key points to does (`cascade`,
    /// `set_null`…), on each key's edge.
    pub fn on_delete(mut self, on_delete: bool) -> Diagram {
        self.on_delete = on_delete;
        self
    }

    /// The tables grouped by domain.
    pub fn group(mut self, group: bool) -> Diagram {
        self.group = group;
        self
    }

    /// The diagram of `app`'s models, or what in the options names
    /// nothing (a domain, a table).
    pub fn draw(&self, app: &Application) -> Result<String, String> {
        let graph = Graph::of(app, self)?;
        Ok(match self.format {
            Format::D2 => graph.d2(self),
            Format::Mermaid => graph.mermaid(self),
            Format::Dot => graph.dot(self),
            Format::PlantUml => graph.plantuml(self),
        })
    }
}

// --- what is drawn ---------------------------------------------------------

/// A table drawn.
struct Node {
    table: &'static str,
    /// Its domain, when the application has it.
    domain: Option<String>,
    columns: Vec<Col>,
    /// Out of the selection, drawn because a key points to it.
    outside: bool,
}

/// A column of a table drawn, and what its keys are.
struct Col {
    name: &'static str,
    sql_type: &'static str,
    primary: bool,
    foreign: bool,
    unique: bool,
    nullable: bool,
}

/// What an edge stands for: how it is drawn, and how `--exclude` names
/// it ([`Kind::name`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A key, followed by a relation of the model's own.
    Fk,
    /// A key, followed by a relation declared apart.
    Declared,
    /// A key no relation follows.
    Unfollowed,
    /// A link table.
    M2m,
}

impl Kind {
    /// Its name for `--exclude`.
    fn name(self) -> &'static str {
        match self {
            Kind::Fk => "fk",
            Kind::Declared => "declared",
            Kind::Unfollowed => "unfollowed",
            Kind::M2m => "m2m",
        }
    }
}

/// A line between two tables: a key, or a link table.
struct Edge {
    from: &'static str,
    to: &'static str,
    /// The key's column, and the one it points to; none for a many-to-many.
    columns: Option<(&'static str, &'static str)>,
    /// The relation's name, from the table that holds the key.
    name: Option<&'static str>,
    /// The relation's name from the other table.
    back: Option<&'static str>,
    kind: Kind,
    /// The key may be null: zero or one row at its end.
    nullable: bool,
    /// The key is unique: one-to-one.
    unique: bool,
    /// What deleting the row the key points to does.
    on_delete: Option<OnDelete>,
    /// The link table of a many-to-many.
    through: Option<&'static str>,
}

impl Edge {
    /// The edge's ends and line in the notation Mermaid and PlantUML
    /// share (`}o--||`): how many rows each end has, dotted when no
    /// relation of the model's own follows the key.
    fn crow_feet(&self) -> (&'static str, &'static str, &'static str) {
        let (from, to) = match (self.kind, self.unique, self.nullable) {
            (Kind::M2m, _, _) => ("}o", "o{"),
            (_, true, true) => ("|o", "o|"),
            (_, true, false) => ("|o", "||"),
            (_, false, true) => ("}o", "o|"),
            (_, false, false) => ("}o", "||"),
        };
        let line = match self.kind {
            Kind::Declared | Kind::Unfollowed => "..",
            Kind::Fk | Kind::M2m => "--",
        };
        (from, line, to)
    }

    /// What the edge is labelled with: its name, the other side's in
    /// parentheses, the link table, `unfollowed`, and the key's rule with
    /// `--on-delete`.
    fn label(&self, diagram: &Diagram) -> String {
        let mut label = match (self.name, self.columns) {
            (Some(name), _) => name.to_owned(),
            (None, Some((column, _))) => column.to_owned(),
            (None, None) => String::new(),
        };
        if let Some(back) = self.back {
            let _ = write!(label, " ({back})");
        }
        if let Some(through) = self.through {
            let _ = write!(label, ", through {through}");
        }
        if self.kind == Kind::Unfollowed {
            label.push_str(", unfollowed");
        }
        if diagram.on_delete
            && let Some(rule) = self.on_delete
        {
            let _ = write!(label, " [{}]", on_delete_name(rule));
        }
        label
    }
}

/// A rule as `--on-delete` writes it on an edge.
fn on_delete_name(rule: OnDelete) -> &'static str {
    match rule {
        OnDelete::Cascade => "cascade",
        OnDelete::SetNull => "set_null",
        OnDelete::Restrict => "restrict",
        OnDelete::NoAction => "no_action",
    }
}

/// What is drawn: the tables, the edges between them, the domains;
/// built by `Graph::of` (`graph.rs`), written by each format's file.
struct Graph {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    /// The domains, in the application's order.
    domains: Vec<String>,
}

impl Graph {
    /// The nodes of a domain (`None`: of none), in their order.
    fn nodes_of<'a>(&'a self, domain: Option<&'a str>) -> impl Iterator<Item = &'a Node> + 'a {
        self.nodes
            .iter()
            .filter(move |n| n.domain.as_deref() == domain)
    }

    /// The domains that have a node, in the application's order, then the
    /// nodes of none.
    fn groups(&self) -> Vec<Option<&str>> {
        let mut groups: Vec<Option<&str>> = self
            .domains
            .iter()
            .map(|d| Some(d.as_str()))
            .filter(|d| self.nodes.iter().any(|n| n.domain.as_deref() == *d))
            .collect();
        if self.nodes.iter().any(|n| n.domain.is_none()) {
            groups.push(None);
        }
        groups
    }

    /// The domain of `table`'s node, when it has one.
    fn domain_of(&self, table: &str) -> Option<&str> {
        self.nodes
            .iter()
            .find(|n| n.table == table)
            .and_then(|n| n.domain.as_deref())
    }

    /// Whether `table`'s node shows `column`: an edge ends on the column
    /// when it does, on the table otherwise.
    fn has_column(&self, table: &str, column: &str) -> bool {
        self.nodes
            .iter()
            .any(|n| n.table == table && n.columns.iter().any(|c| c.name == column))
    }
}
