//! `#[derive(Translate)]`: an enum of messages and a struct, in the
//! three languages of zeste's workspace, from this crate's `locale/`.

use zeste::translate::Translate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

use Lang::{En, Es, Fr};

/// The messages of a stock: each kind of message.
#[derive(Translate)]
enum Stock {
    #[msg("Ingrédients")]
    Title,
    #[msg("{b} puis {a}")]
    Order { a: u32, b: u32 },
    #[msg("Bonjour {name}")]
    Hello { name: String, unused: bool },
    #[msg("{n} pain restant", plural = "{n} pains restants")]
    Left { n: u32 },
    #[msg("Un seul pain", plural = "Plusieurs pains", count = loaves)]
    Loaves { loaves: i64 },
    #[msg("Mai", ctx = "mois")]
    May,
    #[msg(id = "accueil.bienvenue")]
    Welcome { name: &'static str },
    #[msg("Brouillon")]
    Draft(#[allow(dead_code)] u8),
    #[msg(id = "accueil.retard", count = n)]
    Late { n: u32 },
}

/// A message as a struct.
#[derive(Translate)]
#[msg("Bonjour {name}")]
struct Greeting {
    name: String,
}

#[test]
fn each_message_in_each_language() {
    use std::borrow::Cow;
    assert!(matches!(
        Stock::Title.text(En),
        Cow::Borrowed("Ingredients")
    ));
    assert_eq!(Stock::Title.text(Fr), "Ingrédients");
    assert_eq!(Stock::Title.text(Es), "Ingredientes");
    assert_eq!(Stock::Order { a: 1, b: 2 }.text(Fr), "2 puis 1");
    let hello = Stock::Hello {
        name: "Ada".into(),
        unused: true,
    };
    assert!(matches!(hello.text(En), Cow::Owned(text) if text == "Hello Ada"));
    assert_eq!(Stock::Left { n: 1 }.text(En), "1 bread left");
    assert_eq!(Stock::Left { n: 21 }.text(Es), "21 panes restantes");
    assert_eq!(Stock::Left { n: 0 }.text(Fr), "0 pain restant");
    assert_eq!(Stock::Loaves { loaves: 4 }.text(En), "Several breads");
    assert_eq!(Stock::May.text(En), "May");
    assert_eq!(Stock::Welcome { name: "Ada" }.text(Fr), "Bienvenue, Ada !");
    assert_eq!(Stock::Draft(1).text(En), "Brouillon");
    assert_eq!(
        Stock::Late { n: 1 }.text(En),
        "You have 1 book late.\nPlease bring it back."
    );
    assert_eq!(
        Stock::Late { n: 3 }.text(Fr),
        "Vous avez 3 livres en retard.\nMerci de les rapporter."
    );
    let by_reference: &Lang = &En;
    assert_eq!(
        Greeting { name: "Ada".into() }.text(by_reference),
        "Hello Ada"
    );
}
