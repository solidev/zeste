//! The application's OpenAPI document (every domain in its group, the
//! application's own views and routes after them), one domain's, and
//! [`OpenApi`]: the documents built on the first request that asks.

use std::sync::Arc;

use serde_json::Value;

use super::{Api, Application};
use crate::openapi::Document;

impl Application {
    /// The OpenAPI document of every domain, and of the application's own
    /// routes.
    pub fn openapi(&self) -> Value {
        self.document().build()
    }

    /// The same, before it is written: to add to it.
    pub fn document(&self) -> Document {
        let mut document = Document::new(&self.title, &self.version)
            .with_description(&self.description)
            .with_paging(self.paging)
            .with_throttle(crate::throttle::application_throttles(&self.throttle))
            .with_trailing_slash(self.trailing_slash)
            .with_formats(
                self.plugins
                    .formats
                    .iter()
                    .map(|f| (f.name(), f.content_type()))
                    .collect(),
            );
        for api in &self.apis {
            // A domain's own trailing slash is its own.
            document = api
                .document_in(document, self.nests(api))
                .with_trailing_slash(self.trailing_slash);
        }
        // The application's own views and routes, in a group of its
        // title; a plugin's describe may start its own.
        for view in &self.extra.views {
            document = (view.describe)(document.group("", &self.title));
        }
        for describe in &self.extra.describe {
            document = describe(document.group("", &self.title));
        }
        document
    }

    /// The OpenAPI document of the domain `api` alone, in the
    /// application's settings (its trailing slash, its nested routes).
    pub fn document_of(&self, api: &Api) -> Document {
        api.document_in(
            Document::new("", "").with_trailing_slash(self.slash_of(api)),
            self.nests(api),
        )
    }

    /// The OpenAPI document, whole and cut by domain and by user
    /// ([`Documents`](crate::openapi::Documents)).
    pub fn documents(&self) -> crate::openapi::Documents {
        self.document().documents()
    }
}

/// The application's OpenAPI documents, built when first asked for: a
/// service of every application's state, for what serves them (the
/// `docs` plugin).
#[derive(Clone)]
pub struct OpenApi {
    app: Arc<std::sync::Mutex<Option<Application>>>,
    built: Arc<std::sync::OnceLock<crate::openapi::Documents>>,
}

impl OpenApi {
    pub(super) fn of(app: &Application) -> OpenApi {
        OpenApi {
            app: Arc::new(std::sync::Mutex::new(Some(app.clone()))),
            built: Arc::default(),
        }
    }

    /// The documents, built once.
    pub fn documents(&self) -> &crate::openapi::Documents {
        self.built.get_or_init(|| {
            let app = self.app.lock().ok().and_then(|mut app| app.take());
            match app {
                Some(app) => app.documents(),
                None => Document::new("", "").documents(),
            }
        })
    }
}
