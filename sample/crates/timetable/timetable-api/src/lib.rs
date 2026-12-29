//! The resources of the timetable, its dashboard and its signals.

pub mod dashboard;
pub mod journeys;
pub mod signals;

/// The API of this domain: its resources, its view and its endpoint,
/// mounted by the application.
pub fn api() -> zeste::api::Api {
    zeste::api::Api::new("timetable")
        .title("The timetable")
        .resource::<journeys::JourneyResource>()
        .view::<dashboard::Dashboard>()
        .endpoint(signals::departed)
}
