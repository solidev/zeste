//! The {path} pages: their list, each one's page, the forms that write
//! them (a page set, `zeste add pages`). Their templates are beside this
//! file; `templates/` holds what every page shares (`base.html`,
//! `fields.html`).

use zeste::pages::{{
    DetailTemplate, FormState, FormTemplate, ListTemplate, Listed, PageCall, PageError, PageSet,
}};
use {models}::{model};
{key_imports}
/// What a form writes of a {lower}: generated from the model's columns,
/// as a resource's input.
#[zeste::input(model = {model}, fields = all{excluded})]
pub struct {model}Form;

/// {who} read the {path}; the staff writes them.
#[derive(PageSet)]
#[pages(
    model = {model},
    path = "{path}",
    name = "{module}",
    input = {model}Form,
    list(template = {model}List),
    detail(template = {model}Detail),
    create(template = {model}Edit),
    update(template = {model}Edit),
    delete(template = {model}Delete),
)]
#[rule(staff)]
{readers}{reminder}pub struct {model}Pages;

/// The list: a line per {lower}, its URL written.
#[zeste::template("list.html")]
pub struct {model}List {{
    pub list: Listed<Line>,
    pub new: String,
}}

/// A {lower} as the list shows it.
pub struct Line {{
    pub url: String,
    pub label: String,
}}

impl ListTemplate<{model}> for {model}List {{
    async fn new(list: Listed<{model}>, page: &PageCall) -> Result<Self, PageError> {{
        let list = list.map(|row| Line {{
            url: url(page, "detail", &row),
            label: {label},
        }});
        let new = page.url("{module}:create", &[]);
        Ok({model}List {{ list, new }})
    }}
}}

/// A {lower}'s page, with the links to change it and delete it.
#[zeste::template("detail.html")]
pub struct {model}Detail {{
    pub object: {model},
    pub edit: String,
    pub delete: String,
}}

impl DetailTemplate<{model}> for {model}Detail {{
    async fn new(object: {model}, page: &PageCall) -> Result<Self, PageError> {{
        let (edit, delete) = (url(page, "update", &object), url(page, "delete", &object));
        Ok({model}Detail {{ object, edit, delete }})
    }}
}}

/// The form that creates a {lower}, or changes one.
#[zeste::template("form.html")]
pub struct {model}Edit {{
    pub form: FormState,
{option_fields}}}

impl FormTemplate<{model}> for {model}Edit {{
    async fn new(form: FormState, _: Option<{model}>, {page}: &PageCall) -> Result<Self, PageError> {{
{option_reads}        Ok({model}Edit {{ form{option_names} }})
    }}
}}

/// The page that asks to confirm a deletion.
#[zeste::template("delete.html")]
pub struct {model}Delete {{
    pub object: {model},
}}

impl DetailTemplate<{model}> for {model}Delete {{
    async fn new(object: {model}, _: &PageCall) -> Result<Self, PageError> {{
        Ok({model}Delete {{ object }})
    }}
}}

/// The URL of the page `page` of a {lower}.
fn url(page: &PageCall, name: &str, object: &{model}) -> String {{
    let key = zeste::pages::set::key_text(object);
    page.url(&format!("{module}:{{name}}"), &[("id", &key)])
}}
