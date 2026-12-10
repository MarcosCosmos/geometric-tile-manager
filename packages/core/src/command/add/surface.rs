use crate::command::RawCommandExecutor;
use crate::command::transform::surface::SurfaceShape;
use crate::error::{KeyedError, KeyedSnafu, QueryError};
use crate::graph::{Graph, NeighbourhoodGroup};
use crate::query::{Qry, ToQuery};
use crate::query::{Query, TryToQuery};
use crate::surface::Surface;
use crate::{StandardizableQuery, Tile};
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::fmt::Debug;

// todo: expand the concept of the guide to include both a line and an axis bounds?
/// A simple selection for injecting a new tile along a line.
/// It always results in space being subtracted from each of the selection's areas.
/// It has the loosest requirements: only that there is some non-zero area in the row/column around the line.
/// Unlike other selections, it will never expand the selection line.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("AddSurface({})")]
pub struct AddSurface(pub SurfaceShape);

impl<'a> StandardizableQuery for Qry<'a, AddSurface> {
    type Error = KeyedError<AddSurface, <Qry<'a, SurfaceShape> as StandardizableQuery>::Error>;

    fn to_normalized(mut self) -> Self {
        self.0 = *self.to(self.0).to_normalized();
        self
    }

    fn to_validated(self) -> Result<Self, Self::Error> {
        self.to(self.0)
            .to_validated()
            .with_context(|_| KeyedSnafu { key: *self })?;
        Ok(self)
    }
}

impl TryToQuery<AddSurface> for Graph {
    type OutKey = AddSurface;

    type Error = <Qry<'static, AddSurface> as StandardizableQuery>::Error;

    fn try_to(&self, key: AddSurface) -> Result<Qry<Self::OutKey>, Self::Error> {
        Ok(self.to(key).to_normalized().to_validated()?)
    }
}

impl RawCommandExecutor<AddSurface> for Graph {
    type Outcome = Surface;

    fn execute(&mut self, command: AddSurface) -> Self::Outcome {
        let id = Self::new_id();
        self.bounds.insert(id, command.0.bounds);
        self.gaps.insert(id, command.0.gap);
        self.surface_neighbourhoods
            .insert(id, NeighbourhoodGroup::new());
        self.sentinel_neighbourhoods
            .insert(id, NeighbourhoodGroup::new());
        Surface(id)
    }
}
