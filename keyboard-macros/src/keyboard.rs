//! Key-related attribute macros.
//!
//! - [`key`] takes an `impl<User: Keyboard> CustomKey<User> for KeyType` block.
//!   It removes `config_check` from the `CustomKey` impl, then emits a cloned
//!   `const impl ... KeyConfig<User>` containing only `config_check`.
//! - [`keymap`] validates a 3D keymap array (`[layer][row][key]`) and wraps it
//!   in a validated `Keymap`. It is used as `#[keymap(User)] [[...]]` inside the
//!   `#[progmem]` static initializer.

use proc_macro::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::{Expr, ImplItem, ItemImpl, Type, parse_macro_input, spanned::Spanned};

fn is_config_check(item: &ImplItem) -> bool {
    matches!(item, ImplItem::Fn(fun) if fun.sig.ident == "config_check")
}

pub fn key_impl(_args: TokenStream, input: TokenStream) -> TokenStream {
    let mut custom = parse_macro_input!(input as ItemImpl);
    let Some((_, mut config_path, _)) = custom.trait_.clone() else {
        return syn::Error::new(
            proc_macro2::Span::call_site(),
            "#[key] must be used on an `impl ... CustomKey<User> for ...` block",
        )
        .into_compile_error()
        .into();
    };
    if let Some(segment) = config_path.segments.last_mut() {
        segment.ident = format_ident!("KeyConfig");
    }

    let config_items: Vec<_> = custom
        .items
        .iter()
        .filter(|item| is_config_check(item))
        .cloned()
        .collect();
    custom.items.retain(|item| !is_config_check(item));

    let (impl_generics, _, where_clause) = custom.generics.split_for_impl();
    let attrs = &custom.attrs;
    let self_ty = &custom.self_ty;
    quote! {
        #custom

        #(#attrs)*
        const impl #impl_generics #config_path for #self_ty #where_clause {
            #(#config_items)*
        }
    }
    .into()
}

pub fn keymap_impl(args: TokenStream, input: TokenStream) -> TokenStream {
    let user = parse_macro_input!(args as Type);
    let expr = parse_macro_input!(input as Expr);

    let Expr::Array(layers) = &expr else {
        return syn::Error::new(
            expr.span(),
            "keymap configuration check: the keymap must be a `[layer][row][key]` array literal",
        )
        .into_compile_error()
        .into();
    };

    let mut arms = Vec::new();
    let mut checks = Vec::new();
    for (layer_idx, layer) in layers.elems.iter().enumerate() {
        let Expr::Array(rows) = layer else {
            return syn::Error::new(
                layer.span(),
                "keymap configuration check: each layer must be an array of rows",
            )
            .into_compile_error()
            .into();
        };
        for (row_idx, row) in rows.elems.iter().enumerate() {
            let Expr::Array(keys) = row else {
                return syn::Error::new(
                    row.span(),
                    "keymap configuration check: each row must be an array of keys",
                )
                .into_compile_error()
                .into();
            };
            for (col_idx, key) in keys.elems.iter().enumerate() {
                // The declaration coordinates are the keymap coordinates: no
                // hand split, no offset, the array literal is used as-is for
                // both the check and the runtime storage.
                arms.push(quote_spanned! {key.span()=>
                    (#layer_idx, #row_idx, #col_idx) => {
                        match omk::keymap::run_config_check::<#user, _, _>(
                            #key,
                            self,
                            logical,
                        ) {
                            Ok(()) => (),
                            Err(message) => panic!("{}", message),
                        }
                    }
                });
                checks.push(quote_spanned! {key.span()=>
                    {
                        let pos = omk::keymap::KeyPos {
                            layer: #layer_idx,
                            row: #row_idx,
                            col: #col_idx,
                        };
                        __OmkKeymapConfigCheckCtx.check_key(pos, pos);
                    }
                });
            }
        }
    }

    quote! {
        {
            const _: () = {
                const config_check: () = {
                    use omk::keymap::KeyContext as _;

                    struct __OmkKeymapConfigCheckCtx;

                    const impl omk::keymap::KeyContext<#user>
                        for __OmkKeymapConfigCheckCtx
                    {
                        fn check_key(
                            &self,
                            at: omk::keymap::KeyPos,
                            logical: omk::keymap::KeyPos,
                        ) {
                            match (at.layer, at.row, at.col) {
                                #(#arms)*
                                _ => panic!("no key at the requested keymap position"),
                            }
                        }
                    }

                    #(#checks)*
                };

                config_check;
            };

            unsafe { omk::keymap::Keymap::<#user>::new_unchecked(#expr) }
        }
    }
    .into()
}
