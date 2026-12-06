use std::fmt::{Debug, Display, Formatter};
use serde::{Deserialize, Serialize};
use geotm_macros::Encode;
use crate::command::RawCommandExecutor;
use crate::command::transform::surface::SurfaceShape;
use crate::error::{KeyedError, QueryError};
use crate::graph::{Graph, NeighbourhoodGroup};
use crate::query::{Qry, ToQuery};
use crate::resolve::QueryResolver;
use crate::surface::Surface;

// todo: expand the concept of the guide to include both a line and an axis bounds?
/// A simple selection for injecting a new tile along a line.
/// It always results in space being subtracted from each of the selection's areas.
/// It has the loosest requirements: only that there is some non-zero area in the row/column around the line.
/// Unlike other selections, it will never expand the selection line.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Encode)]
#[encode("AddSurface({})")]
pub struct AddSurface
{
    pub shape: SurfaceShape,
}

impl AddSurface {
    pub fn new(shape: SurfaceShape) -> Self {
        Self { shape }
    }
}

impl QueryResolver<AddSurface> for Graph {
    type OutKey = AddSurface;

    type ErrorDetail = QueryError<AddSurface, !, !>;

    fn resolve(
        &self,
        key: AddSurface,
    ) -> Result<
        Qry<'_, Self::OutKey>,
        KeyedError<AddSurface, Self::ErrorDetail>,
    > {
        Ok(self.to(key))
    }
}

impl RawCommandExecutor<AddSurface> for Graph {
    type Outcome = Surface;

    fn execute(&mut self, command: AddSurface) -> Self::Outcome {
        let id = Self::new_id();
        self.bounds.insert(id, command.shape.bounds);
        self.gaps.insert(id, command.shape.gap);
        self.surface_neighbourhoods
            .insert(id, NeighbourhoodGroup::new());
        self.sentinel_neighbourhoods
            .insert(id, NeighbourhoodGroup::new());
        Surface(id)
    }
}
