use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::{quote, ToTokens};
use syn::punctuated::Punctuated;
use syn::token::Comma;
use syn::{parse_macro_input, Data, DataEnum, DataStruct, DeriveInput, Field, Fields, FieldsNamed, FieldsUnnamed, LitInt, LitStr, Type, WhereClause, WherePredicate, PredicateType, TypePath, Path, PathSegment, TypeParamBound};

#[proc_macro_derive(Encode, attributes(encode))]
pub fn encode_derive(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    fn skip_phantom(fields: &Punctuated<Field, Comma>) -> impl Iterator<Item = &Field> {
        fields
            .iter()
            .filter(|field| !matches!(&field.ty, Type::Path(path) if path.path.segments.last().is_some_and(|seg| seg.ident == "PhantomData")))
    }

    let global_fmt = input
        .attrs
        .iter()
        .find(|a| a.path().segments.len() == 1 && a.path().segments[0].ident == "encode")
        .map(|attr| {
            attr.parse_args::<LitStr>()
                .expect("Bad encode(\"...\") attribute: should be a string literal")
        });

    let body = match input.data {
        Data::Struct(DataStruct { fields, .. }) => {
            let fmt = global_fmt.expect("Missing required attribute encode(\"...\")");
            let result = match &fields {
                Fields::Named(FieldsNamed { named, .. }) => {
                    let result = skip_phantom(named).map(|field| {
                        let name = field.ident.as_ref().unwrap();
                        quote! { #name=self.#name, }
                    });
                    quote! {#(#result)*}
                }
                Fields::Unnamed(FieldsUnnamed { unnamed, .. }) => {
                    let result = skip_phantom(unnamed).enumerate().map(|(i, _)| {
                        let i = LitInt::new(&i.to_string(), Span::call_site());
                        quote! { self.#i, }
                    });
                    quote! {#(#result)*}
                }
                Fields::Unit => quote! {},
            };

            quote! {write!(f, #fmt, #result)}
        }
        Data::Enum(DataEnum { variants, .. }) => {
            let parts = variants.into_iter().map(|variant|  {
                let variant_ident = variant.ident;
                let local_fmt = variant.attrs.iter()
                    .find(|a| a.path().segments.len() == 1 && a.path().segments[0].ident == "encode")
                    .map(|attr| {
                        attr.parse_args::<LitStr>()
                            .expect("Bad encode(\"...\") attribute: should be a string literal")
                    });
                let fmt = local_fmt.as_ref().or(global_fmt.as_ref())
                    .unwrap_or_else(|| panic!("Variant {} is missing required attribute encode(\"...\") (a root attribute is allowed if compatible)", variant_ident));
                let field_list = match &variant.fields {
                    Fields::Named(FieldsNamed { named, .. } ) => {
                        let fields = named.iter().map(|field| {
                            let ident = field.ident.as_ref().unwrap();
                            quote!{#ident,}
                        });
                        quote!{ #(#fields)* }
                    },
                    Fields::Unnamed(FieldsUnnamed { unnamed, .. }) => {
                        let fields = (b'a'..=b'z').take(skip_phantom(unnamed).count()).map(|l| {
                            let l = quote::format_ident!("__{}", l as char);
                            quote! {#l,}
                        });
                        quote! { #(#fields)* }
                    },
                    Fields::Unit => quote!{
                        Ok(())
                    },
                };
                quote! {
                    #name::#variant_ident(#field_list) => {
                        write!(f, #fmt, #field_list)
                    },
                }
            });
            quote! {
                match self {
                    #(#parts)*
                }
            }
        }
        _ => {
            panic!("Encode can only be derived on structs and enums.")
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


#[proc_macro_derive(Key)]
pub fn key_derive(input: TokenStream) -> TokenStream {
    let mut input = parse_macro_input!(input as DeriveInput);
    let name = input.ident;
    input.generics.make_where_clause();
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let mut where_clause = match where_clause {
        Some(clause) => clause.clone(),
        None => WhereClause {
            where_token: Default::default(),
            predicates: Punctuated::new(),
        },
    };
    for param in input.generics.type_params() {

        where_clause.predicates.push(WherePredicate::Type(PredicateType{
            attrs: vec![],
            lifetimes: None,
            bounded_ty: Type::Path(TypePath {
                attrs: vec![],
                qself: None,
                path: Path {
                    leading_colon: None,
                    segments: std::iter::once(PathSegment {
                        ident: param.ident.clone(),
                        arguments: Default::default(),
                    }).collect(),
                }
            }),
            colon_token: Default::default(),
            bounds: std::iter::once::<TypeParamBound>(TypeParamBound::Verbatim(quote::format_ident!("Key").into_token_stream())).collect(),
        }));
    }
    quote! {
        #[automatically_derived]
        impl #impl_generics Key for #name #ty_generics #where_clause {
        }
    }
        .into()
}

// #[proc_macro_derive(SerialKey)]
// pub fn serial_key_derive(input: TokenStream) -> TokenStream {
//     let mut input = parse_macro_input!(input as DeriveInput);
//     let name = input.ident;
//     input.generics.make_where_clause();
//     let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
//     let mut where_clause = match where_clause {
//         Some(clause) => clause.clone(),
//         None => WhereClause {
//             where_token: Default::default(),
//             predicates: Punctuated::new(),
//         },
//     };
//     for param in input.generics.type_params() {
// 
//         where_clause.predicates.push(WherePredicate::Type(PredicateType{
//             attrs: vec![],
//             lifetimes: None,
//             bounded_ty: Type::Path(TypePath {
//                 attrs: vec![],
//                 qself: None,
//                 path: Path {
//                     leading_colon: None,
//                     segments: std::iter::once(PathSegment {
//                         ident: param.ident.clone(),
//                         arguments: Default::default(),
//                     }).collect(),
//                 }
//             }),
//             colon_token: Default::default(),
//             bounds: std::iter::once::<TypeParamBound>(TypeParamBound::Verbatim(quote::format_ident!("Key").into_token_stream())).collect(),
//         }));
//     }
//     quote! {
//         #[automatically_derived]
//         impl #impl_generics SerialKey for #name #ty_generics #where_clause {
//         }
//     }
//         .into()
// }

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
