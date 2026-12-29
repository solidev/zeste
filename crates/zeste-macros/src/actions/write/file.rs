//! What an action reads and answers besides JSON: a file
//! (`Result<Download, ApiError>`), told by its return type, checked
//! against its attribute (`cached`, `sse`, `file = "…"`); a body read as
//! it comes (`Uploads`, with its `parts(..)`); the id a stream resumes
//! from (`LastEventId`, an `sse` action's); and what its entry says of
//! them (`Transfer`).

use proc_macro2::{TokenStream, TokenTree};
use quote::quote;
use syn::{Error, Result};

use super::Action;
use crate::actions::ActionArgs;

/// Does the action answer a file: `T` of its `Result<T, …>` is
/// `Download` (`zeste::api::Download`, any path to it)?
pub(super) fn answers_a_file(answer: Option<&syn::Type>) -> bool {
    let Some(syn::Type::Path(path)) = answer else {
        return false;
    };
    path.path
        .segments
        .last()
        .is_some_and(|last| last.ident == "Download" && last.arguments.is_none())
}

/// What a file action's attribute may not say, and `file = "…"` on an
/// action that answers no file.
pub(super) fn checked(
    args: &ActionArgs,
    file: bool,
    name: &str,
    span: proc_macro2::Span,
) -> Result<()> {
    if !file {
        return match &args.file {
            Some(lit) => Err(Error::new(
                lit.span(),
                format!(
                    "`file = \"…\"` is the type of the file an action answers: the action \
                     `{name}` answers no file, its return type is not `Result<Download, ApiError>`"
                ),
            )),
            None => Ok(()),
        };
    }
    if args.cached {
        return Err(Error::new(
            span,
            "an action that answers a file is not cached by zeste: its `ETag` and `304` are \
             the storage's; remove `cached`",
        ));
    }
    if args.sse {
        return Err(Error::new(
            span,
            "an action that answers a file (`Download`) does not send events: remove `sse`",
        ));
    }
    Ok(())
}

/// Does `block` name `Download::stored`? Then the application must have
/// a storage, which `zeste check` asks.
pub(super) fn names_stored(block: &syn::Block) -> bool {
    fn found(tokens: TokenStream) -> bool {
        let tokens: Vec<TokenTree> = tokens.into_iter().collect();
        tokens.iter().enumerate().any(|(i, token)| match token {
            TokenTree::Group(group) => found(group.stream()),
            TokenTree::Ident(ident) if ident == "Download" => {
                let colons = |at: usize| {
                    matches!(tokens.get(at), Some(TokenTree::Punct(p)) if p.as_char() == ':')
                };
                colons(i + 1)
                    && colons(i + 2)
                    && matches!(tokens.get(i + 3), Some(TokenTree::Ident(n)) if n == "stored")
            }
            _ => false,
        })
    }
    found(quote!(#block))
}

impl Action<'_> {
    /// What its entry says of what it reads and answers besides JSON.
    pub(super) fn transfer(&self) -> TokenStream {
        let api = quote!(::zeste::api);
        let file = match self.file {
            false => quote!(::core::option::Option::None),
            true => {
                let media_type = match &self.args.file {
                    Some(lit) => quote!(::core::option::Option::Some(#lit)),
                    None => quote!(::core::option::Option::None),
                };
                let stored = self.stored;
                quote!(::core::option::Option::Some(#api::FileAnswer {
                    media_type: #media_type,
                    stored: #stored,
                }))
            }
        };
        let body_limit = crate::body_limit::tokens(self.args.body_limit);
        let uploads = match &self.args.parts {
            Some((parts, _)) => {
                let parts = crate::actions::parts::tokens(parts);
                quote!(::core::option::Option::Some(#parts))
            }
            None => quote!(::core::option::Option::None),
        };
        quote!(#api::Transfer {
            file: #file,
            body_limit: #body_limit,
            uploads: #uploads,
        })
    }

    /// A `LastEventId` argument is an `sse` action's: what a browser's
    /// `EventSource` sends when it connects again to a stream.
    pub(super) fn last_event_id_checked(&self, params: &super::Params) -> Result<()> {
        match params.last_event_id {
            Some(span) if !self.args.sse => Err(Error::new(
                span,
                format!(
                    "`LastEventId` is the id a browser's `EventSource` sends when it connects \
                     again to a stream: the action `{}` sends none, mark it `#[action(GET, sse)]`",
                    self.name
                ),
            )),
            _ => Ok(()),
        }
    }

    /// An `Uploads` argument and `parts(..)` go together, on a method
    /// that has a body.
    pub(super) fn uploads_checked(&self, params: &super::Params) -> Result<()> {
        let name = &self.name;
        match (params.uploads, &self.args.parts) {
            (Some(_), None) => Err(Error::new(
                self.span,
                format!(
                    "the action `{name}` reads `Uploads`: say its parts, \
                     `parts(scans = \"files\", note = \"text\")`, or `parts(*)` for any, \
                     which the OpenAPI document describes"
                ),
            )),
            (None, Some((_, span))) => Err(Error::new(
                *span,
                format!(
                    "`parts(..)` are the parts an action reads with `Uploads`: the action \
                     `{name}` has no argument `uploads: Uploads`"
                ),
            )),
            (Some(span), Some(_))
                if matches!(self.args.method.to_string().as_str(), "GET" | "DELETE") =>
            {
                Err(Error::new(
                    span,
                    format!(
                        "an action that reads `Uploads` is a POST, a PUT or a PATCH: a {} has no body",
                        self.args.method
                    ),
                ))
            }
            _ => Ok(()),
        }
    }

    /// The type the document says of its file: its `file = "…"`, else
    /// `application/octet-stream`.
    pub(super) fn documented_type(&self) -> String {
        self.args
            .file
            .as_ref()
            .map_or_else(|| "application/octet-stream".to_owned(), syn::LitStr::value)
    }
}
