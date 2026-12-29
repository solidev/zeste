//! `zeste-add-pages`: what `zeste add pages DOMAIN MODEL` runs (the `zeste`
//! tool runs `zeste-add-pages` found on the `PATH`, cargo's way): a page
//! set of a model, its list, its pages, its forms, and their templates, in
//! its domain's pages crate. Written with `zeste-cli` as a library.

mod add;
mod templates;

use std::process::ExitCode;

use clap::Parser;
use zeste_cli::RuleArg;
use zeste_cli::project::Project;

// ANCHOR: main
/// A page set for a model: its list, its pages, its forms, and their
/// templates, in its domain's pages crate.
#[derive(Parser)]
#[command(name = "zeste add pages", version)]
struct Args {
    /// The domain whose pages crate gets the set.
    domain: String,
    /// The model the pages show.
    model: String,
    /// Who reads its list and its pages (the staff writes them).
    #[arg(long, value_enum, default_value = "anyone")]
    rule: RuleArg,
    /// Its path (by default the model's name, in the plural).
    #[arg(long)]
    path: Option<String>,
    /// The domain whose models crate has the model, when it is not found
    /// or found twice.
    #[arg(long)]
    models: Option<String>,
    /// Without the comments that recall the syntax.
    #[arg(long)]
    bare: bool,
}

fn main() -> ExitCode {
    let args = Args::parse();
    let outcome = Project::find().and_then(|project| {
        add::pages(
            &project,
            &args.domain,
            &args.model,
            args.rule,
            args.path.as_deref(),
            args.models.as_deref(),
            args.bare,
        )
    });
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
// ANCHOR_END: main
