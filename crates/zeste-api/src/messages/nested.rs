//! The messages that hold a message (a frame and its problem: `` `fields`:
//! a `)` is missing. ``, an invalid JSON's category, a nested field's
//! error): the inner one written in the frame's language first.

use zeste_query::translate::HasLanguage;

use super::{Message, Msg};

impl Msg {
    /// The same message, a message it holds written in `lang` (as a
    /// text, which the frame's translation places as it is).
    pub fn localized(&self, lang: &dyn HasLanguage) -> Msg {
        let written = |inner: &Message| Box::new(Message::Text(inner.text(lang).into_owned()));
        match self {
            Msg::FieldsSyntax { param, problem } => Msg::FieldsSyntax {
                param: param.clone(),
                problem: written(problem),
            },
            Msg::AtPath { path, inner } => Msg::AtPath {
                path: path.clone(),
                inner: written(inner),
            },
            Msg::InvalidJson {
                line,
                column,
                problem,
            } => Msg::InvalidJson {
                line: *line,
                column: *column,
                problem: written(problem),
            },
            Msg::InvalidForm { problem } => Msg::InvalidForm {
                problem: written(problem),
            },
            other => other.clone(),
        }
    }
}
