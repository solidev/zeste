//! `zeste messages`'s arguments: `-p CRATE` (repeated), or `--library
//! CRATE --lang CODE`.

use zeste::api::CommandError;

/// What the command is asked.
pub struct Args {
    /// The crates `-p NAME` (or `--package NAME`) name.
    pub crates: Vec<String>,
    /// `--library CRATE --lang CODE`: a library's translation by the
    /// application.
    pub library: Option<(String, String)>,
    /// `--check`: write nothing, say what is not the code's texts.
    pub check: bool,
}

impl Args {
    /// The arguments read; a misuse said.
    pub fn parse(args: &[String]) -> Result<Args, CommandError> {
        let (mut crates, mut library, mut lang, mut check) = (Vec::new(), None, None, false);
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mut value = |what: &str| {
                args.next()
                    .cloned()
                    .ok_or_else(|| CommandError::from(format!("messages: {arg} takes {what}")))
            };
            match arg.as_str() {
                "-p" | "--package" => crates.push(value("a crate's name")?),
                "--library" => library = Some(value("a library's crate")?),
                "--lang" => lang = Some(value("a language's code")?),
                "--check" => check = true,
                other => return Err(format!("messages: unknown argument `{other}`").into()),
            }
        }
        let library = match (library, lang) {
            (Some(library), Some(lang)) => Some((library, lang)),
            (None, None) => None,
            _ => return Err("messages: --library CRATE goes with --lang CODE".into()),
        };
        Ok(Args {
            crates,
            library,
            check,
        })
    }
}
