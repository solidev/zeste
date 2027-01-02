//! The order a fixture's rows are written in: each after those its keys
//! name, whatever their tables, so that a check that wants a key finds it
//! there. Only a loop (`a` names `b`, which names `a`) has a key written
//! once every row is in.

use std::collections::{BTreeMap, BTreeSet};

use zeste_query::Table;

use super::batches::key_text;
use super::load::Row;

/// A row, and what its place says.
#[derive(Clone)]
pub(super) struct Placed<'r> {
    pub(super) row: &'r Row<'r>,
    /// How many times its keys lead to another table, at most, before they
    /// end: the rows of one level and one table are written together. A key
    /// to a row of its own statement is right: PostgreSQL checks the keys
    /// at the statement's end.
    pub(super) level: usize,
    /// Its keys that close a loop, to be set once every row is in.
    pub(super) late: Vec<&'static str>,
}

/// A row that must be there before another.
struct Need {
    /// The one it names.
    row: usize,
    /// The key that names it, and whether it may wait, written null; `None`
    /// for the same row given before.
    key: Option<(&'static str, bool)>,
}

/// `rows` in the order to write them, those of one statement together;
/// `tables`, those of the rows, in the order of their keys.
pub(super) fn in_order<'r>(rows: &'r [Row<'r>], tables: &[&Table]) -> Vec<Placed<'r>> {
    let mut order = Order::new(needs(rows));
    order.run();
    let rank = |at: &usize| tables.iter().position(|t| t.name == rows[*at].table.name);
    let levels = levels(rows, &order);
    let mut sorted = order.placed.clone();
    // Stable: in a level, the rows of a table stay after those they name.
    sorted.sort_by_key(|at| (levels[*at], rank(at)));
    let place = |at: usize| Placed {
        row: &rows[at],
        level: levels[at],
        late: std::mem::take(&mut order.late[at]),
    };
    sorted.into_iter().map(place).collect()
}

/// For each row, those of the fixture its keys name, and the same row
/// given before. A key to a row that is not in the fixture is the
/// database's.
fn needs(rows: &[Row<'_>]) -> Vec<Vec<Need>> {
    let mut first: BTreeMap<(&str, String), usize> = BTreeMap::new();
    let mut last: BTreeMap<(&str, String), usize> = BTreeMap::new();
    let mut out: Vec<Vec<Need>> = Vec::new();
    for (at, row) in rows.iter().enumerate() {
        let mut needs = Vec::new();
        if !row.pk.is_null() {
            let key = (row.table.name, key_text(&row.pk));
            first.entry(key.clone()).or_insert(at);
            let before = last.insert(key, at);
            needs.extend(before.map(|row| Need { row, key: None }));
        }
        out.push(needs);
    }
    for (at, row) in rows.iter().enumerate() {
        for column in row.table.columns {
            let Some(reference) = &column.references else {
                continue;
            };
            let Some(value) = row.columns.get(column.name).filter(|v| !v.is_null()) else {
                continue;
            };
            let named = first.get(&(reference.table, key_text(value)));
            // A row that names itself is right as it is.
            if let Some(&named) = named.filter(|named| **named != at) {
                let key = Some((column.name, column.nullable));
                out[at].push(Need { row: named, key });
            }
        }
    }
    out
}

/// How far each row is written from the first statement.
fn levels(rows: &[Row<'_>], order: &Order) -> Vec<usize> {
    let mut levels = vec![0; rows.len()];
    for &at in &order.placed {
        let of = |need: &Need| {
            let other = rows[need.row].table.name != rows[at].table.name;
            levels[need.row] + usize::from(other)
        };
        levels[at] = order.needs[at].iter().map(of).max().unwrap_or(0);
    }
    levels
}

/// The rows put in order, one at a time.
struct Order {
    /// What each row still needs; a key that will be set late is taken out.
    needs: Vec<Vec<Need>>,
    /// The rows that need each row, each once.
    needed_by: Vec<Vec<usize>>,
    /// How many of its needs are not placed.
    missing: Vec<usize>,
    /// The rows that need nothing more, and the others: the first given
    /// goes first.
    ready: BTreeSet<usize>,
    waiting: BTreeSet<usize>,
    late: Vec<Vec<&'static str>>,
    is_placed: Vec<bool>,
    placed: Vec<usize>,
}

impl Order {
    fn new(needs: Vec<Vec<Need>>) -> Order {
        let mut needed_by = vec![Vec::new(); needs.len()];
        for (at, needs) in needs.iter().enumerate() {
            let named: BTreeSet<usize> = needs.iter().map(|n| n.row).collect();
            for row in named {
                needed_by[row].push(at);
            }
        }
        let missing: Vec<usize> = needs.iter().map(Vec::len).collect();
        let (ready, waiting) = (0..needs.len()).partition(|at| missing[*at] == 0);
        Order {
            late: vec![Vec::new(); needs.len()],
            is_placed: vec![false; needs.len()],
            placed: Vec::with_capacity(needs.len()),
            needs,
            needed_by,
            missing,
            ready,
            waiting,
        }
    }

    fn run(&mut self) {
        loop {
            while let Some(at) = self.ready.pop_first() {
                self.place(at);
            }
            let Some(&first) = self.waiting.first() else {
                return;
            };
            self.open_loop(first);
        }
    }

    fn place(&mut self, at: usize) {
        self.is_placed[at] = true;
        self.placed.push(at);
        for by in std::mem::take(&mut self.needed_by[at]) {
            // Counted among those left: one taken out of a loop is not.
            let met = self.needs[by].iter().filter(|n| n.row == at).count();
            self.less(by, met);
        }
    }

    /// `met` of what `at` needs is there.
    fn less(&mut self, at: usize, met: usize) {
        self.missing[at] = self.missing[at].saturating_sub(met);
        if self.missing[at] == 0 && self.waiting.remove(&at) {
            self.ready.insert(at);
        }
    }

    /// Every row left waits for another: following them from `first` ends
    /// in a loop, which one of its keys opens by waiting for the end.
    fn open_loop(&mut self, first: usize) {
        let mut seen: BTreeMap<usize, usize> = BTreeMap::new();
        let mut walk: Vec<(usize, usize)> = Vec::new();
        let mut at = first;
        while !seen.contains_key(&at) {
            seen.insert(at, walk.len());
            let next = self.needs[at].iter().position(|n| !self.is_placed[n.row]);
            let Some(need) = next else { return };
            walk.push((at, need));
            at = self.needs[at][need].row;
        }
        let in_loop = &walk[seen[&at]..];
        let may_wait =
            |(at, need): &&(usize, usize)| self.needs[*at][*need].key.is_some_and(|(_, null)| null);
        // None may be null: as they come, and the database says why not.
        let Some(&(at, need)) = in_loop.iter().find(may_wait).or(in_loop.first()) else {
            return;
        };
        let need = self.needs[at].remove(need);
        if let Some((column, true)) = need.key {
            self.late[at].push(column);
        }
        self.less(at, 1);
    }
}
