use geotm_macros::Shorthand;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Some part of a command that should be automatically inferred
/// The main example of this in core is the shape for [`AddTile<Caret<Surface>, Auto>`](crate::AddTile),
/// where the shape has to be exactly that of containing surface.
#[derive(Copy, Clone, Default, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("*")]
pub struct Auto;

/// Mostly a clone of Option that we can implement display for,
/// but it also maps semantically to [`crate::Auto`] which similarly shadows `()`.
/// From/Into auto are provided for convenience.
#[derive(Copy, Clone, Default, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[serde(from = "Option<T>")]
#[serde(into = "Option<T>")]
pub enum Hint<T> {
    #[fmt("?{:?}")]
    Maybe(#[serde(bound = "T: Clone + Serialize + DeserializeOwned")] T),
    #[fmt("*")]
    #[default]
    Auto,
}

impl<T> From<Auto> for Hint<T> {
    fn from(_value: Auto) -> Self {
        Hint::Auto
    }
}

impl<T> From<Option<T>> for Hint<T> {
    fn from(value: Option<T>) -> Self {
        match value {
            Some(value) => Hint::Maybe(value),
            None => Hint::Auto,
        }
    }
}

impl<T> From<Hint<T>> for Option<T> {
    fn from(value: Hint<T>) -> Self {
        match value {
            Hint::Maybe(value) => Some(value),
            Hint::Auto => None,
        }
    }
}

/// A displayable version of ()
#[derive(Copy, Clone, Default, Eq, PartialEq, Serialize, Shorthand)]
#[fmt("\u{2205}")]
#[serde(from = "()")]
#[serde(into = "()")]
pub struct Nil;

impl From<()> for Nil {
    fn from(value: ()) -> Self {
        Nil
    }
}

impl From<Nil> for () {
    fn from(value: Nil) -> Self {
        ()
    }
}
