use std::any::TypeId;

use geotm_macros::ValidationError;
use snafu::Snafu;
use std::error::Error;
use std::fmt::{Debug, Display};

pub trait ValidationError: Error {}

impl ValidationError for ! {}

#[derive(Debug, Snafu)]
#[snafu(visibility(pub))]
#[snafu(display("Invalid key {key}"))]
pub struct KeyedError<K, E>
where
    K: Debug + Display + 'static,
    E: Error + 'static,
{
    key: K,
    source: E,
}

#[derive(Debug, Snafu)]
#[snafu(visibility(pub))]
pub enum QueryError<K, T, V>
where
    K: Debug + Display + 'static,
    T: Error + 'static,
    V: ValidationError + 'static,
{
    #[snafu(transparent)]
    Transitive { source: KeyedError<K, T> },
    #[snafu(transparent)]
    Invalid { source: V },
}

#[derive(Debug, Snafu, ValidationError)]
#[snafu(visibility(pub(crate)))]
#[snafu(display("Wrong element kind. Expected {expected:?} but found {found:?}"))]
pub struct WrongKindError {
    expected: TypeId,
    found: TypeId,
}
