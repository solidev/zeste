//! The quoted strings of a `.po` file: C's escapes, as gettext reads and
//! writes them.

/// The text of a quoted string's inside (`Say \"hi\"\n`): its escapes
/// read (`\n \t \r \" \\ \a \b \f \v`, octal `\NNN`). An escape gettext
/// does not know is an error.
pub fn unescape(inside: &str) -> Result<String, String> {
    let mut out = String::with_capacity(inside.len());
    let mut chars = inside.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let escaped = chars.next().ok_or("a string ends with `\\`")?;
        out.push(match escaped {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            '"' => '"',
            '\\' => '\\',
            'a' => '\u{7}',
            'b' => '\u{8}',
            'f' => '\u{c}',
            'v' => '\u{b}',
            '0'..='7' => octal(escaped, &mut chars),
            other => return Err(format!("`\\{other}` is not an escape of a `.po` string")),
        });
    }
    Ok(out)
}

/// An octal escape's character: up to three digits, `first` read.
fn octal(first: char, chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> char {
    let mut value = first.to_digit(8).unwrap_or(0);
    for _ in 0..2 {
        match chars.peek().and_then(|c| c.to_digit(8)) {
            Some(digit) => {
                value = value * 8 + digit;
                chars.next();
            }
            None => break,
        }
    }
    char::from_u32(value).unwrap_or('\u{fffd}')
}

/// A text as the inside of a quoted string: `"`, `\` and the control
/// characters escaped.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

/// The inside of a line's quoted string (`"…"`, spaces around), or why it
/// is not one.
pub fn quoted(line: &str) -> Result<String, String> {
    let line = line.trim();
    let inside = line
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .filter(|_| line.len() >= 2)
        .ok_or_else(|| format!("`{line}` is not a quoted string"))?;
    if ends_open(inside) {
        return Err(format!("`{line}` is not a quoted string"));
    }
    unescape(inside)
}

/// Whether a string's inside ends with an escaped quote: `"a\"` is not
/// closed.
fn ends_open(inside: &str) -> bool {
    let slashes = inside.chars().rev().take_while(|c| *c == '\\').count();
    slashes % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_both_ways() {
        let text = "Say \"hi\"\n\tto C:\\";
        assert_eq!(unescape(&escape(text)).unwrap(), text);
        assert_eq!(
            unescape("\\101\\x").unwrap_err(),
            "`\\x` is not an escape of a `.po` string"
        );
        assert_eq!(unescape("\\101b").unwrap(), "Ab");
    }

    #[test]
    fn quoted_strings() {
        assert_eq!(quoted(r#"  "a \"b\""  "#).unwrap(), "a \"b\"");
        assert_eq!(quoted(r#""""#).unwrap(), "");
        assert!(quoted(r#""a\""#).is_err());
        assert!(quoted("a").is_err());
        assert!(quoted("\"").is_err());
    }
}
