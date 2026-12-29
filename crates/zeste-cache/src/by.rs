//! [`By`]: who shares a kept answer (a resource's, a page's, a
//! fragment's), and the part of the key it gives.
//!
//! The cache does not know what the code that makes an answer reads: a
//! key shared by several users on an answer that depends on the user sends
//! one user's rows to another. The writer of the resource or the page
//! chooses; [`By::User`] is the safe default.

use std::fmt;
use std::sync::Arc;

use zeste::api::{Ctx, Identity};

/// A key of the application's own: the text it gives is hashed into the
/// entry's key.
pub type KeyFn = Arc<dyn Fn(&Ctx) -> String + Send + Sync>;

/// Who shares a kept answer.
#[derive(Clone, Default)]
pub enum By {
    /// The user who asked, and their rights (staff, superuser, groups):
    /// nobody else. The anonymous share one entry. The default.
    #[default]
    User,
    /// Every user with the same groups (and the same staff and superuser
    /// flags): menus by role. The anonymous share one entry.
    Groups,
    /// Every user the same rule lets in (a *mode*, see the permissions):
    /// a resource's only; a page has no rule.
    Mode,
    /// Everyone: one entry for all, signed in or not (countries, units).
    /// A resource's rule is still asked first: a user it refuses is never
    /// sent the entry.
    Everyone,
    /// The text a function of the application gives (a structure's key, a
    /// subscription's level): [`By::custom`].
    Custom(KeyFn),
}

impl By {
    /// The names a resource's option `cache_by` takes.
    pub const NAMES: [&'static str; 4] = ["user", "groups", "mode", "everyone"];

    /// A key of the application's own: `key(ctx)`'s text tells two
    /// entries apart (`|ctx| structure_of(ctx).to_string()`). Nothing else
    /// of the user is in the key unless the function puts it in.
    pub fn custom(key: impl Fn(&Ctx) -> String + Send + Sync + 'static) -> By {
        By::Custom(Arc::new(key))
    }

    /// The `By` an option names (`cache_by = "groups"`).
    pub fn named(name: &str) -> Option<By> {
        Some(match name {
            "user" => By::User,
            "groups" => By::Groups,
            "mode" => By::Mode,
            "everyone" => By::Everyone,
            _ => return None,
        })
    }

    /// Its name, as the option `cache_by` writes it (`custom` for a
    /// function).
    pub fn name(&self) -> &'static str {
        match self {
            By::User => "user",
            By::Groups => "groups",
            By::Mode => "mode",
            By::Everyone => "everyone",
            By::Custom(_) => "custom",
        }
    }

    /// Is the entry shared by several users?
    pub fn is_shared(&self) -> bool {
        !matches!(self, By::User)
    }

    /// The part of the key that says whom an entry is for, but for
    /// [`By::Mode`] (the rule's: the resource's cache knows it): `u…`,
    /// `g…`, `all`, `c…`, `anon`.
    #[doc(hidden)]
    pub fn part(&self, ctx: &Ctx) -> String {
        match (self, &ctx.user) {
            (By::Everyone | By::Mode, _) => "all".to_owned(),
            (By::Custom(key), _) => format!("c{}", super::cached::hash(key(ctx).as_bytes())),
            (By::User | By::Groups, None) => "anon".to_owned(),
            (By::User, Some(user)) => format!("u{:?}:{}", user.id, rights(user)),
            (By::Groups, Some(user)) => format!("g{}", rights(user)),
        }
    }
}

impl fmt::Debug for By {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            By::User => f.write_str("User"),
            By::Groups => f.write_str("Groups"),
            By::Mode => f.write_str("Mode"),
            By::Everyone => f.write_str("Everyone"),
            By::Custom(_) => f.write_str("Custom(..)"),
        }
    }
}

/// What a user's rights are made of, as the request's identity holds
/// them: staff, superuser, their groups. When it changes (a user taken out
/// of a group), their entries are out of reach at once, not at the end of
/// their time to live. The application's own `data` is not seen: what it
/// reads is told by the tables the answer read.
fn rights(user: &Identity) -> String {
    let mut groups = user.groups.clone();
    groups.sort();
    let text = format!(
        "{}|{}|{groups:?}|{:?}",
        user.is_superuser, user.is_staff, user.group_ids
    );
    super::cached::hash(text.as_bytes())
}
