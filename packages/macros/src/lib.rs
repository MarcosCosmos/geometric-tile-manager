use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::{ToTokens, quote};
use syn::{
    Data, DataStruct, DeriveInput, Fields, FieldsNamed, FieldsUnnamed, LitInt, LitStr, Type,
    parse_macro_input,
};

#[proc_macro_derive(QueryKey)]
pub fn query_key_derive(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    quote! {
        #[automatically_derived]
        impl #impl_generics QueryKey for #name #ty_generics #where_clause {
        }
    }
    .into()
}

#[proc_macro_derive(Encode, attributes(encode))]
pub fn encode_derive(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let fmt = input
        .attrs
        .iter()
        .find(|a| a.path().segments.len() == 1 && a.path().segments[0].ident == "encode")
        .map(|attr| {
            attr.parse_args::<LitStr>()
                .expect("Bad encode(\"...\") attribute: should be a string literal")
        })
        .expect("Missing required attribute encode(\"...\") for Display/Debug impl");

    fn map_fields<I>(iter: I, fmt: &LitStr) -> impl ToTokens
    where
        I: Iterator<Item = Fields>,
    {
        let result = iter.map(|field| match field {
            Fields::Named(FieldsNamed { named, .. }) => {
                let result = named
                    .iter()
                    .filter(|field| !matches!(&field.ty, Type::Path(path) if path.path.segments.last().is_some_and(|seg| seg.ident == "PhantomData")))
                    .map(|field| {
                        let name = field.ident.as_ref().unwrap();
                        quote! { #name=self.#name, }
                    });
                quote! {#(#result)*}
            },
            Fields::Unnamed(FieldsUnnamed { unnamed, .. }) =>
            {
                let result = unnamed.iter()
                .filter( | field| ! matches!( & field.ty,
                Type::Path(path) if path.path.segments.last().is_some_and( | seg| seg.ident == "PhantomData")))
                .enumerate()
                .map( | (i,
                _) | {
            let i = LitInt::new( & i.to_string(), Span::call_site());
            quote ! { self.# i, }
            });

                quote! {#(#result)*}

            },
            Fields::Unit => quote!{},
        });

        quote! {write!(f, #fmt, #(#result)*)}
    }

    let body = match input.data {
        Data::Struct(DataStruct { fields, .. }) => map_fields(std::iter::once(fields), &fmt),
        // Data::Enum(DataEnum { variants, .. }) => map_fields(variants.iter().flat_map(|variant| variant.fields)),
        _ => {
            panic!("This can only be derived on structs")
        }
    };
    quote! {
        #[automatically_derived]
        impl #impl_generics std::fmt::Display for #name #ty_generics #where_clause {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                #body
            }
        }
        #[automatically_derived]
        impl #impl_generics std::fmt::Debug for #name #ty_generics #where_clause {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                std::fmt::Display::fmt(self, f)
            }
        }
    }
    .into()
}

#[proc_macro_derive(NodeKey)]
pub fn node_key_derive(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    quote! {
        #[automatically_derived]
        impl #impl_generics NodeKey for #name #ty_generics #where_clause {
        }
    }
    .into()
}

#[proc_macro_derive(Command)]
pub fn command_derive(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    quote! {
        #[automatically_derived]
        impl #impl_generics Command for #name #ty_generics #where_clause {
        }
    }
    .into()
}

#[proc_macro_derive(ValidationError)]
pub fn validation_error_derive(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    quote! {
        #[automatically_derived]
        impl #impl_generics ValidationError for #name #ty_generics #where_clause {
        }
    }
    .into()
}
