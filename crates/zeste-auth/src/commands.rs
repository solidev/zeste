//! `createsuperuser` and `changepassword`, Django's management commands,
//! added to the application's command line by the plugin.
//!
//! ```text
//! $ app createsuperuser                      # asks the name, the email, the password twice
//! $ app createsuperuser --username admin --email admin@example.org --noinput
//!                                            # the password from ZESTE_SUPERUSER_PASSWORD
//! $ app changepassword alice                 # asks the new password twice
//! ```
//!
//! A user is created as the tests' users are (the plugin's
//! [`CreateUsers`](zeste::api::CreateUsers)), with the plugin's
//! hasher; a password is never shown.

use std::sync::Arc;

use jiff::Timestamp;
use zeste::api::{CommandError, CommandInput, CreateUsers as _, NewUser, Setup};
use zeste::prelude::*;
use zeste::query::UserKeyed as _;

use crate::users::{escape_like, store_password, user_by_login};
use crate::{AuthUser, CodeRow, Config, Creator, blacklist, email};

/// Adds the commands, in the order `help` lists them: `auth-clean`,
/// `createsuperuser` (for a user model that has `is_staff` and
/// `is_superuser`), `changepassword`.
pub(crate) fn add<U: AuthUser>(setup: &mut Setup<'_>, config: &Arc<Config<U>>) {
    setup.command(
        "auth-clean",
        "delete the sign-in codes, the signed-out tokens and the addresses to confirm that have expired",
        clean,
    );
    // A superuser is `is_staff` and `is_superuser`: a model without them
    // (an application's own accounts) has no such user, and the command is
    // not offered. `changepassword` stays: it needs only the password.
    if can_be_superuser::<U>() {
        create_command(setup, config);
    }
    let change = config.clone();
    setup.command(
        "changepassword",
        "change a user's password: changepassword <username>, asks it twice",
        move |cmd: CommandInput| change_password(change.clone(), cmd),
    );
}

/// Whether the user model has the columns of a superuser.
fn can_be_superuser<U: AuthUser>() -> bool {
    ["is_staff", "is_superuser"]
        .iter()
        .all(|column| U::COLUMNS.contains(column))
}

/// `createsuperuser`, added.
fn create_command<U: AuthUser>(setup: &mut Setup<'_>, config: &Arc<Config<U>>) {
    let create = config.clone();
    setup.command(
        "createsuperuser",
        "create a superuser: asks the name, the email and the password; --noinput \
         --username <name> [--email <address>] takes the password from \
         ZESTE_SUPERUSER_PASSWORD",
        move |cmd: CommandInput| create_superuser(create.clone(), cmd),
    );
}

/// `auth-clean`: deletes what has expired, the sign-in codes, the
/// signed-out tokens ([`blacklist::clean`]) and the addresses waiting for
/// their confirmation ([`email::clean`](crate::email)).
async fn clean(cmd: CommandInput) -> Result<(), CommandError> {
    let db = cmd.db()?;
    let codes = db
        .delete(&Delete::<CodeRow>::new().filter(CodeRow::expires().lt(Timestamp::now())))
        .await
        .map_err(|e| e.to_string())?;
    let tokens = blacklist::clean(&db).await.map_err(|e| e.to_string())?;
    let emails = email::clean(&db).await.map_err(|e| e.to_string())?;
    println!(
        "{codes} codes deleted, {tokens} signed-out tokens deleted, {emails} addresses \
         to confirm deleted"
    );
    Ok(())
}

/// The options of a command line: `--name value`, `--name=value`, flags,
/// and the rest in order.
struct Args {
    values: Vec<(String, String)>,
    flags: Vec<String>,
    rest: Vec<String>,
}

impl Args {
    /// Reads `args`: the options `valued` take a value, the `flags` none; an
    /// option of neither is an error naming the known ones.
    fn parse(args: &[String], valued: &[&str], flags: &[&str]) -> Result<Args, CommandError> {
        let mut out = Args {
            values: Vec::new(),
            flags: Vec::new(),
            rest: Vec::new(),
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let Some(option) = arg.strip_prefix("--") else {
                out.rest.push(arg.clone());
                continue;
            };
            if let Some((name, value)) = option.split_once('=')
                && valued.contains(&name)
            {
                out.values.push((name.to_owned(), value.to_owned()));
            } else if valued.contains(&option) {
                let value = args
                    .next()
                    .ok_or_else(|| format!("--{option} needs a value"))?;
                out.values.push((option.to_owned(), value.clone()));
            } else if flags.contains(&option) {
                out.flags.push(option.to_owned());
            } else {
                let known: Vec<String> = valued
                    .iter()
                    .chain(flags)
                    .map(|name| format!("--{name}"))
                    .collect();
                return Err(match known.is_empty() {
                    true => format!("unknown option --{option} (it takes none)"),
                    false => format!(
                        "unknown option --{option} (the options: {})",
                        known.join(", ")
                    ),
                }
                .into());
            }
        }
        Ok(out)
    }

    /// The value of `--name`: the last one given.
    fn value(&self, name: &str) -> Option<String> {
        self.values
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    }

    /// Is one of the flags `names` given?
    fn flag(&self, names: &[&str]) -> bool {
        self.flags.iter().any(|f| names.contains(&f.as_str()))
    }
}

/// Why a new password is refused, in Django's words: what a reset, the
/// password change and the commands answer, in the request's language
/// (English in a command).
pub(crate) fn too_short(min_length: usize, password: &str) -> Option<String> {
    let short = crate::messages::AuthMsg::PasswordShort { min: min_length };
    (password.chars().count() < min_length).then(|| short.now())
}

/// Asks a new password twice, until it is given the same and valid.
fn ask_password(cmd: &CommandInput, min_length: usize) -> Result<String, CommandError> {
    loop {
        let password = cmd.ask_secret("Password: ")?;
        let again = cmd.ask_secret("Password (again): ")?;
        if password != again {
            eprintln!("Error: Your passwords didn't match.");
        } else if password.is_empty() {
            eprintln!("Error: Blank passwords aren't allowed.");
        } else if let Some(why) = too_short(min_length, &password) {
            eprintln!("Error: {why}");
        } else {
            return Ok(password);
        }
    }
}

/// Is the name taken (without case, as a sign-in looks it up)?
async fn taken<U: AuthUser>(db: &Db, username: &str) -> Result<bool, CommandError> {
    let column = U::LOGIN.first().copied().unwrap_or("username");
    let found = db
        .all(
            &Query::<U>::all()
                .filter(
                    Prefix::root::<U>()
                        .col::<String>(column)
                        .ilike(escape_like(username)),
                )
                .limit(1),
        )
        .await?;
    Ok(!found.is_empty())
}

/// The new superuser: their name, their address, their password.
type Answers = (String, Option<String>, Option<String>);

/// `createsuperuser`: the name, the address and the password asked on the
/// terminal, or given (`--noinput`, the password from
/// `ZESTE_SUPERUSER_PASSWORD`); the superuser created as a test's user is.
async fn create_superuser<U: AuthUser>(
    config: Arc<Config<U>>,
    cmd: CommandInput,
) -> Result<(), CommandError> {
    let args = Args::parse(&cmd.args, &["username", "email"], &["noinput", "no-input"])?;
    if let Some(extra) = args.rest.first() {
        return Err(format!(
            "createsuperuser takes no argument `{extra}`: --username, --email, --noinput"
        )
        .into());
    }
    let db = cmd.db()?;
    let min_length = config.min_password;
    let (username, email, password) = if args.flag(&["noinput", "no-input"]) {
        given::<U>(&cmd, &args, &db, min_length).await?
    } else {
        asked::<U>(&cmd, &args, &db, min_length).await?
    };
    let creator = Creator {
        config: config.clone(),
        hashers: config.hashers.clone(),
        confirmed: true,
    };
    let user = NewUser {
        username: username.clone(),
        email: email.filter(|e| !e.is_empty()),
        password: password.clone(),
        is_staff: true,
        is_superuser: true,
        is_active: true,
        groups: Vec::new(),
    };
    creator.create(&db, &user).await?;
    println!("Superuser created successfully.");
    if password.is_none() {
        println!(
            "`{username}` has no usable password (ZESTE_SUPERUSER_PASSWORD is not set): give \
             one with `changepassword {username}`."
        );
    }
    Ok(())
}

/// `--noinput`: the name and the address from the options, the password
/// from `ZESTE_SUPERUSER_PASSWORD` (none without it: an unusable one).
async fn given<U: AuthUser>(
    cmd: &CommandInput,
    args: &Args,
    db: &Db,
    min_length: usize,
) -> Result<Answers, CommandError> {
    let username = args.value("username").ok_or(
        "--noinput needs --username: the new superuser's name (and its password in \
         ZESTE_SUPERUSER_PASSWORD)",
    )?;
    let password = cmd.var("ZESTE_SUPERUSER_PASSWORD");
    if let Some(why) = password.as_deref().and_then(|p| too_short(min_length, p)) {
        return Err(format!("ZESTE_SUPERUSER_PASSWORD: {why}").into());
    }
    if taken::<U>(db, &username).await? {
        return Err(format!("Error: That username is already taken (`{username}`).").into());
    }
    Ok((username, args.value("email"), password))
}

/// On a terminal: what the options do not give is asked, Django's way (a
/// name until one is free, the address when the model has one, the
/// password twice).
async fn asked<U: AuthUser>(
    cmd: &CommandInput,
    args: &Args,
    db: &Db,
    min_length: usize,
) -> Result<Answers, CommandError> {
    if !cmd.interactive() {
        return Err(
            "createsuperuser asks its questions on a terminal: run it on one, or \
                    give --noinput --username <name> (and the password in \
                    ZESTE_SUPERUSER_PASSWORD)"
                .into(),
        );
    }
    let username = match args.value("username") {
        Some(username) if taken::<U>(db, &username).await? => {
            return Err(format!("Error: That username is already taken (`{username}`).").into());
        }
        Some(username) => username,
        None => loop {
            let username = cmd.ask("Username: ")?.trim().to_owned();
            if username.is_empty() {
                eprintln!("Error: This field cannot be blank.");
            } else if taken::<U>(db, &username).await? {
                eprintln!("Error: That username is already taken.");
            } else {
                break username;
            }
        },
    };
    // Not asked twice of a user named by their address.
    let has_email = U::COLUMNS.contains(&"email") && U::LOGIN.first() != Some(&"email");
    let email = match args.value("email") {
        Some(email) => Some(email),
        None if has_email => Some(cmd.ask("Email address: ")?.trim().to_owned()),
        None => None,
    };
    Ok((username, email, Some(ask_password(cmd, min_length)?)))
}

/// `changepassword <username>`: the new password asked twice; the user's
/// tokens issued before are refused.
async fn change_password<U: AuthUser>(
    config: Arc<Config<U>>,
    cmd: CommandInput,
) -> Result<(), CommandError> {
    let args = Args::parse(&cmd.args, &[], &[])?;
    let [login] = args.rest.as_slice() else {
        return Err("usage: changepassword <username>".into());
    };
    let db = cmd.db()?;
    let Some(user) = user_by_login::<U>(&db, login).await? else {
        return Err(format!("user '{login}' does not exist").into());
    };
    if !cmd.interactive() {
        return Err("changepassword asks the new password on a terminal: run it on one".into());
    }
    println!("Changing password for user '{}'", user.username());
    let password = ask_password(&cmd, config.min_password)?;
    let id = user.key().user_key();
    store_password::<U>(&db, id, &password, &config.hashers).await?;
    // Their tokens issued before are refused, as after any change.
    blacklist::everywhere(&db, id, config.refresh).await?;
    println!(
        "Password changed successfully for user '{}'",
        user.username()
    );
    Ok(())
}
