use super::*;
use crate::default_plural_forms;

/// The form of each count, by the default rule of `code`.
fn forms(code: &str, counts: &[u64]) -> Vec<usize> {
    let rule = PluralForms::parse(default_plural_forms(code)).unwrap();
    counts.iter().map(|n| rule.index(*n)).collect()
}

#[test]
fn each_language_its_forms() {
    let counts = [0, 1, 2, 5, 11, 21, 22, 25, 101, 111];
    assert_eq!(forms("fr", &counts), [0, 0, 1, 1, 1, 1, 1, 1, 1, 1]);
    assert_eq!(forms("en", &counts), [1, 0, 1, 1, 1, 1, 1, 1, 1, 1]);
    assert_eq!(forms("pl", &counts), [2, 0, 1, 2, 2, 2, 1, 2, 2, 2]);
    assert_eq!(forms("ru", &counts), [2, 0, 1, 2, 2, 0, 1, 2, 0, 2]);
    assert_eq!(forms("ar", &counts), [0, 1, 2, 3, 4, 4, 4, 4, 5, 4]);
    assert_eq!(forms("ja", &counts), [0; 10]);
    assert_eq!(forms("cs", &[1, 3, 5]), [0, 1, 2]);
}

#[test]
fn a_rule_is_read_or_refused() {
    let rule = PluralForms::parse(" nplurals=2 ; plural=n>1 ").unwrap();
    assert_eq!(rule.count, 2);
    assert_eq!(rule.rule.eval(3), 1);
    assert!(
        PluralForms::parse("nplurals=0; plural=0;")
            .unwrap_err()
            .contains("not a count")
    );
    assert!(
        PluralForms::parse("nplurals=2;")
            .unwrap_err()
            .contains("nplurals=N")
    );
    assert!(
        PluralForms::parse("nplurals=2; plural=(n > 1;")
            .unwrap_err()
            .contains("`)` was expected")
    );
    assert!(
        PluralForms::parse("nplurals=2; plural=x;")
            .unwrap_err()
            .contains("`x` is not part")
    );
    assert!(
        PluralForms::parse("nplurals=2; plural=n 1;")
            .unwrap_err()
            .contains("`1` was not expected")
    );
}

#[test]
fn a_rule_beyond_its_forms_takes_the_last() {
    let rule = PluralForms::parse("nplurals=2; plural=n;").unwrap();
    assert_eq!(rule.index(7), 1);
}

#[test]
fn arithmetic_is_c_s_without_its_traps() {
    let e = |text: &str, n: u64| Expr::parse(text).unwrap().eval(n);
    assert_eq!(e("n % 0", 5), 0);
    assert_eq!(e("n / 0", 5), 0);
    assert_eq!(e("n - 1", 0), u64::MAX);
    assert_eq!(e("!n", 0), 1);
    assert_eq!(e("1 + 2 * 3", 0), 7);
    assert_eq!(e("n == 1 ? 0 : n == 2 ? 1 : 2", 2), 1);
    assert_eq!(e("n > 1 || n == 0", 0), 1);
    assert_eq!(e("(n >= 2) && (n <= 4)", 3), 1);
}

#[test]
fn the_rule_in_rust() {
    let rule = PluralForms::parse("nplurals=3; plural=(n==1 ? 0 : !(n%10>=2) ? 2 : 1);").unwrap();
    assert_eq!(
        rule.to_rust(),
        "{ let f: u64 = (if ((n == 1u64) as u64) != 0 { 0u64 } else { (if ((((n.checked_rem(10u64)\
         .unwrap_or(0) >= 2u64) as u64) == 0) as u64) != 0 { 2u64 } else { 1u64 }) }); \
         if f < 2u64 { f as usize } else { 2usize } }"
    );
}
