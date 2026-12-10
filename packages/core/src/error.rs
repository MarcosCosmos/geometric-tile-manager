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
pub enum QueryError<T, U>
where
    T: Error + 'static,
    U: Error + 'static,
{
    Lookup {
        #[snafu(source(from(exact)))]
        source: T,
    },
    Validation {
        #[snafu(source(from(exact)))]
        source: U,
    },
}

#[derive(Debug, Snafu, ValidationError)]
#[snafu(visibility(pub(crate)))]
#[snafu(display("Wrong element kind. Expected {expected:?} but found {found:?}"))]
pub struct WrongKindError {
    expected: TypeId,
    found: TypeId,
}
