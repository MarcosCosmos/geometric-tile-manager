use crate::command::UncheckedCommandExecutor;
use crate::command::transform::surface::{validate, SurfaceShape};
use crate::error::{KeyedError, KeyedSnafu};
use crate::graph::{Graph, NeighbourhoodGroup};
use crate::query::KeyResolver;
use crate::query::{Qry, Query, QueryKinds};
use crate::surface::Surface;
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::error::Error;
use crate::command::transform::{InvertedBoundsSnafu, TransformError};

// todo: expand the concept of the guide to include both a line and an axis bounds?
/// A simple selection for injecting a new tile along a line.
/// It always results in space being subtracted from each of the selection's areas.
/// It has the loosest requirements: only that there is some non-zero area in the row/column around the line.
/// Unlike other selections, it will never expand the selection line.
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("AddSurface({:?})")]
pub struct AddSurface(pub SurfaceShape);

impl<C> KeyResolver<AddSurface> for C
where
{
    type Resolved = AddSurface;

    type Error = KeyedError<AddSurface, KeyedError<SurfaceShape, TransformError>>;

    fn resolve(&self, key: AddSurface) -> Result<Self::Resolved, Self::Error> {
        Ok(AddSurface(validate(key.0).with_context(|_| KeyedSnafu { key })?))
    }
}

impl UncheckedCommandExecutor<AddSurface> for Graph {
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
