use super::Db;

#[test]
fn a_schema_keeps_the_urls_options() {
    let url = "postgres://u:p@localhost/db?options=-c%20TimeZone%3DEurope/Paris";
    let config = Db::schema_config(url, "t1").unwrap();
    assert_eq!(
        config.get_options(),
        Some("-c TimeZone=Europe/Paris -c search_path=t1,public")
    );
    let config = Db::schema_config("postgres://u:p@localhost/db", "t1").unwrap();
    assert_eq!(config.get_options(), Some("-c search_path=t1,public"));
}
