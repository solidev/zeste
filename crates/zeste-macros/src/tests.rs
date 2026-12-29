//! What the macros say when they refuse: a mistake in an attribute must be
//! answered by a sentence that tells what to write, at the place it is
//! written. Each case here is such a mistake with the message it gets.
//!
//! One module per derive; `refused` and `says` read a refusal's message.

mod actions;
mod columns;
mod dates;
mod field_groups;
mod filterset;
mod input;
mod model;
mod resource;
mod serializer;

/// The message of the error a macro gives.
fn refused(result: syn::Result<proc_macro2::TokenStream>) -> String {
    match result {
        Err(error) => error.to_string(),
        Ok(tokens) => panic!("expected a refusal, got:\n{tokens}"),
    }
}

#[track_caller]
fn says(result: syn::Result<proc_macro2::TokenStream>, expected: &str) {
    let message = refused(result);
    assert!(
        message.contains(expected),
        "expected a message with {expected:?}, got {message:?}"
    );
}
