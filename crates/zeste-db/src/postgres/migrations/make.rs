//! [`make`]: the migrations of what the models changed, written to each
//! domain's folder.
//!
//! Each domain's models are compared with its last recorded state
//! ([`diff`]); the new migrations are named, ordered after the ones of other
//! domains whose tables their foreign keys need, and written with their
//! state and the folder's index. No database is read.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::apply::step;
use super::diff::{Ask, Operation, TO_COMPLETE, diff};
use super::file::{DEPENDS, HEADER, state_path};
use super::order::{Disorder, Step, chained, order};
use super::state::State;
use super::{Domain, Key, clashes, failed, migrations_of, recorded_state, write_indexes, written};
use crate::Error;

/// A migration [`make`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// Its domain.
    pub domain: String,
    /// Its name (`0003_family_color`).
    pub name: String,
    /// The file written.
    pub path: PathBuf,
    /// What it does, an operation a line ([`Operation::summary`](super::Operation::summary)).
    pub operations: Vec<String>,
    /// It has a step only its author can write (the values of a new
    /// required column): it will not be applied until completed.
    pub to_complete: bool,
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            'a'..='z' | '0'..='9' => out.push(c),
            'A'..='Z' => out.push(c.to_ascii_lowercase()),
            _ if !out.ends_with('_') => out.push('_'),
            _ => {}
        }
    }
    out.trim_matches('_').chars().take(40).collect()
}

/// The domains whose new migrations need each other's tables, each group
/// together: within a group no order satisfies everyone, and some keys
/// must wait for a second migration.
fn knots(edges: &BTreeMap<String, BTreeSet<String>>) -> BTreeMap<String, usize> {
    // Reachability is enough at this size: a few domains at a time.
    let reaches = |from: &str, to: &str| {
        let mut seen = BTreeSet::new();
        let mut todo = vec![from.to_owned()];
        while let Some(at) = todo.pop() {
            for next in edges.get(&at).into_iter().flatten() {
                if next == to {
                    return true;
                }
                if seen.insert(next.clone()) {
                    todo.push(next.clone());
                }
            }
        }
        false
    };
    let mut group = BTreeMap::new();
    let names: Vec<&String> = edges.keys().collect();
    for (index, name) in names.iter().enumerate() {
        if group.contains_key(*name) {
            continue;
        }
        group.insert((*name).clone(), index);
        for other in &names[index + 1..] {
            if reaches(name, other) && reaches(other, name) {
                group.insert((*other).clone(), index);
            }
        }
    }
    group
}

fn file_text(domain: &str, name: &str, depends: &[Key], ops: &[Operation]) -> String {
    let mut text = format!("{HEADER}{domain} {name}\n");
    for (domain, name) in depends {
        text.push_str(&format!("{DEPENDS}{domain} {name}\n"));
    }
    for op in ops {
        text.push_str(&format!("\n-- {}\n{}\n", op.summary(), op.sql()));
    }
    text
}

/// Writes, for each domain whose models changed, the migration of what
/// changed. `name` names each of them, whatever the domain; otherwise the
/// first is `initial` and the others are named after what they do.
///
/// Nothing is run, and no database is read.
pub fn make(
    domains: &[Domain],
    ask: &mut dyn Ask,
    name: Option<&str>,
) -> Result<Vec<Written>, Error> {
    let clashes = clashes(domains);
    if !clashes.is_empty() {
        return Err(failed(clashes.join("; ")));
    }
    let mut plans = Vec::new();
    for (domain, after) in domains.iter().zip(State::of_domains(domains)) {
        plans.push(Plan::of(domain, after, ask)?);
    }
    all_used(ask)?;
    let run = Run::of(&plans, name);
    let files: Vec<Vec<File>> = plans.iter().map(|plan| plan.files(&run)).collect();
    applicable(&plans, &files)?;
    let mut done = Vec::new();
    for (plan, files) in plans.iter().zip(files) {
        for file in files {
            done.push(write_file(plan.domain, file)?);
        }
    }
    write_indexes(domains)?;
    Ok(done)
}

/// Refuses the renames given beforehand that match no change.
fn all_used(ask: &dyn Ask) -> Result<(), Error> {
    let unused = ask.unused();
    if unused.is_empty() {
        return Ok(());
    }
    Err(failed(format!(
        "nothing is renamed so: {}. Nothing was written. A table is `old_table=new_table`; a \
         column `table.old_column=new_column`, the table under its new name, and keeps its \
         type; an enumerated type's label `type.old_label=new_label`",
        unused.join(", ")
    )))
}

/// A migration to write: its name, what it holds, the state it leaves.
struct File {
    name: String,
    part: Part,
    state: State,
}

/// Refuses the files when they could not be applied with the migrations
/// already there: a circle, met when some domains' migrations were deleted
/// to be made again, and not those of a domain they point to both ways.
fn applicable(plans: &[Plan<'_>], files: &[Vec<File>]) -> Result<(), Error> {
    if files.iter().all(Vec::is_empty) {
        return Ok(());
    }
    let mut steps = Vec::new();
    for (plan, files) in plans.iter().zip(files) {
        let mut there = written(plan.domain)?;
        if there.is_empty() && files.is_empty() {
            // A crate without its sources: what it was compiled with.
            there = migrations_of(plan.domain)?;
        }
        let new = files.iter().map(|file| Step {
            key: (plan.domain.name.clone(), file.name.clone()),
            depends: file.part.depends.iter().cloned().collect(),
        });
        steps.extend(chained(there.iter().map(step).chain(new)));
    }
    order(&steps).map(|_| ()).map_err(|why| {
        let help = match &why {
            Disorder::Missing { .. } => String::new(),
            Disorder::Circle(keys) => {
                let domains: BTreeSet<&str> = keys.iter().map(|(d, _)| d.as_str()).collect();
                let domains: Vec<&str> = domains.into_iter().collect();
                format!(
                    ". Their tables point to each other: delete the migrations of {} that no \
                     database has, and make them together",
                    domains.join(" and ")
                )
            }
        };
        failed(format!("nothing is written: {why}{help}"))
    })
}

/// What one domain's next migration holds.
struct Plan<'a> {
    domain: &'a Domain,
    /// The labels added to its enumerated types: a migration of their own,
    /// before the others (PostgreSQL refuses a label used in the
    /// transaction that added it).
    values: Vec<Operation>,
    ops: Vec<Operation>,
    /// The state its last migration recorded.
    before: State,
    /// The state its models describe.
    after: State,
    /// The number of its next migration.
    number: usize,
    /// The name of its last migration, if it has one.
    last: Option<String>,
}

impl<'a> Plan<'a> {
    fn of(domain: &'a Domain, after: State, ask: &mut dyn Ask) -> Result<Plan<'a>, Error> {
        let existing = written(domain)?;
        let before = recorded_state(domain)?;
        let (values, ops): (Vec<Operation>, Vec<Operation>) = diff(&before, &after, ask)
            .into_iter()
            .partition(|op| matches!(op, Operation::AddEnumValue { .. }));
        // The migration of the labels takes the next number.
        let number = existing.len() + 1 + usize::from(!values.is_empty());
        Ok(Plan {
            domain,
            values,
            ops,
            before,
            after,
            number,
            last: existing.last().map(|m| m.name.clone()),
        })
    }

    /// The migrations to write, in their order.
    fn files(&self, run: &Run) -> Vec<File> {
        let mut files = Vec::new();
        if !self.values.is_empty() {
            files.push(self.labels());
        }
        if !self.ops.is_empty() {
            files.extend(run.files(self));
        }
        files
    }

    /// The migration of the labels added, and the state it leaves: the
    /// last one's, with those types' labels as the models have them.
    fn labels(&self) -> File {
        let mut between = self.before.clone();
        for state in between.enums.iter_mut() {
            if let Some(now) = self.after.enums.iter().find(|e| e.name == state.name) {
                state.labels.clone_from(&now.labels);
            }
        }
        let names: BTreeSet<&str> = self
            .values
            .iter()
            .filter_map(|op| match op {
                Operation::AddEnumValue { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect();
        let names: Vec<&str> = names.into_iter().collect();
        File {
            name: format!("{:04}_{}_labels", self.number - 1, slug(&names.join("_"))),
            part: Part {
                ops: self.values.clone(),
                depends: BTreeSet::new(),
            },
            state: between,
        }
    }

    /// The name of its first migration in this run.
    fn named(&self, name: Option<&str>) -> String {
        let label = match (name, self.last.is_none(), self.ops.as_slice()) {
            (Some(name), ..) => slug(name),
            (None, true, _) => "initial".to_owned(),
            (None, false, [only]) => slug(&only.summary()),
            (None, false, _) => "changes".to_owned(),
        };
        format!("{:04}_{label}", self.number)
    }
}

/// What every domain's migration needs to know of the others in this run.
struct Run {
    /// Which domain has each table, and whether it is there already.
    owner: BTreeMap<String, (String, bool)>,
    /// The domains whose new migrations need each other's tables, each
    /// group by a number ([`knots`]).
    group: BTreeMap<String, usize>,
    /// The name of each domain's first new migration.
    first_names: BTreeMap<String, String>,
    /// The name of each domain's last migration before this run.
    last_names: BTreeMap<String, Option<String>>,
}

impl Run {
    fn of(plans: &[Plan<'_>], name: Option<&str>) -> Run {
        let mut owner: BTreeMap<String, (String, bool)> = BTreeMap::new();
        for plan in plans {
            for table in &plan.after.tables {
                let migrated = plan.before.table(&table.name).is_some();
                owner.insert(table.name.clone(), (plan.domain.name.clone(), migrated));
            }
        }
        // The keys that point to a table another domain creates in this run.
        let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for plan in plans.iter().filter(|plan| !plan.ops.is_empty()) {
            let needs = edges.entry(plan.domain.name.clone()).or_default();
            for op in &plan.ops {
                if let Some((other, false)) = op.points_to().and_then(|t| owner.get(t))
                    && *other != plan.domain.name
                {
                    needs.insert(other.clone());
                }
            }
        }
        Run {
            group: knots(&edges),
            first_names: plans
                .iter()
                .filter(|plan| !plan.ops.is_empty())
                .map(|plan| (plan.domain.name.clone(), plan.named(name)))
                .collect(),
            last_names: plans
                .iter()
                .map(|plan| (plan.domain.name.clone(), plan.last.clone()))
                .collect(),
            owner,
        }
    }

    /// A domain's migration; two when some of its keys must wait
    /// for a migration of a domain that needs its own tables (a knot):
    /// the first without them, then `NNNN_keys`.
    fn files(&self, plan: &Plan<'_>) -> Vec<File> {
        let (now, later) = self.parts(plan);
        let first = |state: State| File {
            name: self.first_names[&plan.domain.name].clone(),
            part: now,
            state,
        };
        if later.ops.is_empty() {
            return vec![first(plan.after.clone())];
        }
        // The state between the two: without the keys that wait.
        let mut between = plan.after.clone();
        for op in &later.ops {
            if let Operation::AddForeignKey { table, column, .. } = op {
                for t in between.tables.iter_mut().filter(|t| t.name == *table) {
                    for c in t.columns.iter_mut().filter(|c| c.name == *column) {
                        c.references = None;
                    }
                }
            }
        }
        let keys = File {
            name: format!("{:04}_keys", plan.number + 1),
            part: later,
            state: plan.after.clone(),
        };
        vec![first(between), keys]
    }

    /// A domain's operations: those of its first migration, with what it
    /// depends on, and the keys that wait for the second.
    fn parts(&self, plan: &Plan<'_>) -> (Part, Part) {
        let here = &plan.domain.name;
        let (mut now, mut later) = (Part::default(), Part::default());
        for op in &plan.ops {
            let target = op.points_to().and_then(|table| self.owner.get(table));
            match target {
                Some((other, migrated)) if other != here => {
                    if *migrated {
                        // The table is already there: after whatever its
                        // domain has.
                        if let Some(Some(last)) = self.last_names.get(other) {
                            now.depends.insert((other.clone(), last.clone()));
                        }
                        now.ops.push(op.clone());
                    } else if self.group.get(other) == self.group.get(here) {
                        // Each needs the other's tables: this key waits.
                        later
                            .depends
                            .insert((other.clone(), self.first_names[other].clone()));
                        later.ops.push(op.clone());
                    } else {
                        now.depends
                            .insert((other.clone(), self.first_names[other].clone()));
                        now.ops.push(op.clone());
                    }
                }
                _ => now.ops.push(op.clone()),
            }
        }
        (now, later)
    }
}

/// The operations of one migration file, and the migrations of other
/// domains it comes after.
#[derive(Default)]
struct Part {
    ops: Vec<Operation>,
    depends: BTreeSet<Key>,
}

/// Writes a migration and its state.
fn write_file(domain: &Domain, file: File) -> Result<Written, Error> {
    let File {
        name: file,
        part,
        state,
    } = file;
    let here = &domain.name;
    std::fs::create_dir_all(&domain.dir).map_err(|e| failed(format!("{:?}: {e}", domain.dir)))?;
    let path = domain.dir.join(format!("{file}.sql"));
    let depends: Vec<Key> = part.depends.into_iter().collect();
    let text = file_text(here, &file, &depends, &part.ops);
    let state_text = serde_json::to_string_pretty(&state).map_err(failed)? + "\n";
    std::fs::write(&path, &text).map_err(|e| failed(format!("{path:?}: {e}")))?;
    std::fs::write(state_path(&path), state_text).map_err(|e| failed(format!("{path:?}: {e}")))?;
    Ok(Written {
        domain: here.clone(),
        name: file,
        operations: part.ops.iter().map(Operation::summary).collect(),
        to_complete: text.contains(TO_COMPLETE),
        path,
    })
}
