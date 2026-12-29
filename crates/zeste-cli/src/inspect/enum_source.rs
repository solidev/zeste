//! The enumerated types of a domain, written as Rust enums
//! (`#[derive(EnumType)]`) in its models crate's `enums.rs`: a variant per
//! label, each label said (`#[choice("PRV")]`), the type's name said
//! (`#[enum_type(name = "order_status")]`), so that nothing depends on how
//! a name is spelt in Rust.

use std::fmt::Write as _;

use zeste_db::migrations::EnumState;

use super::names::camel;

/// The Rust name of an enumerated type: `order_status`, `OrderStatus`.
pub(super) fn enum_name(sql: &str) -> String {
    camel(sql)
}

/// A variant's name for a label: `PRV` and `prv`, `Prv`; `2-wheels`,
/// `V2Wheels`; nothing usable, `Label`.
fn variant(label: &str) -> String {
    let mut out = String::new();
    for word in label
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(&chars.as_str().to_lowercase());
        }
    }
    match out.chars().next() {
        None => "Label".to_owned(),
        Some(c) if c.is_ascii_digit() => format!("V{out}"),
        Some(_) => out,
    }
}

/// `enums.rs`: every type given, in order.
pub(super) fn enums_source(enums: &[&EnumState]) -> String {
    let mut text = String::from(
        "//! The enumerated types of the database this domain's tables use.\n\n\
         use zeste::prelude::*;\n",
    );
    for state in enums {
        let _ = write!(
            text,
            "\n/// `{}`.\n#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, EnumType)]\n\
             #[enum_type(name = {:?})]\npub enum {} {{\n",
            state.name,
            state.name,
            enum_name(&state.name)
        );
        let mut used: Vec<String> = Vec::new();
        for (at, label) in state.labels.iter().enumerate() {
            let mut name = variant(label);
            if used.contains(&name) {
                name = format!("{name}{at}");
            }
            if at == 0 {
                text.push_str("    #[default]\n");
            }
            let _ = writeln!(text, "    #[choice({label:?})]\n    {name},");
            used.push(name);
        }
        text.push_str("}\n");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_of_labels() {
        assert_eq!(variant("PRV"), "Prv");
        assert_eq!(variant("service"), "Service");
        assert_eq!(variant("2-wheels"), "V2Wheels");
        assert_eq!(variant("in progress"), "InProgress");
        assert_eq!(variant("--"), "Label");
    }

    #[test]
    fn a_type_written() {
        let state = EnumState {
            name: "record_status".into(),
            labels: vec!["OK".into(), "ok".into()],
        };
        let text = enums_source(&[&state]);
        assert!(
            text.ends_with(
                "#[enum_type(name = \"record_status\")]\npub enum RecordStatus {\n    \
                 #[default]\n    #[choice(\"OK\")]\n    Ok,\n    #[choice(\"ok\")]\n    Ok1,\n}\n"
            ),
            "{text}"
        );
    }
}
