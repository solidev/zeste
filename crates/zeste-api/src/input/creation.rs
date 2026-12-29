//! What a resource that writes checks when it compiles, in constants its
//! derive writes:
//!
//! - [`unwritten`]: a creation writes every column that needs it (`NOT
//!   NULL`, no default): its input, its behaviours, the model's (what
//!   they write on every creation, their `WRITES`), or its hooks, as
//!   `hooks_write(..)` says;
//! - [`offered`]: an input generated from the model (`#[zeste::input]`)
//!   does not offer a column a behaviour writes (`created`);
//! - [`column_sent_as`], [`input_writes_sent`]: the column a name of
//!   `hooks_write(..)` says, and whether the input writes it.
//!
//! Each answers the sentence to panic with, which the `Model` derive or
//! the `Input` derive wrote: a constant's `panic!` cannot format one.

use zeste_query::Required;
use zeste_query::relation::same_name;

/// Is `name` in `list`?
const fn listed(list: &[&str], name: &str) -> bool {
    let mut i = 0;
    while i < list.len() {
        if same_name(list[i], name) {
            return true;
        }
        i += 1;
    }
    false
}

/// Is `name` in one of `lists`?
const fn in_any(lists: &[&[&str]], name: &str) -> bool {
    let mut i = 0;
    while i < lists.len() {
        if listed(lists[i], name) {
            return true;
        }
        i += 1;
    }
    false
}

/// Does the input write `column` (its `Input::COLUMNS`: each field's name
/// and column)?
pub const fn input_writes(input: &[(&str, &str)], column: &str) -> bool {
    let mut i = 0;
    while i < input.len() {
        if same_name(input[i].1, column) {
            return true;
        }
        i += 1;
    }
    false
}

/// The sentence of the first column a creation needs that nothing writes:
/// not the input, not the hooks (`hooks_write(..)`, by the names as
/// sent), not a behaviour of the model nor of the resource (each list is
/// a behaviour's `WRITES`).
pub const fn unwritten(
    required: &'static [Required],
    input: &[(&str, &str)],
    hooks: &[&str],
    model_behaviours: &[&[&str]],
    behaviours: &[&[&str]],
) -> Option<&'static str> {
    let mut i = 0;
    while i < required.len() {
        let column = required[i].column;
        let written = input_writes(input, column)
            || listed(hooks, required[i].sent)
            || in_any(model_behaviours, column)
            || in_any(behaviours, column);
        if !written {
            return Some(required[i].sentence);
        }
        i += 1;
    }
    None
}

/// The sentence of the first column a generated input offers that a
/// behaviour writes (its `WRITES`): each `(column, sentence)` of
/// `Input::GENERATED`.
pub const fn offered(
    generated: &'static [(&'static str, &'static str)],
    model_behaviours: &[&[&str]],
    behaviours: &[&[&str]],
) -> Option<&'static str> {
    let mut i = 0;
    while i < generated.len() {
        let column = generated[i].0;
        if in_any(model_behaviours, column) || in_any(behaviours, column) {
            return Some(generated[i].1);
        }
        i += 1;
    }
    None
}

/// The column sent as `name` (`Model::SENT`: each column and its name as
/// sent, `borrower` for `borrower_id`).
pub const fn column_sent_as(
    sent: &'static [(&'static str, &'static str)],
    name: &str,
) -> Option<&'static str> {
    let mut i = 0;
    while i < sent.len() {
        if same_name(sent[i].1, name) {
            return Some(sent[i].0);
        }
        i += 1;
    }
    None
}

/// Does the input write the column sent as `name` (a name of
/// `hooks_write(..)`)?
pub const fn input_writes_sent(
    sent: &'static [(&'static str, &'static str)],
    input: &[(&str, &str)],
    name: &str,
) -> bool {
    match column_sent_as(sent, name) {
        Some(column) => input_writes(input, column),
        None => false,
    }
}
