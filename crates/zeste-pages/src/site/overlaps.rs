//! Two pages that hide each other only partly: `a/{x}` and `{y}/b` both
//! match `/a/b`, and neither is the more specific everywhere. The most
//! specific wins there (`a/{x}`, its first fixed part comes first), which
//! is a choice `zeste check` says, not a mistake it refuses: the second
//! page may never be meant for `/a/b`.

use super::super::lang::SiteLanguage;
use super::super::routing::{canonical, parts, segment_name, specificity};
use super::Pages;

impl<L: SiteLanguage> Pages<L> {
    /// What `zeste check` warns of: each pair of pages of one method whose
    /// paths meet without one being the more specific on every part.
    pub(super) fn overlap_warnings(&self) -> Vec<String> {
        let patterns = self.patterns();
        let mut out = Vec::new();
        for (at, (name, post, a)) in patterns.iter().enumerate() {
            for (other, other_post, b) in &patterns[at + 1..] {
                if name == other || post != other_post {
                    continue;
                }
                if let Some(warning) = self.partly(name, a, other, b) {
                    out.push(warning);
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// Every page's full path in each language: its name, its method.
    fn patterns(&self) -> Vec<(&'static str, bool, String)> {
        let mut out = Vec::new();
        for page in &self.pages {
            for (at, written) in page.paths.iter().enumerate() {
                if let Some(written) = written {
                    out.push((page.name, page.post, self.full(at, written)));
                }
            }
        }
        out
    }

    /// The warning of `a` and `b` when they meet partly: the URL they
    /// meet at, the page answered there.
    fn partly(&self, name: &str, a: &str, other: &str, b: &str) -> Option<String> {
        let meeting = meeting(a, b)?;
        let (first, second) = match specificity(a) >= specificity(b) {
            true => (name, other),
            false => (other, name),
        };
        Some(format!(
            "the pages `{name}` (`{}`) and `{other}` (`{}`) both match `{}`: `{first}` is \
             answered there, never `{second}`; give one a fixed part the other has not, if \
             that is not meant",
            canonical(&parts(a), self.slash),
            canonical(&parts(b), self.slash),
            canonical(&parts(&meeting), self.slash),
        ))
    }
}

/// The pattern of the URLs `a` and `b` both match, when each has a fixed
/// part where the other has a segment (neither more specific everywhere):
/// at each part, the fixed one, else `a`'s segment. `None` when they never
/// meet, or one is the more specific on every part.
fn meeting(a: &str, b: &str) -> Option<String> {
    let (a, b) = (parts(a), parts(b));
    if a.len() != b.len() {
        return None;
    }
    let (mut a_fixed, mut b_fixed) = (false, false);
    let mut out = Vec::new();
    for (x, y) in a.iter().zip(&b) {
        match (segment_name(x), segment_name(y)) {
            (None, None) if x != y => return None,
            (None, Some(_)) => a_fixed = true,
            (Some(_), None) => b_fixed = true,
            _ => {}
        }
        out.push(if segment_name(x).is_none() { *x } else { *y });
    }
    (a_fixed && b_fixed).then(|| out.join("/"))
}

#[cfg(test)]
mod tests {
    use super::meeting;

    #[test]
    fn two_paths_meet_partly() {
        assert_eq!(meeting("a/{x}", "{y}/b").as_deref(), Some("a/b"));
        assert_eq!(
            meeting("{x}/b/{z}", "a/{y}/{w}").as_deref(),
            Some("a/b/{w}")
        );
        // One more specific everywhere: the usual case, nothing said.
        assert_eq!(meeting("pain/nouveau", "pain/{slug}"), None);
        // Never the same URL.
        assert_eq!(meeting("a/{x}", "b/{y}"), None);
        assert_eq!(meeting("a/{x}", "{y}"), None);
    }
}
