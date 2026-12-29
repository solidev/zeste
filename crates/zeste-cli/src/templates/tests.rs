use super::*;
use crate::RuleArg;

#[test]
fn a_resource_generates_its_fields_from_the_model() {
    let excluded = ["created".to_owned(), "updated".to_owned()];
    let resource = Resource {
        model: "Book",
        models: "catalog_models",
        module: "books",
        path: "books",
        excluded: &excluded,
        rule: RuleArg::Anyone,
        bare: true,
    };
    assert_eq!(
        resource.serializers(),
        "//! Book serializers.\n\nuse catalog_models::Book;\n\n\
         /// A book as the API shows it: every column.\n\
         #[zeste::serializer(model = Book, fields = all, mandatory(id))]\n\
         pub struct BookOut;\n\n\
         /// What can be written on a book.\n\
         #[zeste::input(model = Book, fields = all, exclude(created, updated))]\n\
         pub struct BookIn;\n"
    );
    let reminded = Resource {
        bare: false,
        excluded: &[],
        ..resource
    };
    let text = reminded.serializers();
    assert!(
        text.contains("pub struct BookOut {\n    // zeste: syntax reminder"),
        "{text}"
    );
    assert!(
        text.contains("#[zeste::input(model = Book, fields = all)]\npub struct BookIn {"),
        "{text}"
    );
}

#[test]
fn a_model_with_its_article() {
    assert_eq!(described("Train"), "A train");
    assert_eq!(described("Author"), "An author");
    assert_eq!(described("TrainStop"), "A train stop");
    assert_eq!(described_lower("Author"), "an author");
    assert_eq!(described_lower("Train"), "a train");
}
