//! The models a file declares (its structs that derive `Model`) and those
//! `schema()` lists: `doctor` finds a model without a table, `add
//! resource` the crate that has a model.

use syn::{Expr, Item};

/// Does the item derive `Model`?
fn derives_model(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("derive")
            && attr
                .parse_args_with(
                    syn::punctuated::Punctuated::<syn::Path, syn::Token![,]>::parse_terminated,
                )
                .is_ok_and(|paths| {
                    paths
                        .iter()
                        .any(|p| p.segments.last().is_some_and(|s| s.ident == "Model"))
                })
    })
}

/// Does the item say `#[model(.., elsewhere)]`: its table is another
/// crate's?
fn is_elsewhere(attrs: &[syn::Attribute]) -> bool {
    use syn::punctuated::Punctuated;
    attrs
        .iter()
        .filter(|attr| attr.path().is_ident("model"))
        .filter_map(|attr| {
            attr.parse_args_with(Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated)
                .ok()
        })
        .flatten()
        .any(|meta| meta.path().is_ident("elsewhere"))
}

/// The structs of the file that derive `Model`, whose table is the
/// crate's (not `elsewhere`).
pub fn models(source: &str) -> Vec<String> {
    derived(source, false)
}

/// The structs of the file that derive `Model` and say `elsewhere`.
pub fn elsewhere_models(source: &str) -> Vec<String> {
    derived(source, true)
}

fn derived(source: &str, elsewhere: bool) -> Vec<String> {
    let Ok(file) = syn::parse_file(source) else {
        return Vec::new();
    };
    file.items
        .iter()
        .filter_map(|item| match item {
            Item::Struct(s) if derives_model(&s.attrs) && is_elsewhere(&s.attrs) == elsewhere => {
                Some(s.ident.to_string())
            }
            _ => None,
        })
        .collect()
}

/// The models the file gives to its domain as another crate's tables,
/// `.elsewhere::<Model>()`.
pub fn elsewhere_given(source: &str) -> Vec<String> {
    use syn::visit::Visit;

    struct Given(Vec<String>);
    impl<'ast> Visit<'ast> for Given {
        fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
            if call.method == "elsewhere"
                && let Some(turbofish) = &call.turbofish
                && let Some(syn::GenericArgument::Type(syn::Type::Path(ty))) =
                    turbofish.args.first()
                && let Some(model) = ty.path.segments.last()
            {
                self.0.push(model.ident.to_string());
            }
            syn::visit::visit_expr_method_call(self, call);
        }
    }
    let mut given = Given(Vec::new());
    if let Ok(file) = syn::parse_file(source) {
        given.visit_file(&file);
    }
    given.0
}

/// The models `schema()` lists, as `Table::of::<Model>()` names them (the
/// type's last name); `None` without a `schema` function.
pub fn schema_models(source: &str) -> Option<Vec<String>> {
    use syn::visit::Visit;

    /// The models of `Table::of::<Model>()` calls, by the type's last name.
    struct Tables(Vec<String>);
    impl<'ast> Visit<'ast> for Tables {
        fn visit_expr_path(&mut self, path: &'ast syn::ExprPath) {
            if let Some(last) = path.path.segments.last()
                && last.ident == "of"
                && let syn::PathArguments::AngleBracketed(args) = &last.arguments
                && let Some(syn::GenericArgument::Type(syn::Type::Path(ty))) = args.args.first()
                && let Some(model) = ty.path.segments.last()
            {
                self.0.push(model.ident.to_string());
            }
            syn::visit::visit_expr_path(self, path);
        }
        // `vec![…]`: its tokens read as expressions.
        fn visit_macro(&mut self, mac: &'ast syn::Macro) {
            if let Ok(items) = mac.parse_body_with(
                syn::punctuated::Punctuated::<Expr, syn::Token![,]>::parse_terminated,
            ) {
                for item in &items {
                    self.visit_expr(item);
                }
            }
        }
    }
    let file = syn::parse_file(source).ok()?;
    let schema = file.items.iter().find_map(|item| match item {
        Item::Fn(f) if f.sig.ident == "schema" => Some(f),
        _ => None,
    })?;
    let mut tables = Tables(Vec::new());
    tables.visit_item_fn(schema);
    Some(tables.0)
}

/// Whether the file has `struct {name}` deriving `Model`.
pub fn has_model(source: &str, name: &str) -> bool {
    let Ok(file) = syn::parse_file(source) else {
        return false;
    };
    file.items.iter().any(|item| match item {
        Item::Struct(s) if s.ident == name => s.attrs.iter().any(|attr| {
            attr.path().is_ident("derive")
                && attr
                    .parse_args_with(
                        syn::punctuated::Punctuated::<syn::Path, syn::Token![,]>::parse_terminated,
                    )
                    .is_ok_and(|paths| {
                        paths
                            .iter()
                            .any(|p| p.segments.last().is_some_and(|s| s.ident == "Model"))
                    })
        }),
        _ => false,
    })
}
