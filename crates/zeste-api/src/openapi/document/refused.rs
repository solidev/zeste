//! What an action's operation says it may refuse besides zeste's `400`
//! to `404`: the `413` of an action with its own body limit or
//! `Uploads`, then the statuses it declares (`answers(..)`), a typed one
//! replacing zeste's.

use serde_json::{Map, Value};

use super::{DescribedAction, Document};
use crate::openapi::declared::declared;
use crate::openapi::refusals::refusals;

impl Document {
    /// The `413` zeste answers for `action`, and what it declares.
    pub(super) fn declared(&mut self, action: &DescribedAction) -> Map<String, Value> {
        let mut answers = match action.limited {
            true => refusals(&mut self.components, &["413"]),
            false => Map::new(),
        };
        answers.extend(declared(&mut self.components, &action.answers));
        answers
    }
}
