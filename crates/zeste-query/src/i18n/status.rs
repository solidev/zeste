//! A translation's status (`#[zeste::i18n(status)]`): [`Status`], the
//! statuses a page shows ([`Accept`], one rule for the process), and the
//! SQL that reads a language's text only when its status is accepted.

use std::sync::atomic::{AtomicU8, Ordering};

use crate::expr::{Cond, Expr, Op};
use crate::json::{JsonAt, JsonPaths};
use crate::meta::Model;
use crate::path::{Nullity, Prefix};
use crate::query::Update;

/// How a field's translation in one language came: what the editor
/// decides to show ([`Accept`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Made by a machine (DeepL), not read by anyone.
    Auto,
    /// Read, and doubtful.
    Fuzzy,
    /// Read and approved.
    Reviewed,
    /// The master's text changed since: set by zeste.
    Stale,
}

impl Status {
    /// Every status.
    pub const ALL: [Status; 4] = [Status::Auto, Status::Fuzzy, Status::Reviewed, Status::Stale];

    /// Its name, as the JSON holds it: `reviewed`.
    pub fn name(self) -> &'static str {
        match self {
            Status::Auto => "auto",
            Status::Fuzzy => "fuzzy",
            Status::Reviewed => "reviewed",
            Status::Stale => "stale",
        }
    }

    fn bit(self) -> u8 {
        1 << (self as u8)
    }
}

impl JsonPaths for Status {
    type At<N: Nullity> = JsonAt<Status, N>;
    fn node<N: Nullity>(at: JsonAt<Status, N>) -> JsonAt<Status, N> {
        at
    }
}

/// A translation whose status is not said (written without one).
const UNSAID: u8 = 1 << 4;

/// The statuses whose translations are shown: a set of [`Status`], and
/// whether a translation without a status is. The application's rule is
/// [`Accept::default`] unless it sets another
/// (`Application::i18n_accept`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accept(u8);

impl Accept {
    /// These statuses only: a translation without a status is not shown.
    pub fn only(statuses: &[Status]) -> Accept {
        Accept(statuses.iter().fold(0, |mask, s| mask | s.bit()))
    }

    /// Every status but these, and a translation without a status.
    pub fn all_but(statuses: &[Status]) -> Accept {
        let all = Status::ALL.iter().fold(UNSAID, |mask, s| mask | s.bit());
        Accept(statuses.iter().fold(all, |mask, s| mask & !s.bit()))
    }

    /// Any translation that exists: a back-office's preview.
    pub fn any() -> Accept {
        Accept::all_but(&[])
    }

    /// Is a translation of this status (`None`: not said) shown?
    pub fn accepts(self, status: Option<Status>) -> bool {
        match status {
            Some(status) => self.0 & status.bit() != 0,
            None => self.0 & UNSAID != 0,
        }
    }

    /// The names of the accepted statuses as SQL reads them, `none` for
    /// "not said".
    fn names(self) -> Vec<Expr> {
        let mut names: Vec<Expr> = Status::ALL
            .iter()
            .filter(|s| self.accepts(Some(**s)))
            .map(|s| Expr::Quoted(s.name()))
            .collect();
        if self.accepts(None) {
            names.push(Expr::Quoted("none"));
        }
        names
    }
}

/// Every status but `stale`: a translation its master has outdated is not
/// shown unless asked for.
impl Default for Accept {
    fn default() -> Accept {
        Accept::all_but(&[Status::Stale])
    }
}

/// The process's rule, marked set by its high bit; `0` until the
/// application sets one.
static ACCEPT: AtomicU8 = AtomicU8::new(0);
const SET: u8 = 1 << 7;

/// The statuses shown by default: the application's rule
/// (`Application::i18n_accept`), else [`Accept::default`].
pub fn accept() -> Accept {
    match ACCEPT.load(Ordering::Relaxed) {
        0 => Accept::default(),
        mask => Accept(mask & !SET),
    }
}

/// Sets the process's rule: what `Application::i18n_accept` does. One
/// rule for every request of the process.
pub fn set_accept(accept: Accept) {
    ACCEPT.store(accept.0 | SET, Ordering::Relaxed);
}

/// `text` where `status`'s entry of `field` is accepted, else `NULL`:
/// `CASE WHEN COALESCE(i18n_en -> 'title' ->> 'status', 'none') IN (…)
/// THEN title_en END`. Any status accepted: `text` as it is.
pub fn accepted_text(text: Expr, status: Expr, field: &'static str, accept: Accept) -> Expr {
    if accept == Accept::any() {
        return text;
    }
    let said = Expr::Json {
        base: Box::new(status),
        steps: vec![Expr::Quoted(field), Expr::Quoted("status")],
        text: true,
    };
    let said = Expr::Func("COALESCE", vec![said, Expr::Quoted("none")]);
    Expr::Case {
        whens: vec![(Cond::In(said, accept.names()), text)],
        default: None,
    }
}

/// An update that changes a master's text: its field's entry in the
/// status column `status` made `stale`, when the text differs from the
/// row's, the entry exists, and the update does not change the entry
/// itself (a translation job writes a text and its status together; a
/// `save` writes every column, the statuses as they were read).
/// `fields`: each translated field's master column, its name in the JSON,
/// its status path (`'{title,status}'`).
pub fn stale<M: Model>(
    update: Update<M>,
    status: &'static str,
    fields: &[(&'static str, &'static str, &'static str)],
) -> Update<M> {
    let root = Prefix::root::<M>();
    let column = || Expr::Col(root.col::<String>(status).into_path_ref());
    // What the row's statuses become without this behaviour: what the
    // update sets (as `jsonb`), or what the row holds.
    let base = match update.values().iter().find(|(c, _)| c.col == status) {
        Some((_, set)) => Expr::Cast(Box::new(set.clone()), "jsonb"),
        None => column(),
    };
    let entry = |of: Expr, field: &'static str| Expr::Json {
        base: Box::new(of),
        steps: vec![Expr::Quoted(field)],
        text: false,
    };
    let mut value = base.clone();
    let mut changed = false;
    for (master, field, path) in fields {
        let Some((_, new)) = update.values().iter().find(|(c, _)| c.col == *master) else {
            continue;
        };
        let master = Expr::Col(root.col::<String>(master).into_path_ref());
        let when = Cond::And(vec![
            Cond::Cmp(master, Op::DistinctFrom, new.clone()),
            Cond::IsNull(entry(base.clone(), field), false),
            Cond::Cmp(
                entry(base.clone(), field),
                Op::NotDistinctFrom,
                entry(column(), field),
            ),
        ]);
        let staled = Expr::Func(
            "jsonb_set",
            vec![
                value.clone(),
                Expr::Raw(path),
                Expr::Raw("'\"stale\"'::jsonb"),
            ],
        );
        value = Expr::Case {
            whens: vec![(when, staled)],
            default: Some(Box::new(value)),
        };
        changed = true;
    }
    match changed {
        true => update.set_expr(status, value),
        false => update,
    }
}
