//! The resources of the fleet.

pub mod trains;
pub mod wagons;

/// The API of this domain: its resources, mounted by the application.
pub fn api() -> zeste::api::Api {
    zeste::api::Api::new("fleet")
        .title("The fleet")
        .resource::<trains::TrainResource>()
        .resource::<wagons::WagonResource>()
}
