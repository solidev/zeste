//! A message's machine code, DRF's (`required`, `max_length`,
//! `throttled`…), for an error format that sends codes; and its English.

use super::Msg;

impl Msg {
    /// DRF's code for it, or zeste's in DRF's manner.
    pub fn code(&self) -> &'static str {
        match self {
            Msg::Required | Msg::ParamRequired => "required",
            Msg::NotNull => "null",
            Msg::Blank => "blank",
            Msg::MaxLength { .. } => "max_length",
            Msg::MinLength { .. } => "min_length",
            Msg::MinValue { .. } => "min_value",
            Msg::MaxValue { .. } => "max_value",
            Msg::NotAChoice { .. } | Msg::SelectChoice | Msg::OneOf { .. } => "invalid_choice",
            Msg::Unique | Msg::UniqueSet { .. } | Msg::UniqueViolated { .. } => "unique",
            Msg::NoSuchKey { .. } => "does_not_exist",
            Msg::List { .. } => "not_a_list",
            Msg::Dictionary { .. } => "not_a_dict",
            Msg::JsonObject
            | Msg::InvalidJson { .. }
            | Msg::InvalidForm { .. }
            | Msg::UnreadableBody => "parse_error",
            Msg::TooLarge => "too_large",
            Msg::Unauthorized => "not_authenticated",
            Msg::Forbidden | Msg::Csrf { .. } => "permission_denied",
            Msg::NotFound => "not_found",
            Msg::MethodNotAllowed => "method_not_allowed",
            Msg::Internal => "error",
            Msg::Unavailable => "unavailable",
            Msg::Throttled { .. } => "throttled",
            Msg::Referenced { .. } | Msg::ForeignKeyViolated { .. } => "protected",
            Msg::FilterRefused | Msg::UnknownFields { .. } | Msg::UnknownFilters { .. } => {
                "unknown"
            }
            _ => "invalid",
        }
    }

    /// Its English: its master's text.
    pub fn english(&self) -> std::borrow::Cow<'static, str> {
        zeste_query::translate::Translate::text(self, &super::English)
    }
}
