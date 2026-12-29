//! What `zeste check` says of the throttling declared on the application's
//! operations ([`problems`]): a scope named once, a scope without a rate
//! or with two, a rate on an operation nobody may call, an anonymous rate
//! where no rule lets an anonymous request in.

use super::{Declared, Rate, Throttle};
use crate::call::Operation;
use crate::permissions::{Actions, Who};
use crate::serve::Served;

/// Where a scope is named, and the rates it is given there.
type Named = (String, Option<Rate>, Option<Rate>);

/// What `zeste check` says of the throttling declared on the application's
/// operations: a scope named once only, a scope without a rate or with
/// two, a rate on an operation no rule allows, an anonymous rate where
/// no rule lets an anonymous request in.
pub(crate) fn problems(app: &crate::Application, throttle: &Throttle) -> Vec<String> {
    let mut out = throttle.problems();
    // scope -> (where it is named, its rates there)
    let mut scopes: Vec<(&'static str, Vec<Named>)> = Vec::new();
    for mounted in app.mounted().filter(|m| !m.is_nested()) {
        let served = mounted.served.as_ref();
        let rules = served.who_may();
        for (place, declared, names) in declarations(served) {
            let Declared::Rates {
                scope,
                anonymous,
                user,
            } = declared
            else {
                continue;
            };
            if let Some(scope) = scope {
                match scopes.iter_mut().find(|(name, _)| *name == scope) {
                    Some((_, places)) => places.push((place.clone(), anonymous, user)),
                    None => scopes.push((scope, vec![(place.clone(), anonymous, user)])),
                }
            }
            out.extend(uncovered(&rules, &place, anonymous.is_some(), &names));
        }
    }
    let given: Vec<&str> = throttle.scope_names().collect();
    for (scope, places) in &scopes {
        out.extend(scope_problems(scope, places, &given));
    }
    out
}

/// The throttles `served` declares, each with where it is (for the
/// messages) and the operations it covers: its own for an action, or
/// every operation of its host without one of its own.
fn declarations(served: &dyn Served) -> Vec<(String, Declared, Vec<&'static str>)> {
    let mut declarations = Vec::new();
    if let Some(declared) = served.throttle() {
        // Its operations and its actions without a throttle of their own.
        let names: Vec<&'static str> = crate::serve::routes(served, crate::TrailingSlash::Never)
            .iter()
            .filter(|route| match route.operation {
                Operation::Action { throttle, .. } => throttle.is_none(),
                _ => true,
            })
            .map(|route| route.operation.name())
            .collect();
        declarations.push((format!("/{}", served.path()), declared, names));
    }
    for action in &served.actions() {
        if let Some(declared) = action.throttle {
            declarations.push((
                format!("/{}: the action `{}`", served.path(), action.name),
                declared,
                vec![action.name],
            ));
        }
    }
    declarations
}

/// Whether a rule lets someone run `name`, and, when `anonymous`, anyone
/// at all.
fn covers(rules: &[(Who, Actions)], name: &str, anonymous: bool) -> bool {
    rules.iter().any(|(who, actions)| {
        let named = match actions {
            Actions::All => true,
            Actions::Only(names) => names.contains(&name),
        };
        named && (!anonymous || matches!(who, Who::Anyone))
    })
}

/// A rate at `place` that counts nothing: on operations no rule allows,
/// or anonymous where no rule lets an anonymous request in.
fn uncovered(
    rules: &[(Who, Actions)],
    place: &str,
    anonymous: bool,
    names: &[&'static str],
) -> Option<String> {
    if !names.iter().any(|name| covers(rules, name, false)) {
        return Some(format!(
            "{place}: a rate on an operation no rule allows: nobody can call it, the \
             rate counts nothing"
        ));
    }
    if anonymous && !names.iter().any(|name| covers(rules, name, true)) {
        return Some(format!(
            "{place}: an anonymous rate where no rule lets an anonymous request in \
             (`rule(anyone)`): it counts nothing"
        ));
    }
    None
}

/// What is wrong with a scope, by the `places` it is named at (the
/// application's scopes, `given`, aside): named once, no rate, two rates.
fn scope_problems(scope: &str, places: &[Named], given: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    if places.len() == 1 && !given.contains(&scope) {
        out.push(format!(
            "{}: the scope `{scope}` is named here only: a scope is a budget operations \
             share; a misspelt name? (an operation of its own needs no scope)",
            places[0].0
        ));
    }
    let rated: Vec<&Named> = places
        .iter()
        .filter(|(_, a, u)| a.is_some() || u.is_some())
        .collect();
    if rated.is_empty() && !given.contains(&scope) {
        out.push(format!(
            "the scope `{scope}` has no rate: give one where it is named \
             (`throttle(scope = \"{scope}\", user = \"…\")`) or in the application's \
             (`Throttle::new().scope(\"{scope}\", \"…\")`)"
        ));
    }
    if let Some(first) = rated.first()
        && let Some(other) = rated
            .iter()
            .find(|(_, a, u)| (a, u) != (&first.1, &first.2))
    {
        out.push(format!(
            "the scope `{scope}` is given two rates, at {} and at {}: one budget has one \
             rate",
            first.0, other.0
        ));
    }
    out
}
