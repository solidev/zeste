//! What the code of `tr!`, `#[derive(Translate)]` and a choice's
//! `label_in` calls (`::zeste::query::translate::tr`): not for the
//! application's code. Here, below every crate that translates (zeste's
//! own `zeste-api` among them), so that their code can name it.

use super::HasLanguage;

/// The place of the language `lang` says, in the workspace's
/// `languages`: what an application's catalogue is matched on.
pub fn index<T: HasLanguage + ?Sized>(lang: &T) -> usize {
    lang.language_index()
}

/// The code of the language `lang` says (`fr`): what a library's
/// catalogue is matched on.
pub fn code<T: HasLanguage + ?Sized>(lang: &T) -> &'static str {
    lang.language_code()
}

/// The application's translations the language `lang` says comes with.
pub fn translations<T: HasLanguage + ?Sized>(
    lang: &T,
) -> Option<&'static super::library::Libraries> {
    lang.translations()
}

/// A plural's count, as gettext's rules read it: an integer's size.
#[diagnostic::on_unimplemented(
    message = "a plural's count is an integer, and `{Self}` is not one",
    label = "not an integer"
)]
pub trait Count {
    /// The count, without its sign.
    fn count(&self) -> u64;
}

macro_rules! counts {
    ($($t:ty),*) => {$(
        impl Count for $t {
            fn count(&self) -> u64 {
                u64::try_from(self.unsigned_abs()).unwrap_or(u64::MAX)
            }
        }
    )*};
}

macro_rules! counts_unsigned {
    ($($t:ty),*) => {$(
        impl Count for $t {
            fn count(&self) -> u64 {
                u64::try_from(*self).unwrap_or(u64::MAX)
            }
        }
    )*};
}

counts!(i8, i16, i32, i64, i128, isize);
counts_unsigned!(u8, u16, u32, u64, u128, usize);

impl<T: Count + ?Sized> Count for &T {
    fn count(&self) -> u64 {
        (**self).count()
    }
}

/// The count of the value `value` refers to.
pub fn count<T: Count + ?Sized>(value: &T) -> u64 {
    value.count()
}
