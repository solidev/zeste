//! [`VisitsTest`]: what a test reads of the plugin, a trait on zeste's
//! `Test`.

use std::sync::atomic::Ordering;

use crate::plugin::Count;

// ANCHOR: testing
/// What a test reads of the visits: `t.visits()` (with `use
/// zeste_plugin_example::VisitsTest`).
pub trait VisitsTest {
    /// How many calls the test's requests had kept.
    fn visits(&self) -> u64;
}

impl VisitsTest for zeste::testing::Test {
    fn visits(&self) -> u64 {
        self.state()
            .services
            .get::<Count>()
            .map_or(0, |count| count.0.load(Ordering::Relaxed))
    }
}
// ANCHOR_END: testing
