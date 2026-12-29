//! Choices' labels translated: `#[choice("ok", "Ouvert")]`'s label is a
//! text of this crate's catalogue, `label_in(lang)` gives it in a
//! language, `label()` stays the master's.

use zeste::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

/// A booking's status: a label translated, one with a context, one not
/// translated anywhere, a label written by the derive.
#[derive(Debug, Clone, PartialEq, Eq, TextChoices)]
pub enum Status {
    #[choice("open", "Ouvert")]
    Open,
    #[choice("cancelled", "Annulé", ctx = "réservation")]
    Cancelled,
    #[choice("held", "Retenu")]
    Held,
    #[choice(other)]
    Other(String),
}

#[test]
fn a_label_in_each_language() {
    assert_eq!(Status::Open.label(), "Ouvert");
    assert_eq!(Status::Open.label_in(Lang::Fr), "Ouvert");
    assert_eq!(Status::Open.label_in(Lang::En), "Open");
    assert_eq!(Status::Open.label_in(Lang::Es), "Abierto");
    assert_eq!(
        Status::Cancelled.label_in(Lang::En),
        "Cancelled",
        "its context's"
    );
    assert_eq!(
        Status::Cancelled.label_in(Lang::Es),
        "Annulé",
        "the master's"
    );
    assert_eq!(
        Status::Held.label_in(Lang::En),
        "Retenu",
        "not translated: the master's"
    );
    assert_eq!(Status::Other("legacy".into()).label_in(Lang::En), "legacy");
}
