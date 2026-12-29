//! The pages: each `d2` block replaced by a figure of one image per theme,
//! the drawings it needs asked for (named by a hash of what D2 is given).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::settings::Settings;
use crate::{LAYOUTS, VERSION};

/// A drawing to make: one diagram in one theme.
#[derive(Debug)]
pub(crate) struct Job {
    /// What D2 reads.
    pub(crate) source: String,
    pub(crate) theme: u64,
    pub(crate) layout: String,
    /// Where it was asked for, for an error: the page, the line, the title.
    pub(crate) place: String,
}

/// The book's pages being rewritten: the drawings asked for, the errors.
pub(crate) struct Pages<'a> {
    settings: &'a Settings,
    src_name: &'a str,
    /// By file name in the cache.
    pub(crate) jobs: BTreeMap<String, Job>,
    pub(crate) errors: Vec<String>,
}

impl<'a> Pages<'a> {
    /// Nothing asked for yet; `src_name` names the pages in the errors.
    pub(crate) fn new(settings: &'a Settings, src_name: &'a str) -> Pages<'a> {
        Pages {
            settings,
            src_name,
            jobs: BTreeMap::new(),
            errors: Vec::new(),
        }
    }

    /// Every chapter of the book, its sub-chapters included.
    pub(crate) fn walk(&mut self, items: &mut Value) {
        let Some(items) = items.as_array_mut() else {
            return;
        };
        for item in items {
            let Some(chapter) = item.get_mut("Chapter") else {
                continue;
            };
            if let (Some(content), Some(path)) =
                (chapter["content"].as_str(), chapter["path"].as_str())
            {
                let source = chapter["source_path"].as_str().unwrap_or(path);
                let page = format!("{}/{source}", self.src_name);
                let depth = Path::new(path).components().count().saturating_sub(1);
                let content = self.rewrite(content, &page, depth);
                chapter["content"] = Value::String(content);
            }
            self.walk(&mut chapter["sub_items"]);
        }
    }

    /// The page, its `d2` blocks replaced by their figures. `depth`: how
    /// many folders down the page is (`queries/rows.md` is 1).
    pub(crate) fn rewrite(&mut self, content: &str, page: &str, depth: usize) -> String {
        let mut out = String::with_capacity(content.len());
        let mut lines = content.split_inclusive('\n').enumerate();
        while let Some((number, line)) = lines.next() {
            let trimmed = line.trim_start();
            let indent = &line[..line.len() - trimmed.len()];
            let Some((fence, size)) = ['`', '~']
                .into_iter()
                .map(|c| (c, trimmed.chars().take_while(|&x| x == c).count()))
                .find(|(_, n)| *n >= 3)
            else {
                out.push_str(line);
                continue;
            };
            let info = trimmed[size..].trim();
            let closes = |line: &str| {
                let t = line.trim();
                t.chars().take_while(|&x| x == fence).count() >= size
                    && t.trim_start_matches(fence).is_empty()
            };
            let options = match info.split_once(char::is_whitespace) {
                Some(("d2", options)) => options,
                None if info == "d2" => "",
                _ => {
                    // Another block: copied as it is, to its end.
                    out.push_str(line);
                    for (_, line) in lines.by_ref() {
                        out.push_str(line);
                        if closes(line) {
                            break;
                        }
                    }
                    continue;
                }
            };
            let mut source = String::new();
            let mut closed = false;
            for (_, line) in lines.by_ref() {
                if closes(line) {
                    closed = true;
                    break;
                }
                source.push_str(line.strip_prefix(indent).unwrap_or(line.trim_start()));
            }
            let at = format!("{page}:{}", number + 1);
            if !closed {
                self.errors
                    .push(format!("{at}: the d2 block is not closed"));
                continue;
            }
            match self.figure(&source, options, &at, depth) {
                Ok(figure) => {
                    out.push('\n');
                    for line in figure.lines() {
                        let _ = writeln!(out, "{indent}{line}");
                    }
                    out.push('\n');
                }
                Err(error) => self.errors.push(format!("{at}: {error}")),
            }
        }
        out
    }

    /// The figure of one diagram, its drawings asked for.
    fn figure(
        &mut self,
        source: &str,
        info: &str,
        at: &str,
        depth: usize,
    ) -> Result<String, String> {
        let mut title = None;
        let mut layout = self.settings.layout.clone();
        for (key, value) in options(info)? {
            match key.as_str() {
                "title" => title = Some(value),
                "layout" if LAYOUTS.contains(&value.as_str()) => layout = value,
                "layout" => {
                    return Err(format!(
                        "the layout `{value}` is not one of {}",
                        LAYOUTS.join(", ")
                    ));
                }
                _ => {
                    return Err(format!(
                        "unknown option `{key}`: a d2 block takes `title=\"…\"` and `layout=…`"
                    ));
                }
            }
        }
        let Some(title) = title.filter(|t| !t.trim().is_empty()) else {
            return Err(
                "a diagram has a title, its images' text for those who cannot see \
                 them: ```d2 title=\"…\""
                    .into(),
            );
        };
        // Drawn on the page's own background.
        let source = format!("{}\nstyle.fill: transparent\n", source.trim_end());
        let up = "../".repeat(depth);
        let alt = escape(&title);
        let settings = self.settings;
        let mut figure = format!("<figure class=\"{}\">\n", settings.class);
        for (name, theme) in &settings.themes {
            let file = self.ask(&source, *theme, &layout, format!("{at}, \"{title}\""));
            let src = format!("{up}{}/{file}", settings.output_dir);
            let class = format!("{}{name}", settings.theme_class);
            if settings.link {
                let _ = writeln!(
                    figure,
                    "<a class=\"{class}\" href=\"{src}\"><img src=\"{src}\" alt=\"{alt}\" \
                     loading=\"lazy\"></a>"
                );
            } else {
                let _ = writeln!(
                    figure,
                    "<img class=\"{class}\" src=\"{src}\" alt=\"{alt}\" loading=\"lazy\">"
                );
            }
        }
        let _ = write!(figure, "<figcaption>{alt}</figcaption>\n</figure>");
        Ok(figure)
    }

    /// The file a drawing is kept in, the drawing asked for.
    fn ask(&mut self, source: &str, theme: u64, layout: &str, place: String) -> String {
        let mut hash = Sha256::new();
        for part in [
            VERSION,
            &self.settings.identity,
            layout,
            &theme.to_string(),
            &self.settings.pad.to_string(),
            source,
        ] {
            hash.update(part.as_bytes());
            hash.update([0]);
        }
        let digest = hash.finalize();
        let mut file = String::new();
        for byte in &digest[..12] {
            let _ = write!(file, "{byte:02x}");
        }
        file.push_str(".svg");
        self.jobs.entry(file.clone()).or_insert_with(|| Job {
            source: source.to_owned(),
            theme,
            layout: layout.to_owned(),
            place,
        });
        file
    }
}

/// The options of an info string: `title="A request" layout=elk`.
pub(crate) fn options(info: &str) -> Result<Vec<(String, String)>, String> {
    let mut options = Vec::new();
    let mut rest = info.trim();
    while !rest.is_empty() {
        let Some((key, after)) = rest.split_once('=') else {
            return Err(format!("`{rest}` is not an option: write `key=value`"));
        };
        let key = key.trim().to_owned();
        let (value, after) = if let Some(quoted) = after.strip_prefix('"') {
            let end = quoted
                .find('"')
                .ok_or_else(|| format!("the value of `{key}` has no closing quote"))?;
            (&quoted[..end], &quoted[end + 1..])
        } else {
            let end = after.find(char::is_whitespace).unwrap_or(after.len());
            (&after[..end], &after[end..])
        };
        options.push((key, value.to_owned()));
        rest = after.trim_start();
    }
    Ok(options)
}

/// `text` for an HTML attribute or element.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
