//! The visitor of a parsed file: the functions with their line ranges (and
//! the `quote!` that ends one), the `#[cfg(test)]` ranges, the `pub` items
//! and whether each has a doc.

use quote::ToTokens;
use syn::spanned::Spanned;
use syn::visit::Visit;

/// The item is `#[cfg(test)]` (or a `cfg` that names `test`).
fn is_cfg_test(attrs: &[syn::Attribute]) -> bool {
    attrs
        .iter()
        .any(|a| a.path().is_ident("cfg") && a.meta.to_token_stream().to_string().contains("test"))
}

/// The item has a doc comment (or a `#[doc]`).
fn has_doc(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| a.path().is_ident("doc"))
}

/// A function's place in the file.
pub(super) struct Found {
    /// `Type::method`, `<Type as Trait>::method`, `outer::inner`.
    pub(super) name: String,
    /// Its first and last line, from its `pub`/`fn` to its closing brace.
    pub(super) lines: (usize, usize),
    /// The lines of the `quote!` (or `quote_spanned!`) its body ends with.
    pub(super) quote: Option<(usize, usize)>,
}

/// The lines of the `quote!` or `quote_spanned!` a body ends with, if it
/// does: a derive's function that writes one item.
fn tail_quote(block: &syn::Block) -> Option<(usize, usize)> {
    let mac = match block.stmts.last()? {
        syn::Stmt::Expr(syn::Expr::Macro(m), None) => &m.mac,
        syn::Stmt::Macro(m) if m.semi_token.is_none() => &m.mac,
        _ => return None,
    };
    let name = mac.path.segments.last()?.ident.to_string();
    if name != "quote" && name != "quote_spanned" {
        return None;
    }
    let span = mac.span();
    Some((span.start().line, span.end().line))
}

/// Walks a parsed file: functions with their line ranges, test ranges, `pub`
/// items.
#[derive(Default)]
pub(super) struct Visitor {
    /// The line ranges of the `#[cfg(test)]` items.
    pub(super) tests: Vec<(usize, usize)>,
    /// Every function found, in order.
    pub(super) functions: Vec<Found>,
    /// The names around the current item: modules, impls, functions.
    path: Vec<String>,
    /// The `pub` items outside tests.
    pub(super) pub_items: usize,
    /// Those without a doc, by name.
    pub(super) undocumented: Vec<String>,
    /// Depth of `#[cfg(test)]` items around the current one.
    in_test: usize,
    /// For each impl around: it is an inherent one (its `pub fn` count).
    inherent: Vec<bool>,
}

impl Visitor {
    fn pub_item(&mut self, vis: &syn::Visibility, attrs: &[syn::Attribute], what: String) {
        if self.in_test == 0 && matches!(vis, syn::Visibility::Public(_)) {
            self.pub_items += 1;
            if !has_doc(attrs) {
                self.undocumented.push(what);
            }
        }
    }

    fn test_range(&mut self, attrs: &[syn::Attribute], node: &dyn Spanned) {
        if is_cfg_test(attrs) {
            let first = attrs.iter().map(|a| a.span().start().line).min();
            let span = node.span();
            self.tests
                .push((first.unwrap_or(span.start().line), span.end().line));
        }
    }

    fn function(
        &mut self,
        name: &syn::Ident,
        vis: Option<&syn::Visibility>,
        sig: &syn::Signature,
        block: &syn::Block,
    ) {
        let start = match vis {
            Some(syn::Visibility::Inherited) | None => sig.span().start().line,
            Some(v) => v.span().start().line,
        };
        let start = start.min(sig.fn_token.span.start().line);
        let end = block.brace_token.span.close().end().line;
        let mut full = self.path.clone();
        full.push(name.to_string());
        self.functions.push(Found {
            name: full.join("::"),
            lines: (start, end),
            quote: tail_quote(block),
        });
    }

    /// Visits an item's children with `name` pushed on the path, inside a test
    /// when `test`.
    fn within(&mut self, name: String, test: bool, f: impl FnOnce(&mut Self)) {
        self.in_test += test as usize;
        self.path.push(name);
        f(self);
        self.path.pop();
        self.in_test -= test as usize;
    }
}

impl<'a> Visit<'a> for Visitor {
    fn visit_item_mod(&mut self, m: &'a syn::ItemMod) {
        self.test_range(&m.attrs, m);
        if m.content.is_some() {
            self.pub_item(&m.vis, &m.attrs, format!("mod {}", m.ident));
        }
        self.within(m.ident.to_string(), is_cfg_test(&m.attrs), |v| {
            syn::visit::visit_item_mod(v, m)
        });
    }

    fn visit_item_fn(&mut self, f: &'a syn::ItemFn) {
        self.test_range(&f.attrs, f);
        self.pub_item(&f.vis, &f.attrs, format!("fn {}", f.sig.ident));
        self.function(&f.sig.ident, Some(&f.vis), &f.sig, &f.block);
        self.within(f.sig.ident.to_string(), false, |v| {
            syn::visit::visit_item_fn(v, f)
        });
    }

    fn visit_item_impl(&mut self, i: &'a syn::ItemImpl) {
        self.test_range(&i.attrs, i);
        let ty = i.self_ty.to_token_stream().to_string().replace(' ', "");
        let name = match &i.trait_ {
            Some((_, p, _)) => {
                let t = p
                    .segments
                    .last()
                    .map(|s| s.ident.to_string())
                    .unwrap_or_default();
                format!("<{ty} as {t}>")
            }
            None => ty,
        };
        self.inherent.push(i.trait_.is_none());
        self.within(name, is_cfg_test(&i.attrs), |v| {
            syn::visit::visit_item_impl(v, i)
        });
        self.inherent.pop();
    }

    fn visit_impl_item_fn(&mut self, f: &'a syn::ImplItemFn) {
        if self.inherent.last().copied().unwrap_or(false) {
            let ty = self.path.last().cloned().unwrap_or_default();
            self.pub_item(&f.vis, &f.attrs, format!("fn {ty}::{}", f.sig.ident));
        }
        self.function(&f.sig.ident, Some(&f.vis), &f.sig, &f.block);
        self.within(f.sig.ident.to_string(), false, |v| {
            syn::visit::visit_impl_item_fn(v, f)
        });
    }

    fn visit_item_trait(&mut self, t: &'a syn::ItemTrait) {
        self.test_range(&t.attrs, t);
        self.pub_item(&t.vis, &t.attrs, format!("trait {}", t.ident));
        if matches!(t.vis, syn::Visibility::Public(_)) {
            for item in &t.items {
                if let syn::TraitItem::Fn(f) = item {
                    let vis = syn::Visibility::Public(Default::default());
                    self.pub_item(&vis, &f.attrs, format!("fn {}::{}", t.ident, f.sig.ident));
                }
            }
        }
        self.within(t.ident.to_string(), is_cfg_test(&t.attrs), |v| {
            syn::visit::visit_item_trait(v, t)
        });
    }

    fn visit_trait_item_fn(&mut self, f: &'a syn::TraitItemFn) {
        if let Some(body) = &f.default {
            self.function(&f.sig.ident, None, &f.sig, body);
        }
        syn::visit::visit_trait_item_fn(self, f);
    }

    fn visit_item_struct(&mut self, s: &'a syn::ItemStruct) {
        self.test_range(&s.attrs, s);
        self.pub_item(&s.vis, &s.attrs, format!("struct {}", s.ident));
    }

    fn visit_item_enum(&mut self, e: &'a syn::ItemEnum) {
        self.test_range(&e.attrs, e);
        self.pub_item(&e.vis, &e.attrs, format!("enum {}", e.ident));
    }

    fn visit_item_type(&mut self, t: &'a syn::ItemType) {
        self.pub_item(&t.vis, &t.attrs, format!("type {}", t.ident));
    }

    fn visit_item_const(&mut self, c: &'a syn::ItemConst) {
        self.test_range(&c.attrs, c);
        self.pub_item(&c.vis, &c.attrs, format!("const {}", c.ident));
        syn::visit::visit_item_const(self, c);
    }

    fn visit_item_static(&mut self, s: &'a syn::ItemStatic) {
        self.pub_item(&s.vis, &s.attrs, format!("static {}", s.ident));
        syn::visit::visit_item_static(self, s);
    }

    fn visit_item_macro(&mut self, m: &'a syn::ItemMacro) {
        self.test_range(&m.attrs, m);
        if m.attrs.iter().any(|a| a.path().is_ident("macro_export")) {
            let name = m.ident.as_ref().map(|i| i.to_string()).unwrap_or_default();
            let vis = syn::Visibility::Public(Default::default());
            self.pub_item(&vis, &m.attrs, format!("macro {name}"));
        }
    }

    fn visit_item_use(&mut self, u: &'a syn::ItemUse) {
        self.test_range(&u.attrs, u);
    }
}
