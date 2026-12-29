//! A `Db` that keeps the SQL of its statements ([`Db::recording`]): what
//! a cache built from some reads needs to know of them, the tables they
//! read ([`Recording::tables`]), without anyone listing them. Also a
//! scope ([`record`]): every statement any `Db` runs in a task, while a
//! future runs (a page's fragment made by code that holds its own `Db`).

use std::sync::{Arc, Mutex};

use super::Db;
use crate::locks::Held as _;

/// The statements a recording `Db` ran, in order: their SQL, without the
/// values of their parameters. Shared by the `Db`, its clones and its
/// transactions. A recording of a recording `Db` is told to both.
#[derive(Clone, Default)]
pub struct Recording(Arc<Mutex<Vec<String>>>, Option<Arc<Recording>>);

impl Recording {
    pub(super) fn push(&self, sql: &str) {
        self.0.held().push(sql.to_owned());
        if let Some(outer) = &self.1 {
            outer.push(sql);
        }
    }

    /// The SQL of each statement, in order.
    pub fn statements(&self) -> Vec<String> {
        self.0.held().clone()
    }

    /// The tables one statement names after `FROM`, `JOIN`, `UPDATE`,
    /// `INTO`, as [`Recording::tables`] reads them.
    pub fn tables_of(sql: &str) -> Vec<String> {
        tables_in(sql)
    }

    /// The tables the statements name after `FROM`, `JOIN`, `UPDATE`,
    /// `INTO`, each once, without their schema: zeste's own statements
    /// (their relations' joins and sub-queries included), and most written
    /// by hand.
    pub fn tables(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for sql in self.0.held().iter() {
            for table in tables_in(sql) {
                if !out.contains(&table) {
                    out.push(table);
                }
            }
        }
        out
    }
}

tokio::task_local! {
    /// The recording of the [`record`] the task runs in, if any.
    static SCOPE: Recording;
}

/// Runs `future` recording the SQL of every statement any `Db` runs in
/// this task meanwhile (whatever `Db`, cloned or not, in a transaction or
/// not), and returns its output with the [`Recording`]. A `record` inside
/// another tells the outer one too. A task `future` spawns is not
/// recorded.
pub async fn record<F: std::future::Future>(future: F) -> (F::Output, Recording) {
    let outer = SCOPE.try_with(Clone::clone).ok().map(Arc::new);
    let recording = Recording(Arc::default(), outer);
    let output = SCOPE.scope(recording.clone(), future).await;
    (output, recording)
}

/// Tells the scope this task runs in, if any, of a statement.
pub(super) fn in_scope(sql: &str) {
    let _ = SCOPE.try_with(|recording| recording.push(sql));
}

impl Recording {
    /// Tells the scope this task runs in (and its outer ones) of
    /// `tables`, as if a statement had read them: what a kept piece read
    /// when it was made, told when it is used again.
    pub fn read_in_scope(tables: &[String]) {
        for table in tables {
            in_scope(&format!("SELECT FROM \"{}\"", table.replace('"', "\"\"")));
        }
    }
}

impl Db {
    /// The same connections, keeping the SQL of every statement this `Db`,
    /// its clones and its transactions run, in the [`Recording`] given.
    pub fn recording(&self) -> (Db, Recording) {
        let recording = Recording(Arc::default(), self.recording.clone().map(Arc::new));
        let db = Db {
            recording: Some(recording.clone()),
            ..self.clone()
        };
        (db, recording)
    }
}

/// The words of `sql`: identifiers (quoted ones without their quotes),
/// keywords, a `(` alone.
fn words(sql: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = sql.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                let mut word = String::new();
                while let Some(c) = chars.next() {
                    match (c, chars.peek()) {
                        ('"', Some('"')) => {
                            chars.next();
                            word.push('"');
                        }
                        ('"', _) => break,
                        _ => word.push(c),
                    }
                }
                out.push(word);
            }
            '(' => out.push("(".to_owned()),
            '.' => out.push(".".to_owned()),
            c if c.is_alphanumeric() || c == '_' => {
                let mut word = String::from(c);
                while let Some(&c) = chars.peek().filter(|c| c.is_alphanumeric() || **c == '_') {
                    word.push(c);
                    chars.next();
                }
                out.push(word);
            }
            _ => {}
        }
    }
    out
}

/// The tables `sql` names after `FROM`, `JOIN`, `UPDATE` or `INTO`.
fn tables_in(sql: &str) -> Vec<String> {
    let words = words(sql);
    let mut out = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let keyword = ["from", "join", "update", "into"]
            .iter()
            .any(|k| word.eq_ignore_ascii_case(k));
        let Some(next) = words.get(at + 1).filter(|_| keyword) else {
            continue;
        };
        if next == "(" || next.eq_ignore_ascii_case("lateral") {
            continue;
        }
        // `schema.table`: the table.
        let table = match words.get(at + 2).map(String::as_str) {
            Some(".") => words.get(at + 3).unwrap_or(next),
            _ => next,
        };
        out.push(table.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::tables_in;

    #[test]
    fn the_tables_of_a_statement() {
        assert_eq!(
            tables_in(
                "SELECT t0.\"id\" FROM \"users_group\" AS \"t0\" \
                 INNER JOIN \"users_membership\" AS \"t1\" ON t1.group_id = t0.id \
                 WHERE EXISTS (SELECT 1 FROM public.\"structures_resto\" r) \
                 AND x IN (SELECT unnest(y) FROM (SELECT 1) AS s)"
            ),
            ["users_group", "users_membership", "structures_resto"]
        );
        assert_eq!(tables_in("UPDATE \"a\"\"b\" SET x = 1"), ["a\"b"]);
        assert_eq!(tables_in("INSERT INTO c (x) VALUES (1)"), ["c"]);
        assert!(tables_in("SELECT 1").is_empty());
    }
}
