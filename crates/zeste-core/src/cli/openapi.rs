//! `openapi`: the application's OpenAPI document, or one domain's
//! (`--domain`), written as `zeste_api` builds it, to the standard output
//! or `--out FILE`.

use zeste_api::serde_json::{self, Value};

use super::{Cli, Options, Result};

impl Cli {
    /// `openapi [--domain NAME] [--out FILE]`.
    pub(super) fn openapi(&self, mut options: Options) -> Result {
        options.no_database()?;
        let out = options.take("--out");
        let domain = options.take("--domain");
        options.nothing_else()?;
        let document = match domain {
            None => self.app.openapi(),
            Some(domain) => self.domain_document(&domain)?,
        };
        let document = serde_json::to_string_pretty(&document)?;
        match out {
            Some(path) => std::fs::write(&path, document + "\n")
                .map_err(|error| format!("{path}: {error}"))?,
            None => println!("{document}"),
        }
        Ok(())
    }

    /// The document of `domain`'s paths, or an error that names the
    /// domains.
    fn domain_document(&self, domain: &str) -> Result<Value> {
        let documents = self.app.documents();
        let document = documents.domain(domain).ok_or_else(|| {
            let names: Vec<&str> = documents.domains().iter().map(|(name, _)| *name).collect();
            format!(
                "`{domain}` is no domain of the application: {}",
                names.join(", ")
            )
        })?;
        Ok(document)
    }
}
