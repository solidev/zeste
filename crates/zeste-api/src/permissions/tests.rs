use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode {
    Full,
    Active,
    Read,
    Write,
    Public,
}

static RULES: &[Rule<Mode>] = &[
    Rule::new(Who::Superuser, Actions::All, Mode::Full),
    Rule::new(
        Who::Group(&["storage_*", "member_admin"]),
        Actions::Only(&["list", "retrieve", "send"]),
        Mode::Active,
    ),
    Rule::new(
        Who::Authenticated,
        Actions::Only(&["list", "retrieve", "dates"]),
        Mode::Read,
    ),
    Rule::new(
        Who::Authenticated,
        Actions::Only(&["send", "dates"]),
        Mode::Write,
    ),
    Rule::new(Who::Anyone, Actions::Only(&["retrieve"]), Mode::Public),
];

fn user(superuser: bool, groups: &[&str]) -> Identity {
    Identity {
        id: 1.into(),
        is_superuser: superuser,
        is_staff: false,
        groups: groups.iter().map(|g| (*g).to_owned()).collect(),
        group_ids: Default::default(),
        ..Default::default()
    }
}

#[test]
fn first_accepting_rule_wins() {
    let root = user(true, &[]);
    let member = user(false, &["member_admin"]);
    let plain = user(false, &["other"]);
    let table: &[(Option<&Identity>, &str, Option<Mode>)] = &[
        (Some(&root), "list", Some(Mode::Full)),
        (Some(&root), "anything", Some(Mode::Full)),
        (Some(&member), "list", Some(Mode::Active)),
        (Some(&member), "send", Some(Mode::Active)),
        // Not covered by the group rule: the next accepting rule.
        (Some(&member), "dates", Some(Mode::Read)),
        (Some(&plain), "list", Some(Mode::Read)),
        (Some(&plain), "send", Some(Mode::Write)),
        // An action listed in two rules gets the first one.
        (Some(&plain), "dates", Some(Mode::Read)),
        (Some(&plain), "destroy", None),
        (None, "retrieve", Some(Mode::Public)),
        (None, "list", None),
    ];
    for (who, action, expected) in table {
        assert_eq!(resolve(RULES, *who, action), *expected, "{who:?} {action}");
    }
}

#[test]
fn group_patterns() {
    assert!(group_matches("member_admin", "member_admin"));
    assert!(!group_matches("member_admin", "member_admin_x"));
    assert!(group_matches("storage_*", "storage_12"));
    assert!(group_matches("storage_*", "storage_abc"));
    // A wildcard pattern only anchors the start.
    assert!(group_matches("storage_*", "storage_12_extra"));
    assert!(!group_matches("storage_*", "storage_"));
    assert!(!group_matches("storage_*", "storage_X"));
    assert!(!group_matches("storage_*", "my_storage_1"));
    assert!(group_matches("*_admin", "member_admin"));
    assert!(!group_matches("*_admin", "_admin"));
    assert!(group_matches("a*b*", "a1b2"));
}
