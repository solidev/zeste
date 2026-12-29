//! The jobs of a test: [`JobsTest`], `t.jobs().run_all().await`.

use zeste::testing::Test;

use crate::{Jobs, Outcome};

/// What a test does with the application's jobs: `t.jobs()`, in scope in
/// a `#[zeste::test]` (elsewhere, `use zeste::jobs::JobsTest`).
pub trait JobsTest {
    /// The application's jobs, run in the test: `t.jobs().run_all().await`.
    ///
    /// # Panics
    ///
    /// When the application has no `zeste::jobs::Jobs`.
    fn jobs(&self) -> TestJobs<'_>;
}

impl JobsTest for Test {
    #[track_caller]
    #[allow(clippy::expect_used, reason = "a test's failure, said in words")]
    fn jobs(&self) -> TestJobs<'_> {
        let jobs = self
            .state()
            .services
            .get::<Jobs>()
            .cloned()
            .expect("the application has no jobs (zeste::jobs::Jobs)");
        TestJobs { test: self, jobs }
    }
}

/// The jobs of a test ([`JobsTest::jobs`]).
pub struct TestJobs<'t> {
    test: &'t Test,
    jobs: Jobs,
}

impl TestJobs<'_> {
    /// Runs every run due, in the test, one after the other (those they
    /// queue too); what each came to.
    #[track_caller]
    pub fn run_all(&self) -> impl Future<Output = Vec<(String, Outcome)>> + '_ {
        let caller = std::panic::Location::caller();
        async move {
            self.jobs
                .run_pending(&self.test.db, &self.test.state().services)
                .await
                .unwrap_or_else(|error| panic!("the jobs ({caller}): {error}"))
        }
    }

    /// The jobs themselves: to queue one (`.queue(&t.db, job)`).
    pub fn jobs(&self) -> &Jobs {
        &self.jobs
    }
}
