//! The mistakes in a view's attribute that the derive sees: a path that
//! is not its own, no rule, a rule with a mode (a view has none), an
//! endpoint's rule naming actions (it has one).

use syn::{Error, Result};

use super::ViewDef;
use crate::actions;

impl ViewDef {
    /// The view's path and rules checked, in this order; its path's
    /// segments.
    pub(super) fn check(&self) -> Result<Vec<String>> {
        let parts = actions::path_parts(&self.path)?;
        if parts.is_empty() {
            return Err(Error::new(
                self.path.span(),
                "a view has a path of its own: `path = \"dashboard\"`",
            ));
        }
        let segments = actions::segments(&parts);
        if self.rules.is_empty() {
            return Err(Error::new(
                self.name.span(),
                match self.endpoint {
                    true => "an endpoint has at least one `rule(..)`: nobody can call it otherwise",
                    false => "a view has at least one #[rule(..)]: nobody can call it otherwise",
                },
            ));
        }
        for rule in &self.rules {
            if let Some(mode) = &rule.mode {
                return Err(Error::new_spanned(
                    mode,
                    "a view has no modes: its rules say who may run which action, and its actions \
                     read who asks from `ctx.user`",
                ));
            }
            if self.endpoint && rule.actions.is_some() {
                return Err(Error::new(
                    rule.spans.first().copied().unwrap_or(rule.span),
                    "an endpoint has one action: its rules name none",
                ));
            }
        }
        Ok(segments)
    }
}
