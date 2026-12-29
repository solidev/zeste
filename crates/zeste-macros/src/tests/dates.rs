//! chrono's types refused, each with jiff's name.

use syn::parse_quote;

use super::refused;
use crate::dates::{chrono_type, refuse_chrono};

#[test]
fn each_type_of_chrono_is_told_jiffs() {
    let told = |ty: syn::Type| chrono_type(&ty).map_err(|e| e.to_string());
    for (ty, expected) in [
        (
            parse_quote!(chrono::DateTime<chrono::Utc>),
            "`DateTime<chrono::Utc>` is chrono's: zeste's dates and times are jiff's, write \
             `Timestamp` (zeste::db::jiff::Timestamp)",
        ),
        (
            parse_quote!(Option<Vec<NaiveDate>>),
            "`NaiveDate` is chrono's: zeste's dates and times are jiff's, write `Date` \
             (zeste::db::jiff::civil::Date)",
        ),
        (
            parse_quote!(Option<NaiveDateTime>),
            "`NaiveDateTime` is chrono's: zeste's dates and times are jiff's, write `DateTime` \
             (zeste::db::jiff::civil::DateTime)",
        ),
        (
            parse_quote!(NaiveTime),
            "`NaiveTime` is chrono's: zeste's dates and times are jiff's, write `Time` \
             (zeste::db::jiff::civil::Time)",
        ),
    ] {
        assert_eq!(told(ty), Err(expected.to_owned()));
    }
    for jiffs in [
        parse_quote!(Option<jiff::civil::DateTime>),
        parse_quote!(Timestamp),
        parse_quote!(Vec<Date>),
        parse_quote!(BrandId),
    ] {
        assert_eq!(told(jiffs), Ok(()));
    }
}

#[test]
fn every_field_is_told_at_once() {
    let input: syn::DeriveInput = parse_quote!(
        struct Journey {
            id: i64,
            departs_at: DateTime<Utc>,
            day: Option<NaiveDate>,
        }
    );
    let errors = refuse_chrono(&input).unwrap_err();
    assert_eq!(errors.into_iter().count(), 2);
}

/// Each derive that reads a column or a parameter refuses them.
#[test]
fn the_derives_refuse_them() {
    let input: syn::DeriveInput = parse_quote!(
        struct Journey {
            departs_at: Option<DateTime<Utc>>,
        }
    );
    for expand in [
        crate::model::expand,
        crate::serializer::expand,
        crate::input::expand,
        crate::filterset::expand,
        crate::parameters::expand,
        crate::row::expand,
    ] {
        assert!(refused(expand(input.clone())).contains("write `Timestamp`"));
    }
}
