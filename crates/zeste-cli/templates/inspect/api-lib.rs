//! {domain}: the resources, written by `zeste inspect`: every column of
//! every model, read and written by {who}.

{modules}
/// The API of this domain: its resources, mounted by the application.
pub fn api() -> zeste::api::Api {{
    zeste::api::Api::new({domain:?}){resources}
}}
