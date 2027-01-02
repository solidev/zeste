use super::*;

struct A(i64);
struct B(&'static str);
impl Parameters for A {
    const NAMES: &'static [&'static str] = &["a"];
    fn read(parser: &mut Parser<'_>) -> Self {
        A(parser.param(&["a"]).unwrap_or(0))
    }
    fn describe() -> Vec<Parameter> {
        Vec::new()
    }
}
impl Parameters for B {
    const NAMES: &'static [&'static str] = &["b"];
    fn read(_: &mut Parser<'_>) -> Self {
        B("read")
    }
    fn describe() -> Vec<Parameter> {
        Vec::new()
    }
}

#[test]
fn slots_keep_one_value_per_type() {
    let slots = Slots::default();
    assert!(slots.get::<A>().is_none());
    slots.insert(A(1));
    slots.insert(A(2));
    assert_eq!(slots.get::<A>().map(|a| a.0), Some(1));
    assert_eq!(slots.get_or_insert(|| B("made")).0, "made");
    assert_eq!(slots.get::<B>().map(|b| b.0), Some("made"));
    assert_eq!(slots.get::<A>().map(|a| a.0), Some(1));
}

#[test]
fn names_are_checked_across_lists() {
    assert_eq!(repeated(&[&["a", "b"], &["c"], &[]]), None);
    assert_eq!(repeated(&[&["a", "b"], &["c", "b"]]), Some("b"));
    assert_eq!(repeated(&[&["a", "a"]]), Some("a"));
    assert_eq!(repeated(&[&["x"], RESERVED, &["page"]]), Some("page"));
}

#[test]
#[should_panic(expected = "two `b` there")]
fn a_repeated_name_is_told() {
    refuse_repeated(&[&["a", "b"], &["b"]], "two `", "` there");
}

#[test]
fn values_parse_or_say_why() {
    assert_eq!(<bool as ParamType>::parse("TRUE"), Ok(true));
    assert!(<bool as ParamType>::parse("yes").is_err());
    assert_eq!(<Vec<i64> as ParamType>::parse("1, ,2"), Ok(vec![1, 2]));
    assert!(<Vec<i64> as ParamType>::parse("1,x").is_err());
    assert_eq!(read_from::<A>("a=3").map(|a| a.0).ok(), Some(3));
    assert!(read_from::<A>("a=x").is_err());
}
