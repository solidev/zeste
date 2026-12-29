use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lang {
    Fr,
    En,
    Es,
}

impl Language for Lang {
    const ALL: &'static [Lang] = &[Lang::Fr, Lang::En, Lang::Es];
    const CODES: &'static [&'static str] = &["fr", "en", "es"];
    fn index(self) -> usize {
        self as usize
    }
}

#[test]
fn the_master_is_always_last() {
    let langs = Langs::new([Lang::Es, Lang::Fr, Lang::En, Lang::Es]);
    assert_eq!(
        langs.iter().collect::<Vec<_>>(),
        [Lang::Es, Lang::En, Lang::Fr]
    );
    assert_eq!(
        Langs::from(Lang::En).iter().collect::<Vec<_>>(),
        [Lang::En, Lang::Fr]
    );
    assert_eq!(Langs::from(Lang::Fr).iter().collect::<Vec<_>>(), [Lang::Fr]);
    assert_eq!(Langs::<Lang>::master().indexes().collect::<Vec<_>>(), [0]);
    assert_eq!(format!("{langs:?}"), r#"Langs["es", "en", "fr"]"#);
}

#[test]
fn a_code_names_a_language() {
    assert_eq!(Lang::parse("es"), Some(Lang::Es));
    assert_eq!(Lang::parse("de"), None);
    assert_eq!(Lang::En.code(), "en");
    assert_eq!(Lang::master(), Lang::Fr);
}
