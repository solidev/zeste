//! What the examples write to `out/`.

use std::fmt::Debug;

/// The SQL of an example, in out/NAME.sql: the statement, then its
/// parameters and the settings it carries, or the error that refused it.
pub fn sql<E: Debug>(name: &str, sql: Result<zeste::query::Sql, E>) {
    let text = match sql {
        Ok(sql) => {
            let set = settings(&sql);
            format!("{}\n-- params: {:?}\n{set}", sql.text, sql.params)
        }
        Err(e) => format!("-- refused: {e:?}\n"),
    };
    write(name, "sql", &text);
}

/// The settings a statement carries, a line each.
fn settings(sql: &zeste::query::Sql) -> String {
    let line = |(name, value): &(&str, String)| format!("-- SET LOCAL {name} = '{value}'\n");
    sql.settings.iter().map(line).collect()
}

/// What an example read, in out/NAME.txt, one value a line.
pub fn rows<T: Debug>(name: &str, rows: impl IntoIterator<Item = T>) {
    let text: String = rows.into_iter().map(|r| format!("{r:?}\n")).collect();
    write(name, "txt", &text);
}

/// A text, in out/NAME.txt.
pub fn text(name: &str, text: &str) {
    write(name, "txt", text);
}

/// A text, in out/NAME.EXT.
pub fn text_as(name: &str, ext: &str, text: &str) {
    write(name, ext, &format!("{text}\n"));
}

/// One value, in out/NAME.txt.
pub fn value<T: Debug>(name: &str, value: T) {
    write(name, "txt", &format!("{value:?}\n"));
}

fn write(name: &str, ext: &str, text: &str) {
    std::fs::write(format!("out/{name}.{ext}"), text).unwrap();
}

/// The `WHERE` of a statement and its parameters, in out/NAME.sql: what a
/// page about conditions shows of it.
pub fn cond<E: std::fmt::Display>(name: &str, sql: Result<zeste::query::Sql, E>) {
    from_clause(name, sql, "WHERE")
}

/// The `FROM`, its joins and the `WHERE` of a statement, in out/NAME.sql:
/// what a page about relations shows of it.
pub fn from<E: std::fmt::Display>(name: &str, sql: Result<zeste::query::Sql, E>) {
    from_clause(name, sql, "FROM")
}

fn from_clause<E: std::fmt::Display>(name: &str, sql: Result<zeste::query::Sql, E>, start: &str) {
    let text = match sql {
        Ok(sql) => {
            let mut lines: Vec<String> = sql
                .text
                .lines()
                .skip_while(|l| !l.starts_with(start))
                .take_while(|l| {
                    !l.starts_with("ORDER BY") && !l.starts_with("LIMIT")
                        || l.starts_with("FOR UPDATE")
                })
                .map(str::to_owned)
                .collect();
            if lines.is_empty() {
                lines.push("-- no WHERE".to_owned());
            }
            let (text, set) = (lines.join("\n"), settings(&sql));
            format!("{text}\n-- params: {:?}\n{set}", sql.params)
        }
        Err(e) => format!("-- refused: {e}\n"),
    };
    write(name, "sql", &text);
}

/// A refusal, in out/NAME.txt.
pub fn refused<E: std::fmt::Display>(name: &str, e: E) {
    write(name, "txt", &format!("{e}\n"));
}

/// The `ORDER BY` and what follows it, in out/NAME.sql.
pub fn order<E: std::fmt::Display>(name: &str, sql: Result<zeste::query::Sql, E>) {
    let text = match sql {
        Ok(sql) => {
            let lines: Vec<&str> = sql
                .text
                .lines()
                .filter(|l| {
                    l.contains(" JOIN ")
                        || l.starts_with("ORDER BY")
                        || l.starts_with("LIMIT")
                        || l.starts_with("OFFSET")
                })
                .collect();
            format!("{}\n-- params: {:?}\n", lines.join("\n"), sql.params)
        }
        Err(e) => format!("-- refused: {e}\n"),
    };
    write(name, "sql", &text);
}
