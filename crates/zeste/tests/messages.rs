//! zeste's messages, frozen: every [`Msg`] in English and in French, with
//! sample values (`tests/snapshots/messages__messages.snap`), so that a
//! sentence changed, or a French missing, is seen in review. The book's
//! "zeste's own messages" quotes the table.

use zeste::api::{Message, Msg};
use zeste::query::translate::HasLanguage;

/// A language by its code alone: what a library's catalogue is matched on.
struct Code(&'static str);

impl HasLanguage for Code {
    fn language_index(&self) -> usize {
        usize::MAX
    }

    fn language_code(&self) -> &'static str {
        self.0
    }
}

/// Each message, once, with sample values (`Throttled` at 1 and 2).
fn every() -> Vec<Msg> {
    vec![
        Msg::Required,
        Msg::NotNull,
        Msg::Blank,
        Msg::MaxLength { max: 3 },
        Msg::MinLength { min: 3 },
        Msg::Email,
        Msg::Url,
        Msg::MinValue { min: "1".into() },
        Msg::MaxValue { max: "3".into() },
        Msg::NotAChoice {
            value: "lost".into(),
        },
        Msg::SelectChoice,
        Msg::Integer,
        Msg::Number,
        Msg::Boolean,
        Msg::NotAString,
        Msg::Dictionary { kind: "str".into() },
        Msg::List { kind: "str".into() },
        Msg::Invalid,
        Msg::DateFormat,
        Msg::TimeFormat,
        Msg::DateTimeFormat,
        Msg::TimestampFormat,
        Msg::Unique,
        Msg::UniqueSet {
            fields: "a, b".into(),
        },
        Msg::NoSuchKey {
            value: "lost".into(),
        },
        Msg::KeyPrefix {
            prefix: "stor".into(),
        },
        Msg::KeyPrefixNot {
            prefix: "stor".into(),
            sent: "10".into(),
        },
        Msg::JsonObject,
        Msg::InvalidJson {
            line: 1,
            column: 7,
            problem: Box::new(Message::from(Msg::JsonEof)),
        },
        Msg::JsonSyntax,
        Msg::JsonEof,
        Msg::JsonData,
        Msg::JsonIo,
        Msg::InvalidForm {
            problem: Box::new(Message::from(Msg::FormNoPart)),
        },
        Msg::FormBoundary,
        Msg::FormNoPart,
        Msg::FormLine,
        Msg::FormHeaders,
        Msg::FormEnd,
        Msg::FormNameless,
        Msg::FormUtf8,
        Msg::UnreadableBody,
        Msg::TooLarge,
        Msg::ParamRequired,
        Msg::FilterRefused,
        Msg::EnterNumber,
        Msg::EnterNumbers,
        Msg::EnterBoolean,
        Msg::EnterTrueFalse,
        Msg::EnterTrueFalses,
        Msg::DateFormats,
        Msg::TimeFormats,
        Msg::DateTimeFormats,
        Msg::TimestampFormats,
        Msg::EnterDuration,
        Msg::EnterDurations,
        Msg::EnterUuid,
        Msg::EnterUuids,
        Msg::EnterValue,
        Msg::EnterValues,
        Msg::OneOf {
            values: "a, b".into(),
        },
        Msg::UnknownFields {
            names: "nmae".into(),
        },
        Msg::UnknownFilters {
            here: "lines".into(),
            names: "nmae".into(),
        },
        Msg::Limit {
            max: 3,
            raw: "x".into(),
        },
        Msg::Offset { raw: "x".into() },
        Msg::FieldsSyntax {
            param: "fields".into(),
            problem: Box::new(Message::from(Msg::FieldsMissing { c: ')' })),
        },
        Msg::FieldsMissing { c: ')' },
        Msg::FieldsUnexpected { c: ')' },
        Msg::FieldsDepth { max: 3 },
        Msg::FieldsItems { max: 3 },
        Msg::FieldsNameBefore { c: ')' },
        Msg::FieldsName,
        Msg::FieldsNoEquals {
            text: "name".into(),
        },
        Msg::FieldsNoName {
            text: "name".into(),
        },
        Msg::FilterTwice {
            path: "lines".into(),
            name: "export".into(),
            first: "1".into(),
            second: "2".into(),
        },
        Msg::AliasSelection {
            field: "lines".into(),
            of: "`a`".into(),
        },
        Msg::NotNested {
            field: "lines".into(),
        },
        Msg::NoFilters {
            field: "lines".into(),
        },
        Msg::AtPath {
            path: "lines".into(),
            inner: Box::new(Message::from(Msg::UnknownFields {
                names: "nmae".into(),
            })),
        },
        Msg::OmitFilters {
            item: "lines".into(),
        },
        Msg::TooManyRows {
            n: "2".into(),
            max: 3,
        },
        Msg::TooManyExported { count: 12, max: 3 },
        Msg::NotACursor,
        Msg::CursorOrdering {
            given: "title".into(),
            asked: "-title".into(),
        },
        Msg::PageLast,
        Msg::Regex {
            cause: "missing a closing bracket".into(),
        },
        Msg::NoExport {
            name: "export".into(),
        },
        Msg::Really,
        Msg::Unauthorized,
        Msg::Forbidden,
        Msg::NotFound,
        Msg::MethodNotAllowed,
        Msg::Internal,
        Msg::Unavailable,
        Msg::Throttled { n: 1 },
        Msg::Throttled { n: 2 },
        Msg::Referenced {
            by: "contracts_contract.client_id".into(),
        },
        Msg::UniqueViolated {
            name: "export".into(),
        },
        Msg::ForeignKeyViolated {
            name: "export".into(),
        },
        Msg::NotNullViolated {
            name: "export".into(),
        },
        Msg::CheckViolated {
            name: "export".into(),
        },
        Msg::Csrf {
            origin: "https://evil.example".into(),
        },
        Msg::FileKey { key: "nope".into() },
        Msg::FlagsList,
        Msg::FlagShape,
        Msg::FlagLength,
    ]
}

/// A new message without its line here does not compile.
#[allow(dead_code)]
fn listed(msg: &Msg) {
    match msg {
        Msg::Required
        | Msg::NotNull
        | Msg::Blank
        | Msg::MaxLength { .. }
        | Msg::MinLength { .. }
        | Msg::Email
        | Msg::Url
        | Msg::MinValue { .. }
        | Msg::MaxValue { .. }
        | Msg::NotAChoice { .. }
        | Msg::SelectChoice
        | Msg::Integer
        | Msg::Number
        | Msg::Boolean
        | Msg::NotAString
        | Msg::Dictionary { .. }
        | Msg::List { .. }
        | Msg::Invalid
        | Msg::DateFormat
        | Msg::TimeFormat
        | Msg::DateTimeFormat
        | Msg::TimestampFormat
        | Msg::Unique
        | Msg::UniqueSet { .. }
        | Msg::NoSuchKey { .. }
        | Msg::KeyPrefix { .. }
        | Msg::KeyPrefixNot { .. }
        | Msg::JsonObject
        | Msg::InvalidJson { .. }
        | Msg::JsonSyntax
        | Msg::JsonEof
        | Msg::JsonData
        | Msg::JsonIo
        | Msg::InvalidForm { .. }
        | Msg::FormBoundary
        | Msg::FormNoPart
        | Msg::FormLine
        | Msg::FormHeaders
        | Msg::FormEnd
        | Msg::FormNameless
        | Msg::FormUtf8
        | Msg::UnreadableBody
        | Msg::TooLarge
        | Msg::ParamRequired
        | Msg::FilterRefused
        | Msg::EnterNumber
        | Msg::EnterNumbers
        | Msg::EnterBoolean
        | Msg::EnterTrueFalse
        | Msg::EnterTrueFalses
        | Msg::DateFormats
        | Msg::TimeFormats
        | Msg::DateTimeFormats
        | Msg::TimestampFormats
        | Msg::EnterDuration
        | Msg::EnterDurations
        | Msg::EnterUuid
        | Msg::EnterUuids
        | Msg::EnterValue
        | Msg::EnterValues
        | Msg::OneOf { .. }
        | Msg::UnknownFields { .. }
        | Msg::UnknownFilters { .. }
        | Msg::Limit { .. }
        | Msg::Offset { .. }
        | Msg::FieldsSyntax { .. }
        | Msg::FieldsMissing { .. }
        | Msg::FieldsUnexpected { .. }
        | Msg::FieldsDepth { .. }
        | Msg::FieldsItems { .. }
        | Msg::FieldsNameBefore { .. }
        | Msg::FieldsName
        | Msg::FieldsNoEquals { .. }
        | Msg::FieldsNoName { .. }
        | Msg::FilterTwice { .. }
        | Msg::AliasSelection { .. }
        | Msg::NotNested { .. }
        | Msg::NoFilters { .. }
        | Msg::AtPath { .. }
        | Msg::OmitFilters { .. }
        | Msg::TooManyRows { .. }
        | Msg::TooManyExported { .. }
        | Msg::NotACursor
        | Msg::CursorOrdering { .. }
        | Msg::PageLast
        | Msg::Regex { .. }
        | Msg::NoExport { .. }
        | Msg::Really
        | Msg::Unauthorized
        | Msg::Forbidden
        | Msg::NotFound
        | Msg::MethodNotAllowed
        | Msg::Internal
        | Msg::Unavailable
        | Msg::Throttled { .. }
        | Msg::Referenced { .. }
        | Msg::UniqueViolated { .. }
        | Msg::ForeignKeyViolated { .. }
        | Msg::NotNullViolated { .. }
        | Msg::CheckViolated { .. }
        | Msg::Csrf { .. }
        | Msg::FileKey { .. }
        | Msg::FlagsList
        | Msg::FlagShape
        | Msg::FlagLength => {}
    }
}

#[test]
fn every_message_in_english_and_in_french() {
    let mut table = String::new();
    for msg in every() {
        let message = Message::from(msg.clone());
        let (en, fr) = (message.text(&Code("en")), message.text(&Code("fr")));
        assert_ne!(en, fr, "{msg:?} has no French");
        table.push_str(&format!("{}\n  en: {en}\n  fr: {fr}\n", msg.code()));
    }
    insta::assert_snapshot!("messages", table);
}

/// A parameter's values (`#[derive(ParamValue)]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::ParamValue)]
pub enum Sort {
    Asc,
    Desc,
}

/// A parameter type of an application's own, refusing with its text.
#[derive(Debug, PartialEq)]
pub struct Colour;

impl zeste::api::ParamType for Colour {
    fn parse(raw: &str) -> Result<Colour, zeste::api::Message> {
        match raw {
            "red" => Ok(Colour),
            _ => Err("Not a colour.".into()),
        }
    }

    fn schema() -> serde_json::Value {
        serde_json::json!({ "type": "string" })
    }
}

#[test]
fn a_parameter_s_refusal_is_a_message() {
    use zeste::api::ParamType;
    let refused = Sort::parse("up").unwrap_err();
    assert_eq!(refused.text(&Code("fr")), "Valeurs attendues : asc, desc.");
    assert_eq!(refused.text(&Code("en")), "Expected one of: asc, desc.");
    let colour = Colour::parse("blue").unwrap_err();
    assert!(matches!(colour, Message::Text(_)));
    assert_eq!(
        colour.text(&Code("fr")),
        "Not a colour.",
        "an application's text, as it is"
    );
    let number = i32::parse("x").unwrap_err();
    assert_eq!(number.text(&Code("fr")), "Saisissez un nombre.");
    // A text equal to one of zeste's sentences stays the application's.
    let text = Message::from("Not found.");
    assert!(matches!(text, Message::Text(_)));
    assert_eq!(text.text(&Code("fr")), "Not found.");
}
