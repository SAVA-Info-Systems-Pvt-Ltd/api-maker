//! `#[boxed]`, on an `async fn` : its future is made on the heap, as `Pin<Box<dyn Future + Send>>`.
//!
//! The compiler compiles the body of an `async fn` where its future is polled, with the bodies of all it awaits : a large
//! function is compiled again for each module which awaits it, and again when anything it awaits changes. Behind
//! `dyn Future` its body is compiled once, in the module it is written in, and who awaits it holds a pointer to it.
//!
//! Each call allocates once more : for the way into a part of the engine (what answers a page, a route, each case of a
//! large match) and for what works on databases and files, never for what runs for each row or in each read of an API.

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as Tokens};
use quote::{format_ident, quote};
use syn::visit_mut::{self, VisitMut};
use syn::{
    Error, FnArg, GenericParam, ItemFn, Lifetime, Pat, ReceiverKind, ReturnType, TypeImplTrait, TypeReference,
    parse_quote,
};

/// Makes the future of an `async fn` on the heap : what the crate says.
#[proc_macro_attribute]
pub fn boxed(arguments: TokenStream, function: TokenStream) -> TokenStream {
    expand(&arguments.into(), function.into()).unwrap_or_else(Error::into_compile_error).into()
}

fn expand(arguments: &Tokens, function: Tokens) -> syn::Result<Tokens> {
    if !arguments.is_empty() {
        return Err(Error::new_spanned(arguments, "#[boxed] takes nothing"));
    }
    let mut function: ItemFn = syn::parse2(function)?;
    let sig = &mut function.sig;
    if sig.asyncness.take().is_none() {
        return Err(Error::new_spanned(sig.fn_token, "#[boxed] is for an async fn"));
    }
    if let Some(generic) = sig.generics.params.iter().find(|one| !matches!(one, GenericParam::Lifetime(_))) {
        return Err(Error::new_spanned(generic, "a generic function is compiled where it is called, #[boxed] or not"));
    }

    // Each reference of the arguments gets a lifetime with a name : the future lives as long as the shortest of them.
    let mut names = Lifetimes::default();
    let mut of_self = None;
    let mut moved = Vec::new();
    for (at, argument) in sig.inputs.iter_mut().enumerate() {
        match argument {
            FnArg::Receiver(receiver) => {
                match &mut receiver.kind {
                    ReceiverKind::Reference(_, lifetime, _) => {
                        lifetime.get_or_insert_with(|| names.new_one());
                        names.seen.extend(lifetime.clone());
                    }
                    ReceiverKind::Typed(_, kind) => names.visit_type_mut(kind),
                    // `self` itself.
                    _ => {}
                }
                of_self = names.seen.first().cloned();
            }
            FnArg::Typed(typed) => {
                names.visit_type_mut(&mut typed.ty);
                // An async fn holds each argument until it ends, one it does not use too.
                match &*typed.pat {
                    Pat::Ident(one) if one.by_ref.is_none() && one.subpat.is_none() => {
                        let (pattern, name) = (one, one.ident.clone());
                        moved.push(quote!(let #pattern = #name;));
                        *typed.pat = parse_quote!(#name);
                    }
                    pattern => {
                        let name = format_ident!("argument_{at}");
                        moved.push(quote!(let #name = #name; let #pattern = #name;));
                        *typed.pat = parse_quote!(#name);
                    }
                }
            }
        }
    }
    if let Some(generic) = names.generic {
        return Err(Error::new_spanned(generic, "a generic function is compiled where it is called, #[boxed] or not"));
    }
    let gives = match &mut sig.output {
        ReturnType::Default => quote!(()),
        ReturnType::Type(_, kind) => {
            // A reference it gives which names no lifetime : of `self`, else of the only one the arguments have.
            if let Some(from) = of_self.or_else(|| (names.seen.len() == 1).then(|| names.seen[0].clone())) {
                Given(from).visit_type_mut(kind);
            }
            quote!(#kind)
        }
    };

    let named = sig.generics.lifetimes().map(|one| one.lifetime.clone()).collect::<Vec<_>>();
    let bounds = &mut sig.generics.make_where_clause().predicates;
    for lifetime in names.made.iter().chain(&named) {
        bounds.push(parse_quote!(#lifetime: 'boxed));
    }
    for lifetime in names.made.into_iter().chain([Lifetime::new("'boxed", Span::call_site())]) {
        sig.generics.params.insert(0, parse_quote!(#lifetime));
    }
    sig.output = parse_quote!(
        -> ::std::pin::Pin<::std::boxed::Box<dyn ::std::future::Future<Output = #gives> + ::std::marker::Send + 'boxed>>
    );
    let body = &function.block.stmts;
    *function.block = parse_quote!({
        ::std::boxed::Box::pin(async move {
            #(#moved)*
            #(#body)*
        })
    });
    Ok(quote!(#function))
}

/// The lifetimes of the arguments : the ones without a name get one.
#[derive(Default)]
struct Lifetimes {
    made: Vec<Lifetime>,
    seen: Vec<Lifetime>,
    generic: Option<TypeImplTrait>,
}

impl Lifetimes {
    fn new_one(&mut self) -> Lifetime {
        let name = Lifetime::new(&format!("'argument_{}", self.made.len()), Span::call_site());
        self.made.push(name.clone());
        name
    }
}

impl VisitMut for Lifetimes {
    fn visit_type_reference_mut(&mut self, reference: &mut TypeReference) {
        if reference.lifetime.is_none() {
            reference.lifetime = Some(self.new_one());
        }
        visit_mut::visit_type_reference_mut(self, reference);
    }

    fn visit_lifetime_mut(&mut self, lifetime: &mut Lifetime) {
        if lifetime.ident == "_" {
            *lifetime = self.new_one();
        }
        if lifetime.ident != "static" {
            self.seen.push(lifetime.clone());
        }
    }

    fn visit_type_impl_trait_mut(&mut self, generic: &mut TypeImplTrait) {
        self.generic = Some(generic.clone());
    }

    // The references in the arguments of `fn(&T)` and of `dyn Fn(&T)` are theirs.
    fn visit_type_fn_ptr_mut(&mut self, _: &mut syn::TypeFnPtr) {}

    fn visit_parenthesized_generic_arguments_mut(&mut self, _: &mut syn::ParenthesizedGenericArguments) {}
}

/// Gives this lifetime to each one without a name.
struct Given(Lifetime);

impl VisitMut for Given {
    fn visit_type_reference_mut(&mut self, reference: &mut TypeReference) {
        reference.lifetime.get_or_insert_with(|| self.0.clone());
        visit_mut::visit_type_reference_mut(self, reference);
    }

    fn visit_lifetime_mut(&mut self, lifetime: &mut Lifetime) {
        if lifetime.ident == "_" {
            *lifetime = self.0.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(arguments: &Tokens, function: Tokens) -> String {
        expand(arguments, function).expect_err("refused").to_string()
    }

    #[test]
    fn what_it_can_not_box_is_refused() {
        assert!(
            refused(
                &quote!(),
                quote!(
                    fn one() {}
                )
            )
            .contains("for an async fn")
        );
        assert!(
            refused(
                &quote!(local),
                quote!(
                    async fn one() {}
                )
            )
            .contains("takes nothing")
        );
        assert!(
            refused(
                &quote!(),
                quote!(
                    async fn one<T>(of: T) {}
                )
            )
            .contains("generic")
        );
        assert!(
            refused(
                &quote!(),
                quote!(
                    async fn one(of: impl Send) {}
                )
            )
            .contains("generic")
        );
    }
}
