//! What zeste says to a client: [`Msg`], zeste's own sentences, translated
//! in the request's language from `zeste-api/locale/<code>.po` (English
//! without languages); and [`Message`], what an error holds: zeste's
//! sentence, an application's text, or an application's translated
//! message (`#[derive(Translate)]`). The text is written when the answer
//! is. Book: "zeste's own messages".

mod code;
mod msg;
mod nested;

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use zeste_query::translate::{HasLanguage, Translatable, Translate};

pub use msg::Msg;

zeste_macros::catalogue!(
    /// zeste's messages' list of their texts (`zeste-api/locale/zeste-api.pot`):
    /// what an application's translations of them are checked against.
    pub static CATALOGUE
);

/// A message of an error: written in a language when the answer is.
#[derive(Clone)]
pub enum Message {
    /// One of zeste's sentences.
    Zeste(Msg),
    /// An application's text, in its language, as written.
    Text(String),
    /// An application's message with a text per language
    /// (`#[derive(Translate)]`).
    Translated(Arc<dyn Translatable>),
}

impl Message {
    /// An application's translated message.
    pub fn translated(message: impl Translate + Send + Sync + 'static) -> Message {
        Message::Translated(Arc::new(message))
    }

    /// Its text in the language `lang` says.
    pub fn text(&self, lang: &dyn HasLanguage) -> Cow<'static, str> {
        match self {
            Message::Zeste(msg) => msg.localized(lang).text(lang),
            Message::Text(text) => Cow::Owned(text.clone()),
            Message::Translated(message) => message.text_in(lang),
        }
    }

    /// Its text in English (an application's text as written): what
    /// `Display` writes, and an answer without languages.
    pub fn english(&self) -> Cow<'static, str> {
        self.text(&English)
    }

    /// zeste's sentence it is, if it is one.
    pub fn msg(&self) -> Option<&Msg> {
        match self {
            Message::Zeste(msg) => Some(msg),
            _ => None,
        }
    }
}

/// No language: zeste's master, English.
pub struct English;

impl HasLanguage for English {
    fn language_index(&self) -> usize {
        usize::MAX
    }

    fn language_code(&self) -> &'static str {
        "en"
    }
}

impl From<Msg> for Message {
    fn from(msg: Msg) -> Message {
        Message::Zeste(msg)
    }
}

/// An application's text, as it is.
impl From<&str> for Message {
    fn from(text: &str) -> Message {
        Message::Text(text.to_owned())
    }
}

/// An application's text, as it is.
impl From<String> for Message {
    fn from(text: String) -> Message {
        Message::Text(text)
    }
}

impl From<&String> for Message {
    fn from(text: &String) -> Message {
        Message::from(text.as_str())
    }
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.english())
    }
}

impl fmt::Debug for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Message::Zeste(msg) => write!(f, "Zeste({msg:?})"),
            Message::Text(text) => write!(f, "Text({text:?})"),
            Message::Translated(_) => write!(f, "Translated({:?})", self.english()),
        }
    }
}

/// Two messages are equal when their English is.
impl PartialEq for Message {
    fn eq(&self, other: &Message) -> bool {
        self.english() == other.english()
    }
}

impl Eq for Message {}

impl PartialEq<&str> for Message {
    fn eq(&self, other: &&str) -> bool {
        self.english() == *other
    }
}

impl PartialEq<str> for Message {
    fn eq(&self, other: &str) -> bool {
        self.english() == other
    }
}

impl PartialEq<String> for Message {
    fn eq(&self, other: &String) -> bool {
        self.english() == other.as_str()
    }
}

impl serde::Serialize for Message {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.english())
    }
}
