use crate::command::Command;
use crate::geometry::AreaBounds;
use crate::key::QueryKey;
use crate::query::{
    ElementInformation, Bounded, ElementKind, Information, Qry,
    Query, ToQuery,
};
use geotm_macros::QueryKey;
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
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, QueryKey, Command)]
pub struct Add<T, D, S>
where
    T: QueryKey,
    D: QueryKey,
    S: 'static + Copy + Clone + Debug + Eq + PartialEq + Serialize + DeserializeOwned + Display,
{
    #[serde(bound(deserialize = "D: QueryKey"))]
    pub destination: D,

    #[serde(bound(deserialize = "S: DeserializeOwned"))]
    pub shape: S,
    _phantom: PhantomData<T>,
}

impl<T, D, S> Display for Add<T, D, S>
where
    T: QueryKey,
    D: QueryKey,
    S: 'static + Copy + Clone + Debug + Eq + PartialEq + Serialize + DeserializeOwned + Display,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "AddTile({},{})", self.destination, self.shape)
    }
}

impl<T, D, S> Add<T, D, S>
where
    T: QueryKey,
    D: QueryKey,
    S: 'static + Copy + Clone + Debug + Eq + PartialEq + Serialize + DeserializeOwned + Display,
{
    pub fn new(destination: D, shape: S) -> Self {
        Self {
            destination,
            shape,
            _phantom: Default::default(),
        }
    }
}

impl<T, D, S> ElementInformation for Qry<'_, Add<T, D, S>>
where
    T: QueryKey,
    D: QueryKey,
    S: 'static + Copy + Clone + Debug + Eq + PartialEq + Serialize + DeserializeOwned + Display,
    Self: ToQuery<Query<D>: ElementInformation> + Information + Deref<Target = Add<T, D, S>>,
{
    fn kind(&self) -> ElementKind {
        self.to(self.destination).kind()
    }
}
