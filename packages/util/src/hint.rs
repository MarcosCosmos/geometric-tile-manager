use serde::{Deserialize, Serialize};
use serde::de::DeserializeOwned;
use geotm_macros::Shorthand;
use geotm_core::Auto;

/// Mostly a clone of Option that we can implement display for,
/// but it also maps semantically to [`geotm_core::Auto`] which similarly shadows `()`.
/// From/Into auto are provided for convenience.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[serde(from = "Option<T>")]
#[serde(into = "Option<T>")]
pub enum Hint<T> {

    #[fmt("?{}")]
    Maybe(#[serde(bound = "T: Clone + Serialize + DeserializeOwned")] T),
    #[fmt("*")]
    Auto,
}

impl <T> From<Auto> for Hint<T> {
    fn from(value: Auto) -> Self {
        Hint::Auto
    }
}

impl <T> From<Option<T>> for Hint<T> {
    fn from(value: Option<T>) -> Self {
        match value {
            Some(value) => Hint::Maybe(value),
            None => Hint::Auto,
        }
    }
}

impl <T> From<Hint<T>> for Option<T> {
    fn from(value: Hint<T>) -> Self {
        match value {
            Hint::Maybe(value) => Some(value) ,
            Hint::Auto => None,
        }
    }
}