use crate::command::RawCommandExecutor;
use crate::command::transform::surface::SurfaceShape;
use crate::error::{KeyedError, QueryError};
use crate::graph::{Graph, NeighbourhoodGroup};
use crate::query::TryToQuery;
use crate::query::{Qry, ToQuery};
use crate::surface::Surface;
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
use std::fmt::Debug;

// todo: expand the concept of the guide to include both a line and an axis bounds?
/// A simple selection for injecting a new tile along a line.
/// It always results in space being subtracted from each of the selection's areas.
/// It has the loosest requirements: only that there is some non-zero area in the row/column around the line.
/// Unlike other selections, it will never expand the selection line.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("AddSurface({})")]
pub struct AddSurface(pub SurfaceShape);

impl TryToQuery<AddSurface> for Graph {
    type OutKey = AddSurface;

    type ErrorDetail = QueryError<AddSurface, !, !>;

    fn try_to(
        &self,
        key: AddSurface,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<AddSurface, Self::ErrorDetail>> {
        Ok(self.to(key))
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
