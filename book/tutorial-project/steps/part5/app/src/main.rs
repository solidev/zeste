//! The command line: zeste's commands, and the application's own.

use zeste::prelude::*;
use zeste_auth::models::User;

fn main() -> std::process::ExitCode {
    zeste::cli::Cli::new(app::app())
        .command(
            "create-user",
            "creates a member: create-user NAME PASSWORD",
            create_user,
        )
        .main()
}

async fn create_user(cmd: zeste::api::CommandInput) -> zeste::cli::Result {
    let [name, password] = cmd.args.as_slice() else {
        return Err("usage: create-user NAME PASSWORD".into());
    };
    let db = cmd.db()?;
    let user = db
        .insert(&Insert::<User>::new().value(User::username(), name.clone()))
        .await?;
    zeste_auth::passwords::<User>(&cmd.app)?
        .set(&db, user.id, password)
        .await?;
    println!("created user {} (id {})", user.username, user.id);
    Ok(())
}
