//! [`Msg`]: every sentence zeste says to a client, English its master (each
//! variant's `#[msg]`), its translations in `zeste-api/locale/<code>.po`
//! (book: "zeste's own messages"). Most are DRF's, Django's,
//! django-filter's and simplejwt's own sentences, so that their French is
//! theirs.

use zeste_macros::Translate;

use super::Message;

/// A sentence of zeste's to a client, with what it says. Written in the
/// language of the request when the answer is (`Message::text`). Each
/// variant's `#[msg]` is its documentation: its English, its values.
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Eq, Translate)]
pub enum Msg {
    // --- a body's fields -------------------------------------------------
    #[msg("This field is required.")]
    Required,
    #[msg("This field may not be null.")]
    NotNull,
    #[msg("This field may not be blank.")]
    Blank,
    #[msg("Ensure this field has no more than {max} characters.")]
    MaxLength { max: usize },
    #[msg("Ensure this field has at least {min} characters.")]
    MinLength { min: usize },
    #[msg("Enter a valid email address.")]
    Email,
    #[msg("Enter a valid URL.")]
    Url,
    #[msg("Ensure this value is greater than or equal to {min}.")]
    MinValue { min: String },
    #[msg("Ensure this value is less than or equal to {max}.")]
    MaxValue { max: String },
    #[msg("\"{value}\" is not a valid choice.")]
    NotAChoice { value: String },
    #[msg("Select a valid choice.")]
    SelectChoice,
    #[msg("A valid integer is required.")]
    Integer,
    #[msg("A valid number is required.")]
    Number,
    #[msg("Must be a valid boolean.")]
    Boolean,
    #[msg("Not a valid string.")]
    NotAString,
    #[msg("Invalid data. Expected a dictionary, but got {kind}.")]
    Dictionary { kind: String },
    #[msg("Expected a list of items but got type \"{kind}\".")]
    List { kind: String },
    #[msg("Invalid value.")]
    Invalid,
    // A date, a time or a moment not in its one format (`zeste::api::dates`).
    #[msg("Expected a date as YYYY-MM-DD.")]
    DateFormat,
    #[msg("Expected a time as HH:MM or HH:MM:SS.")]
    TimeFormat,
    #[msg("Expected a date and time without an offset, as YYYY-MM-DDTHH:MM:SS.")]
    DateTimeFormat,
    #[msg("Expected a moment with its offset, as YYYY-MM-DDTHH:MM:SSZ or …+01:00.")]
    TimestampFormat,
    #[msg("An object with this value already exists.")]
    Unique,
    #[msg("The fields {fields} must make a unique set.")]
    UniqueSet { fields: String },
    #[msg("Invalid pk \"{value}\" - object does not exist.")]
    NoSuchKey { value: String },
    #[msg("Expected a `{prefix}_…` key.")]
    KeyPrefix { prefix: String },
    #[msg("Expected a `{prefix}_…` key, not {sent}.")]
    KeyPrefixNot { prefix: String, sent: String },
    // --- a body ----------------------------------------------------------
    #[msg("Expected a JSON object.")]
    JsonObject,
    #[msg("Invalid JSON at line {line}, column {column}: {problem}.")]
    InvalidJson {
        line: usize,
        column: usize,
        problem: Box<Message>,
    },
    #[msg("the text is not JSON")]
    JsonSyntax,
    #[msg("it ends too soon")]
    JsonEof,
    #[msg("a value is not of the expected type")]
    JsonData,
    #[msg("it could not be read")]
    JsonIo,
    #[msg("Invalid form: {problem}.")]
    InvalidForm { problem: Box<Message> },
    #[msg("no boundary")]
    FormBoundary,
    #[msg("no part")]
    FormNoPart,
    #[msg("a part's line")]
    FormLine,
    #[msg("a part's headers")]
    FormHeaders,
    #[msg("a part's end")]
    FormEnd,
    #[msg("a part without a name")]
    FormNameless,
    #[msg("a text that is not UTF-8")]
    FormUtf8,
    #[msg("Unreadable body.")]
    UnreadableBody,
    #[msg("Request body too large.")]
    TooLarge,
    // --- query parameters and filters ------------------------------------
    #[msg("This parameter is required.")]
    ParamRequired,
    #[msg("This filter is not supported.")]
    FilterRefused,
    #[msg("Enter a number.")]
    EnterNumber,
    #[msg("Enter a comma-separated list of numbers.")]
    EnterNumbers,
    #[msg("Enter true, false, 1 or 0.")]
    EnterBoolean,
    #[msg("Enter true or false.")]
    EnterTrueFalse,
    #[msg("Enter a comma-separated list of true or false.")]
    EnterTrueFalses,
    #[msg("Expected a comma-separated list of dates, each as YYYY-MM-DD.")]
    DateFormats,
    #[msg("Expected a comma-separated list of times, each as HH:MM or HH:MM:SS.")]
    TimeFormats,
    #[msg(
        "Expected a comma-separated list of dates and times without an offset, each as YYYY-MM-DDTHH:MM:SS."
    )]
    DateTimeFormats,
    #[msg(
        "Expected a comma-separated list of moments with their offset, each as YYYY-MM-DDTHH:MM:SSZ or …+01:00."
    )]
    TimestampFormats,
    #[msg("Enter a valid duration.")]
    EnterDuration,
    #[msg("Enter a comma-separated list of durations.")]
    EnterDurations,
    #[msg("Enter a valid UUID.")]
    EnterUuid,
    #[msg("Enter a comma-separated list of UUIDs.")]
    EnterUuids,
    #[msg("Enter a valid value.")]
    EnterValue,
    #[msg("Enter a comma-separated list of valid values.")]
    EnterValues,
    #[msg("Expected one of: {values}.")]
    OneOf { values: String },
    #[msg("Unknown field(s): {names}.")]
    UnknownFields { names: String },
    #[msg("Unknown filter(s) for `{here}`: {names}.")]
    UnknownFilters { here: String, names: String },
    #[msg("`limit` is how many rows a page holds, from 1 to {max}: `{raw}` is not.")]
    Limit { max: u64, raw: String },
    #[msg("`offset` is how many rows to skip, from 0: `{raw}` is not.")]
    Offset { raw: String },
    #[msg("`{param}`: {problem}.")]
    FieldsSyntax {
        param: String,
        problem: Box<Message>,
    },
    #[msg("a `{c}` is missing")]
    FieldsMissing { c: char },
    #[msg("unexpected `{c}`")]
    FieldsUnexpected { c: char },
    #[msg("more than {max} levels")]
    FieldsDepth { max: usize },
    #[msg("more than {max} names")]
    FieldsItems { max: usize },
    #[msg("a name is missing before `{c}`")]
    FieldsNameBefore { c: char },
    #[msg("a name is missing")]
    FieldsName,
    #[msg("a filter without `=`: `{text}`")]
    FieldsNoEquals { text: String },
    #[msg("a filter without a name: `{text}`")]
    FieldsNoName { text: String },
    #[msg("`{path}`: the filter `{name}` is given two values, `{first}` and `{second}`.")]
    FilterTwice {
        path: String,
        name: String,
        first: String,
        second: String,
    },
    #[msg(
        "`{field}` is an alias of {of}: it takes no selection and no filters; give them to the field."
    )]
    AliasSelection { field: String, of: String },
    #[msg("`{field}` is not a nested field: there are no fields to choose inside.")]
    NotNested { field: String },
    #[msg("`{field}` takes no filters: only a nested list that names them does.")]
    NoFilters { field: String },
    #[msg("`{path}`: {inner}")]
    AtPath { path: String, inner: Box<Message> },
    #[msg("`omit`: `{item}` has filters, which mean nothing there.")]
    OmitFilters { item: String },
    #[msg("{n}: more than this list answers ({max}). Filter it.")]
    TooManyRows { n: String, max: u64 },
    #[msg("{count} rows: more than an export answers ({max}). Filter it.")]
    TooManyExported { count: i64, max: u64 },
    #[msg(
        "`cursor` is not one this list gave: send back a page's `next` or `prev` as it is, or start again without `cursor`."
    )]
    NotACursor,
    #[msg(
        "This cursor was given for the ordering `{given}`; the request asks for `{asked}`. Keep the ordering while following the cursors, or start again without `cursor`."
    )]
    CursorOrdering { given: String, asked: String },
    #[msg(
        "`page=last`: this list does not count its rows, so it has no last page; follow `next` from the first."
    )]
    PageLast,
    #[msg("Invalid regular expression: {cause}.")]
    Regex { cause: String },
    #[msg("No export named {name}.")]
    NoExport { name: String },
    #[msg("Expected `really`.")]
    Really,
    // --- refusals and failures -------------------------------------------
    #[msg("Authentication credentials were not provided or are invalid.")]
    Unauthorized,
    #[msg("You do not have permission to perform this action.")]
    Forbidden,
    #[msg("Not found.")]
    NotFound,
    #[msg("Method not allowed.")]
    MethodNotAllowed,
    #[msg("Internal server error.")]
    Internal,
    #[msg("Service unavailable.")]
    Unavailable,
    #[msg(
        "Request was throttled. Expected available in {n} second.",
        plural = "Request was throttled. Expected available in {n} seconds."
    )]
    Throttled { n: u64 },
    #[msg("This object cannot be deleted: {by} still refers to it.")]
    Referenced { by: String },
    #[msg("An object with these values already exists ({name}).")]
    UniqueViolated { name: String },
    #[msg("A referenced object does not exist, or this one is still referenced ({name}).")]
    ForeignKeyViolated { name: String },
    #[msg("A required value is missing ({name}).")]
    NotNullViolated { name: String },
    #[msg("These values are not allowed ({name}).")]
    CheckViolated { name: String },
    #[msg("CSRF: this request comes from {origin}, not from this site.")]
    Csrf { origin: String },
    #[msg("Not a file's key: {key}.")]
    FileKey { key: String },
    // --- behaviours -------------------------------------------------------
    #[msg("`flags` is a list of strings.")]
    FlagsList,
    #[msg("Send `flag` (a string) or `flags` (a list).")]
    FlagShape,
    #[msg("A flag has 1 to 30 characters.")]
    FlagLength,
}
