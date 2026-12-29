//! What a Rust file says, read with `syn`: a struct's fields and the
//! columns its behaviours write (`add resource`), the types and
//! names a file declares or imports, the roots of a type's paths.

use syn::Item;
use syn::spanned::Spanned;

use super::offset;

/// The fields of `struct {name}`, with their types as written.
pub fn struct_fields(source: &str, name: &str) -> Option<Vec<(String, String)>> {
    let file = syn::parse_file(source).ok()?;
    file.items.iter().find_map(|item| match item {
        Item::Struct(s) if s.ident == name => Some(
            s.fields
                .iter()
                .filter_map(|field| {
                    let ident = field.ident.as_ref()?.to_string();
                    let span = field.ty.span();
                    let ty =
                        source[offset(source, span.start())..offset(source, span.end())].to_owned();
                    Some((ident, ty))
                })
                .collect(),
        ),
        _ => None,
    })
}

/// The source text a span covers.
fn text(source: &str, span: proc_macro2::Span) -> String {
    source[offset(source, span.start())..offset(source, span.end())].to_owned()
}

/// The columns the behaviours of `struct {name}` write, which a
/// generated input leaves out (`exclude(..)`): zeste's `Tracking` (its own,
/// `#[model(behaviours(..))]`, or its columns, `#[zeste::with_fields(..)]`)
/// writes `created` and `updated`, `Content` writes `content_html`. A
/// behaviour of the application's is not known here: the build names its
/// columns.
pub fn behaviour_columns(source: &str, name: &str) -> Vec<String> {
    let Ok(file) = syn::parse_file(source) else {
        return Vec::new();
    };
    let Some(Item::Struct(model)) = file
        .items
        .iter()
        .find(|item| matches!(item, Item::Struct(s) if s.ident == name))
    else {
        return Vec::new();
    };
    let said: String = model.attrs.iter().map(|a| text(source, a.span())).collect();
    let mut out = Vec::new();
    if said.contains("Tracking") || said.contains("behaviours::tracking") {
        out.extend(["created".to_owned(), "updated".to_owned()]);
    }
    if said.contains("Content") {
        out.push("content_html".to_owned());
    }
    out
}

/// The public structs and enums a file declares, by name.
pub fn declared_types(source: &str) -> Vec<String> {
    let Ok(file) = syn::parse_file(source) else {
        return Vec::new();
    };
    file.items
        .iter()
        .filter_map(|item| match item {
            Item::Struct(s) if matches!(s.vis, syn::Visibility::Public(_)) => {
                Some(s.ident.to_string())
            }
            Item::Enum(e) if matches!(e.vis, syn::Visibility::Public(_)) => {
                Some(e.ident.to_string())
            }
            _ => None,
        })
        .collect()
}

/// The names the file's `use` items bring, each as `use` that brings it
/// alone: `("Date", "jiff::civil::Date")`.
pub fn imports(source: &str) -> Vec<(String, String)> {
    /// One `use` tree's names, each with the path that brings it.
    fn walk(tree: &syn::UseTree, prefix: &str, out: &mut Vec<(String, String)>) {
        match tree {
            syn::UseTree::Path(path) => {
                walk(&path.tree, &format!("{prefix}{}::", path.ident), out);
            }
            syn::UseTree::Name(name) => {
                out.push((name.ident.to_string(), format!("{prefix}{}", name.ident)));
            }
            syn::UseTree::Rename(rename) => out.push((
                rename.rename.to_string(),
                format!("{prefix}{} as {}", rename.ident, rename.rename),
            )),
            syn::UseTree::Group(group) => {
                for tree in &group.items {
                    walk(tree, prefix, out);
                }
            }
            syn::UseTree::Glob(_) => {}
        }
    }
    let Ok(file) = syn::parse_file(source) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in &file.items {
        if let Item::Use(u) = item {
            walk(&u.tree, "", &mut out);
        }
    }
    out
}

/// The first segment of each path of two segments or more in a type:
/// `Option<jiff::civil::Date>` → `jiff`.
pub fn type_roots(ty: &str) -> Vec<String> {
    /// The first segments of the paths a type names.
    struct Roots(Vec<String>);
    impl<'a> syn::visit::Visit<'a> for Roots {
        fn visit_path(&mut self, path: &'a syn::Path) {
            if path.leading_colon.is_none() && path.segments.len() > 1 {
                self.0.push(path.segments[0].ident.to_string());
            }
            syn::visit::visit_path(self, path);
        }
    }
    let Ok(ty) = syn::parse_str::<syn::Type>(ty) else {
        return Vec::new();
    };
    let mut roots = Roots(Vec::new());
    syn::visit::Visit::visit_type(&mut roots, &ty);
    roots.0
}
