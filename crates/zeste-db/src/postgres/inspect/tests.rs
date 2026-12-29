use super::*;

#[test]
fn definitions() {
    assert_eq!(
        index_sql("CREATE INDEX a_name_like ON public.a USING btree (name varchar_pattern_ops)"),
        "USING btree (name varchar_pattern_ops)"
    );
    assert_eq!(
        check_sql("CHECK ((platforms >= 0))").as_deref(),
        Some("(platforms >= 0)")
    );
    assert_eq!(check_sql("UNIQUE (a)"), None);
}
