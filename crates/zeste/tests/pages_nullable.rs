//! A nullable text emptied in a page's form is null, as Django's forms
//! leave it with `empty_value=None`; one that is not nullable stays a
//! text. And a field checked by a function of its own name. On PostgreSQL.
#![cfg(all(feature = "testing", feature = "pages"))]

use zeste::pages::{Html, Page, PageCall, PageError, Pages};
use zeste::prelude::*;
use zeste::testing::Client;

#[derive(Debug, Clone, Model)]
#[model(table = "pn_company")]
pub struct Company {
    pub id: i64,
    pub name: String,
    pub brand: Option<String>,
    pub motto: String,
}

/// The check of `brand`, named as the field.
fn brand(value: &str) -> Result<(), String> {
    match value.starts_with('?') {
        true => Err("Not a brand.".to_owned()),
        false => Ok(()),
    }
}

/// The normalization of `name`, named as the field.
fn name(text: &str) -> String {
    text.to_uppercase()
}

#[derive(Debug, zeste::Input)]
#[input(model = Company)]
pub struct CompanyIn {
    #[input(normalize = name)]
    pub name: Option<String>,
    #[input(validate = brand)]
    pub brand: Option<Option<String>>,
    #[input(allow_blank)]
    pub motto: Option<String>,
}

async fn change(page: PageCall) -> Result<Html, PageError> {
    let company = page
        .object(Query::<Company>::new(), "id", Company::id())
        .await?;
    match page.update::<CompanyIn>(&company).await? {
        Ok(()) => Ok(Html::redirect("/")),
        Err(form) => Ok(Html::of(form.error("brand").unwrap_or_default())?.status(422)),
    }
}

#[tokio::test]
async fn a_nullable_text_emptied_is_null() {
    let pages = Pages::new().page(Page::post("change").every_path("societes/{id}").to(change));
    let app = zeste::Application::new("Companies", "1").with(pages);
    let Some(db) = zeste::testing::fresh_schema(&app, "pages_nullable").await else {
        return;
    };
    let table = zeste::schema::Table::of::<Company>();
    db.batch_execute(&zeste::schema::ddl(&[table]))
        .await
        .unwrap();
    db.batch_execute("INSERT INTO pn_company (name, brand, motto) VALUES ('Acme', 'Ac', 'Hop')")
        .await
        .unwrap();
    let client = Client::new(&app, &db);
    let post = async |body: &str| {
        let form = "application/x-www-form-urlencoded";
        let call = client.post("/societes/1").body(form, body);
        call.unchecked().await.status()
    };
    let row = async || db.all(&Query::<Company>::new()).await.unwrap().remove(0);

    // The functions of the fields' names are called.
    assert_eq!(post("name=Autre&brand=%3Fx").await, 422);
    assert_eq!(post("name=Autre&brand=Au").await, 302);
    assert_eq!(row().await.name, "AUTRE");
    assert_eq!(row().await.brand.as_deref(), Some("Au"));

    assert_eq!(post("name=Autre&brand=&motto=").await, 302);
    assert_eq!(row().await.brand, None);
    assert_eq!(row().await.motto, "");
}
