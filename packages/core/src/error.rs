use std::any::TypeId;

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
pub enum EithErr<T, U>
where
    T: Error + 'static,
    U: Error + 'static,
{
    Left {
        #[snafu(source(from(exact)))]
        source: T,
    },
    Right {
        #[snafu(source(from(exact)))]
        source: U,
    },
}

#[derive(Debug, Snafu)]
#[snafu(visibility(pub(crate)))]
#[snafu(display("Wrong element kind. Expected {expected:?} but found {found}"))]
pub struct WrongKindError<T>
where
    T: Display + Debug,
{
    expected: TypeId,
    found: T,
}
