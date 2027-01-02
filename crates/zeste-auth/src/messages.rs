//! [`AuthMsg`]: what zeste-auth says to a client and in its default mails,
//! English its master (each variant's `#[msg]`), its translations in
//! `zeste-auth/locale/<code>.po`: a library's catalogue, matched by the
//! request's language's code ([`crate::lang`]). Most are simplejwt's,
//! dj-rest-auth's and Django's own sentences.

use zeste::query::translate::Translate;
use zeste_macros::Translate;

zeste_macros::catalogue!(
    /// zeste-auth's list of its texts (`zeste-auth/locale/zeste-auth.pot`),
    /// registered when the plugin is installed.
    pub static CATALOGUE
);

/// A sentence of zeste-auth's.
#[allow(missing_docs)]
#[derive(Debug, Clone, PartialEq, Eq, Translate)]
pub enum AuthMsg {
    // --- answers ------------------------------------------------------------
    #[msg("A user with that username already exists.")]
    UsernameTaken,
    #[msg("A user with that email address already exists.")]
    EmailTaken,
    #[msg("No active account found with the given credentials")]
    Credentials,
    #[msg("Confirm your e-mail address first, by the mail sent to it.")]
    NotConfirmed,
    #[msg("Token is invalid or expired")]
    TokenInvalid,
    #[msg("Token is blacklisted")]
    TokenBlacklisted,
    #[msg("Successfully logged out.")]
    LoggedOut,
    #[msg("Successfully logged out everywhere.")]
    LoggedOutEverywhere,
    #[msg("Verification e-mail sent.")]
    VerificationSent,
    #[msg("Invalid or expired token.")]
    InvalidToken,
    #[msg("Invalid or expired code.")]
    InvalidCode,
    #[msg("Your old password was entered incorrectly. Please enter it again.")]
    OldPassword,
    #[msg("New password has been saved.")]
    PasswordSaved,
    #[msg("This password is too short. It must contain at least {min} characters.")]
    PasswordShort { min: usize },
    #[msg("At most 20 paths, each starting with `/`: the token calls these and below.")]
    TokenPaths,
    #[msg("A list of paths, each starting with `/`.")]
    TokenPathList,
    #[msg("A name of 1 to 100 characters: what the token is for.")]
    TokenName,
    #[msg("A number of days from 1 to {most}, or none.")]
    TokenDays { most: i64 },
    // --- the default mails (their values the templates' variables) ----------
    #[msg("Your sign-in code: {code}")]
    CodeSubject { code: String },
    #[msg("Your password")]
    ResetSubject,
    #[msg("Your account")]
    ActivateSubject,
    #[msg("Your new account")]
    RegisterSubject,
    #[msg("Your new address")]
    EmailSubject,
    #[msg("Hello {username},")]
    Hello { username: String },
    #[msg("your sign-in code is {code}. It is valid {minutes} minutes, once.")]
    CodeIs { code: String, minutes: String },
    #[msg("Or open {link}")]
    OrOpen { link: String },
    #[msg("If you did not ask for it, ignore this mail.")]
    IgnoreIt,
    #[msg("If you did not sign up, ignore this mail.")]
    IgnoreSignUp,
    #[msg("to choose a new password, use this token: {token}")]
    ResetToken { token: String },
    #[msg("to reactivate your account, use this token: {token}")]
    ActivateToken { token: String },
    #[msg("to confirm your address, use this token: {token}")]
    ConfirmToken { token: String },
    #[msg("to activate your account, use this token: {token}")]
    RegisterToken { token: String },
    #[msg("to make {email} your address, use this token: {token}")]
    EmailToken { email: String, token: String },
    #[msg("Until then, {email} stays your address. If you did not ask for it, ignore this mail.")]
    EmailUntil { email: String },
}

impl AuthMsg {
    /// Its text in the language of the request being answered.
    pub fn now(&self) -> String {
        self.text(crate::lang::current()).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::AuthMsg;
    use zeste::query::translate::{HasLanguage, Translate};

    /// A language by its code.
    struct Code(&'static str);

    impl HasLanguage for Code {
        fn language_index(&self) -> usize {
            usize::MAX
        }

        fn language_code(&self) -> &'static str {
            self.0
        }
    }

    #[test]
    fn zeste_auth_speaks_french() {
        let fr = Code("fr");
        assert_eq!(
            AuthMsg::Credentials.text(&fr),
            "Aucun compte actif n'a été trouvé avec les identifiants fournis"
        );
        assert_eq!(
            AuthMsg::Credentials.text(Code("en")),
            "No active account found with the given credentials"
        );
        let short = AuthMsg::PasswordShort { min: 8 }.text(&fr);
        assert_eq!(
            short,
            "Ce mot de passe est trop court. Il doit contenir au minimum 8 caractères."
        );
        assert_eq!(
            AuthMsg::Hello {
                username: "{{ user.username }}".into()
            }
            .text(&fr),
            "Bonjour {{ user.username }},"
        );
    }
}
