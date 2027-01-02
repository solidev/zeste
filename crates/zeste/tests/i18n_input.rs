//! What an input writes of a translated field: each language's column is a
//! text as any other, without the spaces around it, held to its length,
//! and normalized when it is asked.
#![cfg(feature = "i18n")]

use serde_json::{Value, json};
use zeste::api::Input as _;
use zeste::prelude::*;

/// A place, its name translated.
#[zeste::i18n]
#[derive(Debug, Clone, Model)]
#[model(table = "i18n_place")]
pub struct Place {
    pub id: PlaceId,
    #[i18n]
    #[column(max_length = 12)]
    pub name: String,
}

/// One space where several were typed.
fn tidy(typed: &str) -> String {
    typed.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The Spanish is left as the model gives it.
#[zeste::input(model = Place, fields = all)]
pub struct PlaceIn {
    #[input(normalize = tidy)]
    pub name_fr: _,
    #[input(normalize = tidy)]
    pub name_en: _,
}

fn read(body: Value) -> PlaceIn {
    PlaceIn::parse(&body, false).unwrap()
}

#[test]
fn a_translation_is_normalized_and_trimmed() {
    let place =
        read(json!({ "name_fr": "La  mer", "name_en": " The   sea ", "name_es": " El mar " }));
    assert_eq!(place.name_fr.as_deref(), Some("La mer"));
    assert_eq!(place.name_en, Some(Some("The sea".to_owned())));
    assert_eq!(place.name_es, Some(Some("El mar".to_owned())));
}

#[test]
fn a_translation_may_be_null_or_empty() {
    let place = read(json!({ "name_fr": "La mer", "name_en": null, "name_es": "" }));
    assert_eq!(place.name_en, Some(None));
    assert_eq!(place.name_es, Some(Some(String::new())));
}

#[test]
fn a_translation_is_held_to_its_length() {
    let long = json!({ "name_fr": "La mer", "name_es": "El mar de los Sargazos" });
    let refused = format!("{:?}", PlaceIn::parse(&long, false).unwrap_err());
    assert!(refused.contains("name_es"), "{refused}");
}
