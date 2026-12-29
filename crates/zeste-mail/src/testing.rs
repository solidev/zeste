//! The mail of a test: the outbox the plugin's `on_test` hook gives a
//! test's state, and [`MailTest`], what a test reads of it (Django's
//! `mail.outbox`).

use super::Memory;

/// The memory a test's mailer sends to (a service of the test's state).
#[derive(Clone)]
#[cfg_attr(
    not(feature = "testing"),
    allow(dead_code, reason = "read by MailTest")
)]
pub(crate) struct Outbox(pub(crate) Memory);

/// What a test reads of the mail: `t.mail()`, in scope in a
/// `#[zeste::test]` (elsewhere, `use zeste::mail::MailTest`).
#[cfg(feature = "testing")]
pub trait MailTest {
    /// The messages the application sent, in order: in a test, its mailer
    /// sends to memory rather than the console (the default) or the memory
    /// it was given.
    ///
    /// # Panics
    ///
    /// When the application has no mailer (the `mail` plugin), or one that
    /// sends through SMTP or Mailgun.
    fn mail(&self) -> Vec<super::Message>;

    /// Forgets the messages sent so far.
    fn clear_mail(&self);
}

#[cfg(feature = "testing")]
impl MailTest for zeste::testing::Test {
    #[track_caller]
    #[allow(clippy::expect_used, reason = "a test's failure, said in words")]
    fn mail(&self) -> Vec<super::Message> {
        self.state()
            .services
            .get::<Outbox>()
            .expect(
                "the application has no mailer (zeste::mail::Mailer), or one that sends through \
                 SMTP or Mailgun: t.mail() reads what the console or a memory would send",
            )
            .0
            .outbox()
    }

    fn clear_mail(&self) {
        if let Some(outbox) = self.state().services.get::<Outbox>() {
            outbox.0.clear();
        }
    }
}
