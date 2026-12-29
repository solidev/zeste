//! The thresholds (book/src/contributing.md), and what is over them: each
//! file and function measured against its target and its ceiling. The
//! report lists both; the check fails on a ceiling.

use crate::files::{File, Kind};
use crate::measure::Function;

/// A library file (or the sample's, an example's): the target, then the ceiling.
pub const FILE: (usize, usize) = (250, 500);
/// A function: the target, then the ceiling.
pub const FUNCTION: (usize, usize) = (50, 80);
/// The ceiling of a function that writes one `quote!` block: its body ends
/// with the `quote!`, and has at most [`QUOTE_OTHERS`] lines outside it.
pub const QUOTE_FUNCTION: usize = 150;
/// The lines a "single `quote!`" function may have besides its `quote!`.
pub const QUOTE_OTHERS: usize = 20;
/// A test file (integration tests, `foo/tests.rs`): the target, the ceiling.
pub const TEST_FILE: (usize, usize) = (600, 1_000);
/// A test function: a target only. A test reads as one scenario, top to
/// bottom; its file's ceiling bounds it.
pub const TEST_FUNCTION: usize = 150;

/// What a measure is held to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limit {
    /// Over it, the report lists it: to review when next touched.
    pub target: usize,
    /// Over it, `make lint` fails, unless the allow-list says why not.
    pub ceiling: Option<usize>,
}

/// A file or a function over its target.
pub struct Over<'a> {
    /// The file it is in.
    pub file: &'a File,
    /// The function, or `None` for the file itself.
    pub function: Option<&'a Function>,
    /// Its lines of code (a test file's: code and unit tests).
    pub lines: usize,
    /// What it is held to.
    pub limit: Limit,
}

impl Over<'_> {
    /// It is over its ceiling, not only its target.
    pub fn over_ceiling(&self) -> bool {
        self.limit.ceiling.is_some_and(|c| self.lines > c)
    }

    /// The line to point at: the function's, or the file's first.
    pub fn line(&self) -> usize {
        self.function.map_or(1, |g| g.line)
    }

    /// What it is, for a message: `` function `name` `` or `file`.
    pub fn what(&self) -> String {
        match self.function {
            Some(g) if self.is_test() => format!("test function `{}`", g.name),
            Some(g) => format!("function `{}`", g.name),
            None => "file".into(),
        }
    }

    /// What its lines are: a test file's hold its unit tests too.
    pub fn unit(&self) -> &'static str {
        if self.is_test() && self.function.is_none() {
            "lines of tests"
        } else {
            "lines of code"
        }
    }

    /// It is a test, or in a test.
    pub fn is_test(&self) -> bool {
        self.file.kind == Kind::Test || self.function.is_some_and(|g| g.in_test)
    }
}

/// A file's lines and limit: a test file counts its unit tests too.
pub fn file(f: &File) -> (usize, Limit) {
    let m = &f.measured;
    match f.kind {
        Kind::Test => (m.code + m.test, limit(TEST_FILE)),
        Kind::Library | Kind::Sample => (m.code, limit(FILE)),
    }
}

/// A function's limit: a test's has no ceiling; one that writes a single
/// `quote!` block may be longer.
pub fn function(f: &File, g: &Function) -> Limit {
    if f.kind == Kind::Test || g.in_test {
        Limit {
            target: TEST_FUNCTION,
            ceiling: None,
        }
    } else if g.in_quote > 0 && g.code - g.in_quote <= QUOTE_OTHERS {
        Limit {
            target: FUNCTION.0,
            ceiling: Some(QUOTE_FUNCTION),
        }
    } else {
        limit(FUNCTION)
    }
}

fn limit((target, ceiling): (usize, usize)) -> Limit {
    Limit {
        target,
        ceiling: Some(ceiling),
    }
}

/// Every file and function of `files` over its target, files first, each
/// group by lines, longest first.
pub fn overs<'a>(files: &[&'a File]) -> Vec<Over<'a>> {
    let mut found: Vec<Over> = files
        .iter()
        .filter_map(|f| {
            let (lines, limit) = file(f);
            (lines > limit.target).then_some(Over {
                file: f,
                function: None,
                lines,
                limit,
            })
        })
        .collect();
    found.sort_by_key(|o| std::cmp::Reverse(o.lines));
    let mut functions: Vec<Over> = files
        .iter()
        .flat_map(|f| f.measured.functions.iter().map(move |g| (*f, g)))
        .filter_map(|(f, g)| {
            let limit = function(f, g);
            (g.code > limit.target).then_some(Over {
                file: f,
                function: Some(g),
                lines: g.code,
                limit,
            })
        })
        .collect();
    functions.sort_by_key(|o| std::cmp::Reverse(o.lines));
    found.extend(functions);
    found
}

#[cfg(test)]
mod tests;
