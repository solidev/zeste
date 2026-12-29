//! API permissions: who may call which action, and in which mode.
//!
//! The model of a real Django application's permissions: an ordered list of rules, each
//! granting some actions to some users in a **mode**; the first rule that
//! accepts wins. The mode then decides which rows the request sees and which
//! fields it may read (see [`crate::Resource`]).

#[cfg(test)]
mod tests;

use crate::auth::Identity;

/// Who a rule applies to.
#[derive(Debug, Clone, Copy)]
pub enum Who {
    /// Everyone, signed in or not.
    Anyone,
    /// Any signed-in user.
    Authenticated,
    /// Any member of the staff (superusers are not, unless also staff).
    Staff,
    /// Any superuser.
    Superuser,
    /// A signed-in user in a group whose slug matches one of the patterns.
    /// `*` stands for one or more of `[a-z0-9]`, and a pattern with `*`
    /// only has to match the start of the slug (as `re.match` does in the
    /// current code): `storage_*` accepts `storage_12` and `storage_12_x`.
    Group(&'static [&'static str]),
}

/// The actions a rule covers.
#[derive(Debug, Clone, Copy)]
pub enum Actions {
    /// Every action of the resource or the view.
    All,
    /// Only these, by name (`list`, `retrieve`…, an action's).
    Only(&'static [&'static str]),
}

/// One rule: these users may run these actions, in this mode.
#[derive(Debug, Clone, Copy)]
pub struct Rule<M> {
    /// Who it lets in.
    pub who: Who,
    /// What it lets them run.
    pub actions: Actions,
    /// The mode it gives them: what they see, and how.
    pub mode: M,
}

impl<M> Rule<M> {
    /// The rule: `who` may run `actions`, in `mode`.
    pub const fn new(who: Who, actions: Actions, mode: M) -> Self {
        Rule { who, actions, mode }
    }
}

fn pattern_matches(pattern: &[u8], slug: &[u8]) -> bool {
    match pattern.split_first() {
        // End of a pattern that held a `*`: a prefix match is enough.
        None => true,
        Some((b'*', rest)) => {
            let run = slug
                .iter()
                .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                .count();
            (1..=run).rev().any(|n| pattern_matches(rest, &slug[n..]))
        }
        Some((c, rest)) => slug.first() == Some(c) && pattern_matches(rest, &slug[1..]),
    }
}

/// Every group there is, by its slug: given as a service by what knows
/// the groups (the `auth` plugin, from its `AuthGroups`), for `dbcheck`
/// to compare with the slugs the code names.
#[derive(Clone)]
pub struct KnownGroups(
    #[allow(clippy::type_complexity)]
    pub  std::sync::Arc<
        dyn Fn(
                zeste_db::Db,
            )
                -> crate::BoxFuture<'static, Result<Option<Vec<String>>, crate::ApiError>>
            + Send
            + Sync,
    >,
);

/// The slugs and patterns of `named` that no group of `known` matches.
pub fn unknown_groups<'a>(named: &[&'a str], known: &[String]) -> Vec<&'a str> {
    named
        .iter()
        .copied()
        .filter(|pattern| !known.iter().any(|slug| group_matches(pattern, slug)))
        .collect()
}

/// Does the group `slug` match `pattern`?
pub fn group_matches(pattern: &str, slug: &str) -> bool {
    if pattern.contains('*') {
        pattern_matches(pattern.as_bytes(), slug.as_bytes())
    } else {
        pattern == slug
    }
}

impl Who {
    /// Does this rule's `who` accept `user`?
    pub fn accepts(&self, user: Option<&Identity>) -> bool {
        match (self, user) {
            (Who::Anyone, _) => true,
            (_, None) => false,
            (Who::Authenticated, Some(_)) => true,
            (Who::Staff, Some(u)) => u.is_staff,
            (Who::Superuser, Some(u)) => u.is_superuser,
            (Who::Group(patterns), Some(u)) => patterns
                .iter()
                .any(|p| u.groups.iter().any(|g| group_matches(p, g))),
        }
    }
}

/// The mode of the first rule that lets `user` run `action`.
pub fn resolve<M: Copy>(rules: &[Rule<M>], user: Option<&Identity>, action: &str) -> Option<M> {
    rule_index(rules, user, action).map(|index| rules[index].mode)
}

/// Which rule that is: two users the same rule lets in get the same mode.
pub fn rule_index<M>(rules: &[Rule<M>], user: Option<&Identity>, action: &str) -> Option<usize> {
    rules.iter().position(|rule| {
        let covered = match rule.actions {
            Actions::All => true,
            Actions::Only(actions) => actions.contains(&action),
        };
        covered && rule.who.accepts(user)
    })
}
