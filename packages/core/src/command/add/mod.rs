use crate::command::Command;
use crate::key::{Key, SerialKey};

use crate::query::{Qry, ToQuery};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fmt::{Debug, Display, Formatter};
use std::marker::PhantomData;
use std::ops::Deref;

pub mod surface;
pub mod tile;

// todo: expand the concept of the guide to include both a line and an axis bounds?
/// A simple selection for injecting a new tile along a line.
/// It always results in space being subtracted from each of the selection's areas.
/// It has the loosest requirements: only that there is some non-zero area in the row/column around the line.
/// Unlike other selections, it will never expand the selection line.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Command)]
pub struct Add<T, D, S>
where
    T: Key,
    D: Key,
    S: Key,
{
    #[serde(bound(deserialize = "D: DeserializeOwned"))]
    pub destination: D,

    #[serde(bound(deserialize = "S: DeserializeOwned"))]
    pub shape: S,
    _phantom: PhantomData<T>,
}

impl<T, D, S> Display for Add<T, D, S>
where
    T: Key,
    D: Key,
    S: Key,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "AddTile({},{})", self.destination, self.shape)
    }
}

impl<T, D, S> Add<T, D, S>
where
    T: Key,
    D: Key,
    S: Key,
{
    pub fn new(destination: D, shape: S) -> Self {
        Self {
            destination,
            shape,
            _phantom: Default::default(),
        }
    }
}
