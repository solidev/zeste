//! What `code-size` prints: per crate, the files and functions over their
//! target or ceiling (`limits.rs`), in the `path:line: …` form editors read,
//! then the totals; or every measure, tab-separated (`--tsv`).

use crate::Options;
use crate::allow::Allowed;
use crate::files::{File, Kind};
use crate::limits::{self, Over};

/// The counts summed over the crates reported.
#[derive(Default)]
struct Totals {
    /// Library, sample and example files over their target, then their ceiling.
    files_over: [usize; 2],
    /// Their functions, the same.
    functions_over: [usize; 2],
    /// Test files and test functions over their target.
    tests_over: [usize; 2],
    pub_items: usize,
    undocumented: usize,
}

/// The report, crate by crate (libraries and tools first, then the sample and
/// the examples).
pub fn print(files: &[File], options: &Options, allowed: &[Allowed]) {
    let mut crates: Vec<&str> = files.iter().map(|f| f.krate.as_str()).collect();
    crates.sort_by_key(|c| (c.starts_with("sample") || c.starts_with("examples"), *c));
    crates.dedup();
    let mut totals = Totals::default();
    for krate in crates {
        let files: Vec<&File> = files.iter().filter(|f| f.krate == krate).collect();
        print_crate(krate, &files, options, allowed, &mut totals);
    }
    print_totals(&totals);
}

/// One crate: its size and docs, what is over a threshold, what lacks a doc.
fn print_crate(
    krate: &str,
    files: &[&File],
    options: &Options,
    allowed: &[Allowed],
    totals: &mut Totals,
) {
    let code: Vec<&File> = files
        .iter()
        .copied()
        .filter(|f| f.kind != Kind::Test)
        .collect();
    let pub_items: usize = code.iter().map(|f| f.measured.pub_items).sum();
    let undocumented: usize = code.iter().map(|f| f.measured.undocumented.len()).sum();
    let lines: usize = code.iter().map(|f| f.measured.code).sum();
    totals.pub_items += pub_items;
    totals.undocumented += undocumented;
    println!(
        "{krate}: {} files, {lines} lines of code; pub items documented {} / {pub_items} ({:.1}%)",
        code.len(),
        pub_items - undocumented,
        percent(pub_items - undocumented, pub_items)
    );
    for o in limits::overs(files) {
        count(&o, totals);
        println!("  {}", line(&o, allowed));
    }
    for f in code.iter().filter(|f| !f.measured.inner_doc) {
        println!("  {}: no `//!`", f.path);
    }
    if options.undoc {
        for f in &code {
            for item in &f.measured.undocumented {
                println!("  {}: `{item}` has no doc", f.path);
            }
        }
    }
}

/// Adds one file or function over its target to the totals.
fn count(o: &Over, totals: &mut Totals) {
    let ceiling = o.over_ceiling() as usize;
    match (o.is_test(), o.function.is_some()) {
        (true, function) => totals.tests_over[function as usize] += 1,
        (false, false) => {
            totals.files_over[0] += 1;
            totals.files_over[1] += ceiling;
        }
        (false, true) => {
            totals.functions_over[0] += 1;
            totals.functions_over[1] += ceiling;
        }
    }
}

/// `path:line: function `f` is 93 lines of code (ceiling 80)`, and the
/// allow-list's reason when it names it.
fn line(o: &Over, allowed: &[Allowed]) -> String {
    let (word, limit) = match o.limit.ceiling {
        Some(c) if o.lines > c => ("ceiling", c),
        _ => ("target", o.limit.target),
    };
    let place = match o.function {
        Some(g) => format!("{}:{}: {} is", o.file.path, g.line, o.what()),
        None => format!("{}:", o.file.path),
    };
    let allow = allowed
        .iter()
        .find(|a| a.names(o))
        .map(|a| format!("; allowed: {}", a.reason))
        .unwrap_or_default();
    format!("{place} {} {} ({word} {limit}{allow})", o.lines, o.unit())
}

fn print_totals(totals: &Totals) {
    let documented = totals.pub_items - totals.undocumented;
    let rows = [
        (
            format!("files over {} lines of code (ceiling)", limits::FILE.1),
            totals.files_over[1],
        ),
        (
            format!("files over {} (target)", limits::FILE.0),
            totals.files_over[0],
        ),
        (
            format!("functions over {} (ceiling)", limits::FUNCTION.1),
            totals.functions_over[1],
        ),
        (
            format!("functions over {} (target)", limits::FUNCTION.0),
            totals.functions_over[0],
        ),
        (
            format!("test files over {} (target)", limits::TEST_FILE.0),
            totals.tests_over[0],
        ),
        (
            format!("test functions over {} (target)", limits::TEST_FUNCTION),
            totals.tests_over[1],
        ),
    ];
    for (what, n) in rows {
        println!("{:<41}{n}", format!("{what}:"));
    }
    println!(
        "pub items documented:                    {documented} / {} ({:.1}%)",
        totals.pub_items,
        percent(documented, totals.pub_items)
    );
}

/// One line per file and per function, tab-separated, for a script:
/// `FILE path crate kind code total test inner_doc pub undocumented` and
/// `FN path name line code in_test`.
pub fn tsv(files: &[File]) {
    for f in files {
        let m = &f.measured;
        println!(
            "FILE\t{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}",
            f.path,
            f.krate,
            f.kind,
            m.code,
            m.total,
            m.test,
            m.inner_doc as u8,
            m.pub_items,
            m.undocumented.len()
        );
        for g in &m.functions {
            println!(
                "FN\t{}\t{}\t{}\t{}\t{}",
                f.path, g.name, g.line, g.code, g.in_test as u8
            );
        }
    }
}

/// `part` of `whole`, in percent; 100 of nothing.
fn percent(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        100.0
    } else {
        100.0 * part as f64 / whole as f64
    }
}
