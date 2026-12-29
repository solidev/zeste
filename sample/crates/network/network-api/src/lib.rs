//! The resources of the network.
//!
//! One folder per resource, laid out like a Django application:
//!
//! ```text
//! stations/
//!   serializers.rs    what goes out, what can be written
//!   filters.rs        the filterset and its functions
//!   views.rs          the resource: rules, modes, hooks
//! ```

pub mod granted_lines;
pub mod images;
pub mod keyed;
pub mod lines;
pub mod regions;
pub mod stations;

/// The API of this domain: its resources, mounted by the application.
pub fn api() -> zeste::api::Api {
    zeste::api::Api::new("network")
        .title("The network")
        .resource::<stations::StationResource>()
        .resource::<lines::LineResource>()
        .resource::<granted_lines::GrantedLineResource>()
        .resource::<images::ImageResource>()
        .resource::<regions::RegionResource>()
        .resource::<keyed::NoteResource>()
        .resource::<keyed::ReplyResource>()
        .resource::<keyed::OperatorResource>()
}
