//! What a page answers: [`Html`], or a [`PageError`] its site turns into
//! its 404 or 500 page.

use std::fmt;

use zeste::api::{Answer, ApiError};

/// A page's answer: HTML (`text/html; charset=utf-8`), its status and
/// headers; or a redirection.
#[derive(Debug, Clone)]
pub struct Html {
    pub(super) status: u16,
    pub(super) headers: Vec<(String, String)>,
    pub(super) body: String,
}

impl Html {
    /// `template` rendered: an askama template (askama writes `Display`
    /// for it), a string, any `Display`. A template that fails to render
    /// is an internal error (the 500 page).
    pub fn of(template: impl fmt::Display) -> Result<Html, PageError> {
        use fmt::Write as _;
        let mut body = String::new();
        write!(body, "{template}")
            .map_err(|_| PageError::Internal("a template failed to render".to_owned()))?;
        Ok(Html {
            status: 200,
            headers: Vec::new(),
            body,
        })
    }

    /// A redirection to `url` (302: for now).
    pub fn redirect(url: &str) -> Html {
        Html::moved(302, url)
    }

    /// A permanent redirection to `url` (301: an old address).
    pub fn redirect_permanent(url: &str) -> Html {
        Html::moved(301, url)
    }

    fn moved(status: u16, url: &str) -> Html {
        Html {
            status,
            headers: vec![("location".to_owned(), url.to_owned())],
            body: String::new(),
        }
    }

    /// The same page with another status (a form's errors: 422).
    pub fn status(mut self, status: u16) -> Html {
        self.status = status;
        self
    }

    /// The same page with a header (`cache-control`), names in lower case.
    pub fn header(mut self, name: &str, value: impl Into<String>) -> Html {
        self.headers.push((name.to_ascii_lowercase(), value.into()));
        self
    }

    /// The HTML, as it is sent.
    pub fn body(&self) -> &str {
        &self.body
    }

    pub(super) fn into_answer(self) -> Answer {
        let mut answer = Answer::new(self.status);
        answer.set_header("content-type", "text/html; charset=utf-8");
        for (name, value) in self.headers {
            answer.set_header(&name, value);
        }
        answer.body = self.body.into_bytes();
        answer
    }
}

/// Why a page is not answered: its site answers its page for the status
/// ([`Pages::status_page`](super::Pages::status_page), the 404 page), else
/// its error page ([`Pages::error`](super::Pages::error)), else a bare
/// page; or the API's JSON error to a client that asks for JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageError {
    /// What the page shows does not exist: the 404 page.
    NotFound,
    /// A status of its own (403, 410): its page, the error page, or a
    /// bare one.
    Status(u16),
    /// A failure: logged, the 500 page.
    Internal(String),
}

impl PageError {
    /// Its HTTP status: 404, its own, 500.
    pub fn status(&self) -> u16 {
        match self {
            PageError::NotFound => 404,
            PageError::Status(status) => *status,
            PageError::Internal(_) => 500,
        }
    }
}

impl fmt::Display for PageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PageError::NotFound => f.write_str("not found"),
            PageError::Status(status) => write!(f, "status {status}"),
            PageError::Internal(why) => f.write_str(why),
        }
    }
}

/// An API's error in a page: a 404 is the 404 page, a refusal its status,
/// anything else a failure.
impl From<ApiError> for PageError {
    fn from(error: ApiError) -> PageError {
        match error {
            ApiError::NotFound => PageError::NotFound,
            ApiError::Internal(why) => PageError::Internal(why),
            other if other.status() < 500 => PageError::Status(other.status()),
            other => PageError::Internal(other.to_string()),
        }
    }
}

impl From<zeste::db::Error> for PageError {
    fn from(error: zeste::db::Error) -> PageError {
        PageError::Internal(error.to_string())
    }
}
