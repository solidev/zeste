//! One order for the migrations of every domain: each after the one before
//! it in its domain, and after what it depends on. What `migrate` applies
//! in, and what `make` checks before it writes.

use std::collections::BTreeSet;
use std::fmt;

use super::Key;

/// A migration as its order sees it.
#[derive(Debug, Clone)]
pub(super) struct Step {
    pub(super) key: Key,
    pub(super) depends: Vec<Key>,
}

/// Why there is no order.
#[derive(Debug)]
pub(super) enum Disorder {
    /// A migration depends on one that does not exist.
    Missing { step: Key, wanted: Key },
    /// Migrations that depend on each other: each on the next, the last
    /// on the first.
    Circle(Vec<Key>),
}

/// The steps of a domain, in its order: each depends on the one before.
pub(super) fn chained(steps: impl IntoIterator<Item = Step>) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::new();
    for mut step in steps {
        step.depends.extend(out.last().map(|s| s.key.clone()));
        out.push(step);
    }
    out
}

/// The places of `steps`, in an order that can be applied.
pub(super) fn order(steps: &[Step]) -> Result<Vec<usize>, Disorder> {
    let known: BTreeSet<&Key> = steps.iter().map(|s| &s.key).collect();
    for step in steps {
        if let Some(wanted) = step.depends.iter().find(|key| !known.contains(key)) {
            return Err(Disorder::Missing {
                step: step.key.clone(),
                wanted: wanted.clone(),
            });
        }
    }
    let mut todo: Vec<usize> = (0..steps.len()).collect();
    let mut placed: BTreeSet<&Key> = BTreeSet::new();
    let mut out = Vec::new();
    while !todo.is_empty() {
        let ready = |at: &usize| steps[*at].depends.iter().all(|key| placed.contains(key));
        let Some(next) = todo.iter().position(ready) else {
            return Err(Disorder::Circle(circle(steps, todo[0], &placed)));
        };
        let at = todo.remove(next);
        placed.insert(&steps[at].key);
        out.push(at);
    }
    Ok(out)
}

/// The circle that `from` is in, or waits for: from one migration to one it
/// waits for, until one comes again.
fn circle(steps: &[Step], from: usize, placed: &BTreeSet<&Key>) -> Vec<Key> {
    let mut path: Vec<&Key> = Vec::new();
    let mut step = Some(&steps[from]);
    while let Some(at) = step {
        if let Some(start) = path.iter().position(|key| **key == at.key) {
            return path[start..].iter().map(|key| (*key).clone()).collect();
        }
        path.push(&at.key);
        let next = at.depends.iter().find(|key| !placed.contains(key));
        step = next.and_then(|key| steps.iter().find(|s| s.key == *key));
    }
    path.into_iter().cloned().collect()
}

impl fmt::Display for Disorder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Disorder::Missing { step, wanted } => write!(
                f,
                "{} {} depends on {} {}, which does not exist",
                step.0, step.1, wanted.0, wanted.1
            ),
            Disorder::Circle(keys) => {
                f.write_str("these migrations depend on each other in a circle: ")?;
                for (domain, name) in keys {
                    write!(f, "{domain} {name} on ")?;
                }
                let (domain, name) = &keys[0];
                write!(f, "{domain} {name}")
            }
        }
    }
}
