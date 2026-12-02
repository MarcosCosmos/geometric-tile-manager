use geotm_macros::{Encode, QueryKey};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fmt::{Debug, Display};
use uuid::Uuid;

pub trait QueryKey:
    Sized + Copy + Clone + Debug + Display + Eq + PartialEq + Serialize + DeserializeOwned
{
}

impl QueryKey for Uuid {}

/// a special empty struct to be used to fill out non-values in keys that kind of expect a value (mostly add surface)
#[derive(Copy, Clone, Default, Eq, PartialEq, Hash, Serialize, Deserialize, QueryKey, Encode)]
#[encode("N/A")]
pub struct Nil;

#[macro_export]
macro_rules! query_impl {
    ($(<$($generics:ident),*>)? $trait_type:ident<$($source:ty)|+> | $($extra_trait:ident<$($extra_source:ty)|+>)|+ for $dest:ident$(<$($dest_generics:ident),+>)? $(where $($clause:tt)+)?) => {
        query_impl!{$(<$($generics),*>)? $trait_type<$($source)|+> for $dest$(<$($dest_generics),+>)? $(where $($clause)+)?}
        query_impl!{$(<$($generics),*>)? $($extra_trait<$($extra_source)|+>)|+ for $dest$(<$($dest_generics),+>)? $(where $($clause)+)?}
    };
    ($(<$($generics:ident),*>)? $trait_type:ident<$source:ty | $($extra_source:ty)|+> for $dest:ident$(<$($dest_generics:ident),+>)? $(where $($clause:tt)+)?) => {
        query_impl!{$(<$($generics),*>)? $trait_type<$source> for $dest$(<$($dest_generics),+>)? $(where $($clause)+)?}
        query_impl!{$(<$($generics),*>)? $trait_type<$($extra_source)|+> for $dest$(<$($dest_generics),+>)? $(where $($clause)+)?}
    };
    ($(<$($generics:ident),*>)? From<$source:ty> for $dest:ident$(<$($dest_generics:ident),+>)? $(where $($clause:tt)+)?) => {
        impl<'a$($(,$generics)*)?> From<Qry<'a, $source>> for Qry<'a, $dest$(<$($dest_generics),+>)?> $(where $($clause)+)?
        {
            fn from(value: Qry<'a, $source>) -> Self {
                use std::ops::Deref;
                value.graph.to($dest$(::<$($dest_generics),+>)?::from(*(value.deref())))
            }
        }
    };
    ($(<$($generics:ident),*>)? TryFrom<$source:ty> for $dest:ident$(<$($dest_generics:ident),+>)? $(where $($clause:tt)+)?) => {
        impl<'a$($(,$generics)*)?> TryFrom<Qry<'a, $source>> for Qry<'a, $dest$(<$($dest_generics),+>)?> $(where $($clause)+)?
        {
            type Error = <$dest$(<$($dest_generics),+>)? as TryFrom<$source>>::Error;
            fn try_from(value: Qry<'a, $source>) -> Result<Self, Self::Error> {
                $dest$(::<$($dest_generics),+>)?::try_from(*value).map(|dest| value.graph.to(dest))
            }
        }
    };
}
pub(crate) use query_impl;
