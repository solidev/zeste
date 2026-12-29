use super::*;

#[test]
fn a_resource_imports_the_key_aliases_its_fields_name() {
    let dir = std::env::temp_dir().join(format!("zeste-add-aliases-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
            dir.join("src/lib.rs"),
            "use catalog_models::{Book, BookId};\nuse zeste::prelude::*;\n\n\
             #[derive(Debug, Clone, Model)]\n#[model(table = \"lending_loan\")]\n\
             pub struct Loan {\n    pub id: LoanId,\n    #[fk(Book)]\n    pub book_id: BookId,\n}\n",
        )
        .unwrap();
    let (_, imports, _) = model_fields(&dir, "lending_models", "Loan").unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(
        imports,
        ["catalog_models::BookId", "lending_models::LoanId"]
    );
}

#[test]
fn a_siblings_key_is_named_by_its_crate() {
    let dir = std::env::temp_dir().join(format!("zeste-add-siblings-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("src/book.rs"),
        "use zeste::prelude::*;\nuse crate::AuthorId;\n\n\
         #[derive(Debug, Clone, Model)]\n#[model(table = \"catalog_book\")]\n\
         pub struct Book {\n    pub id: BookId,\n    #[fk(Author)]\n    pub author_id: AuthorId,\n}\n",
    )
    .unwrap();
    let (_, imports, _) = model_fields(&dir, "catalog_models", "Book").unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(
        imports,
        ["catalog_models::AuthorId", "catalog_models::BookId"]
    );
}
