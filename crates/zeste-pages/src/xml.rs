//! XML a site answers: an RSS feed ([`Feed`]), a sitemap ([`Sitemap`],
//! each URL with its other languages) and a sitemap index
//! ([`SitemapIndex`], for a site of more than 50,000 URLs). Each writes
//! its XML, its texts escaped; a page answers it with [`Html::xml`].

use std::fmt::Write as _;

use jiff::Timestamp;

use super::html::Html;

/// The most URLs one sitemap holds (the protocol's limit).
pub const SITEMAP_URLS: usize = 50_000;

/// `text` as XML holds it: `&`, `<`, `>`, `"`, `'` escaped.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

impl Html {
    /// XML: `application/xml; charset=utf-8` (a sitemap); `.header(
    /// "content-type", "application/rss+xml")` for a feed.
    pub fn xml(text: impl std::fmt::Display) -> Html {
        Html {
            status: 200,
            headers: vec![(
                "content-type".to_owned(),
                "application/xml; charset=utf-8".to_owned(),
            )],
            body: text.to_string(),
        }
    }
}

/// An item of a [`Feed`].
#[derive(Debug, Clone)]
pub struct Item {
    /// Its title.
    pub title: String,
    /// Its page's URL (absolute).
    pub link: String,
    /// Its summary, as text (escaped when written).
    pub description: String,
    /// When it was published.
    pub published: Timestamp,
}

/// An RSS 2.0 feed: its channel, its items (the newest first).
#[derive(Debug, Clone)]
pub struct Feed {
    title: String,
    link: String,
    description: String,
    language: Option<String>,
    items: Vec<Item>,
}

impl Feed {
    /// A channel: its title, its site's URL, its description.
    pub fn new(title: &str, link: &str, description: &str) -> Feed {
        Feed {
            title: title.to_owned(),
            link: link.to_owned(),
            description: description.to_owned(),
            language: None,
            items: Vec::new(),
        }
    }

    /// Its language's code (`fr`).
    pub fn language(mut self, code: &str) -> Feed {
        self.language = Some(code.to_owned());
        self
    }

    /// An item.
    pub fn item(mut self, item: Item) -> Feed {
        self.items.push(item);
        self
    }

    /// The feed's answer: `application/rss+xml`.
    pub fn html(&self) -> Html {
        Html::xml(self.to_xml()).header("content-type", "application/rss+xml; charset=utf-8")
    }

    /// Its XML.
    pub fn to_xml(&self) -> String {
        let mut out =
            String::from(r#"<?xml version="1.0" encoding="UTF-8"?><rss version="2.0"><channel>"#);
        let _ = write!(
            out,
            "<title>{}</title><link>{}</link><description>{}</description>",
            escape(&self.title),
            escape(&self.link),
            escape(&self.description)
        );
        if let Some(language) = &self.language {
            let _ = write!(out, "<language>{}</language>", escape(language));
        }
        for item in &self.items {
            let _ = write!(
                out,
                "<item><title>{}</title><link>{}</link><guid>{}</guid><description>{}</description><pubDate>{}</pubDate></item>",
                escape(&item.title),
                escape(&item.link),
                escape(&item.link),
                escape(&item.description),
                item.published.strftime("%a, %-d %b %Y %H:%M:%S +0000")
            );
        }
        out.push_str("</channel></rss>");
        out
    }
}

/// A URL of a [`Sitemap`]: where it is, when it changed, the same page in
/// the other languages.
#[derive(Debug, Clone, Default)]
pub struct SitemapUrl {
    /// Its URL (absolute).
    pub loc: String,
    /// When it last changed.
    pub modified: Option<Timestamp>,
    /// `(code, URL)` of each language's page (`PageCall::alternates`).
    pub alternates: Vec<(String, String)>,
}

/// A sitemap: at most [`SITEMAP_URLS`] URLs, with their languages
/// (`xhtml:link rel="alternate" hreflang`).
#[derive(Debug, Clone, Default)]
pub struct Sitemap {
    urls: Vec<SitemapUrl>,
}

impl Sitemap {
    /// No URL yet.
    pub fn new() -> Sitemap {
        Sitemap::default()
    }

    /// A URL.
    pub fn url(mut self, url: SitemapUrl) -> Sitemap {
        self.urls.push(url);
        self
    }

    /// Its XML.
    pub fn to_xml(&self) -> String {
        let mut out = String::from(
            r#"<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">"#,
        );
        for url in self.urls.iter().take(SITEMAP_URLS) {
            let _ = write!(out, "<url><loc>{}</loc>", escape(&url.loc));
            if let Some(modified) = url.modified {
                let _ = write!(out, "<lastmod>{}</lastmod>", modified.strftime("%Y-%m-%d"));
            }
            for (code, href) in &url.alternates {
                let _ = write!(
                    out,
                    r#"<xhtml:link rel="alternate" hreflang="{}" href="{}"/>"#,
                    escape(code),
                    escape(href)
                );
            }
            out.push_str("</url>");
        }
        out.push_str("</urlset>");
        out
    }

    /// The sitemap's answer.
    pub fn html(&self) -> Html {
        Html::xml(self.to_xml())
    }
}

/// A sitemap index: the sitemaps of a site too large for one.
#[derive(Debug, Clone, Default)]
pub struct SitemapIndex {
    maps: Vec<(String, Option<Timestamp>)>,
}

impl SitemapIndex {
    /// No sitemap yet.
    pub fn new() -> SitemapIndex {
        SitemapIndex::default()
    }

    /// A sitemap's URL (absolute), and when it last changed.
    pub fn sitemap(mut self, loc: &str, modified: Option<Timestamp>) -> SitemapIndex {
        self.maps.push((loc.to_owned(), modified));
        self
    }

    /// How many sitemaps `count` URLs make: what pages `1..=n` of a
    /// sitemap split by [`SITEMAP_URLS`] are.
    pub fn parts(count: usize) -> usize {
        count.div_ceil(SITEMAP_URLS).max(1)
    }

    /// Its XML.
    pub fn to_xml(&self) -> String {
        let mut out = String::from(
            r#"<?xml version="1.0" encoding="UTF-8"?><sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">"#,
        );
        for (loc, modified) in &self.maps {
            let _ = write!(out, "<sitemap><loc>{}</loc>", escape(loc));
            if let Some(modified) = modified {
                let _ = write!(out, "<lastmod>{}</lastmod>", modified.strftime("%Y-%m-%d"));
            }
            out.push_str("</sitemap>");
        }
        out.push_str("</sitemapindex>");
        out
    }

    /// The index's answer.
    pub fn html(&self) -> Html {
        Html::xml(self.to_xml())
    }
}
