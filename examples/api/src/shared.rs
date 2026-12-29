//! Fields several filtersets have, written once.

// ANCHOR: open-group
zeste::field_group! {
    at_station {
        /// Those of the stations of this city.
        #[filter(path = Root::station().city())]
        pub city: Option<String>,
    }
}
// ANCHOR_END: open-group
