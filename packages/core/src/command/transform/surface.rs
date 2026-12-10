use crate::command::RawCommandExecutor;
use crate::command::transform::{InvertedBoundsSnafu, Transform, TransformError};
use crate::error::{KeyedError, KeyedSnafu, LookupSnafu, QueryError, ValidationSnafu};
use crate::geometry::Axis;
use crate::geometry::Sign::{Negative, Positive};
use crate::graph::Graph;
use crate::query::{Qry, StandardizableQuery, ToQuery};
use crate::query::{Query, TryToQuery};
use crate::surface::Surface;
use crate::{AddSurface, AreaBounds, Cardinal, SidedQuery};
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::fmt::Debug;

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("SurfaceShape({gap}, {bounds})")]
pub struct SurfaceShape {
    pub gap: i32,
    pub bounds: AreaBounds,
}

impl SurfaceShape {
    pub fn new(gap: i32, bounds: AreaBounds) -> Self {
        Self { gap, bounds }
    }
}

impl StandardizableQuery for Qry<'_, SurfaceShape> {
    type Error = KeyedError<SurfaceShape, TransformError>;

    fn to_normalized(self) -> Self {
        self
    }

    fn to_validated(self) -> Result<Self, Self::Error> {
        for axis in Axis::ALL {
            if self.bounds[axis][Negative] > self.bounds[axis][Positive] {
                InvertedBoundsSnafu
                    .fail()
                    .with_context(|_| KeyedSnafu { key: *self })?
            }
        }

        Ok(self)
    }
}

impl<'a> StandardizableQuery for Qry<'a, Transform<Surface, SurfaceShape>> {
    type Error = KeyedError<
        Transform<Surface, SurfaceShape>,
        <Qry<'a, SurfaceShape> as StandardizableQuery>::Error,
    >;

    fn to_normalized(mut self) -> Self {
        self.shape = *self.to(self.shape).to_normalized();
        self
    }

    fn to_validated(self) -> Result<Self, Self::Error> {
        self.to(self.shape)
            .to_validated()
            .with_context(|_| KeyedSnafu { key: *self })?;
        Ok(self)
    }
}

// todo: transforming a surface should also cause a re-ordering of connections, but we only have code for tile connection refresh so far
impl RawCommandExecutor<Transform<Surface, SurfaceShape>> for Graph {
    type Outcome = ();

    fn execute(&mut self, command: Transform<Surface, SurfaceShape>) -> Self::Outcome {
        let initial_bounds = self.bounds[command.target.as_ref()];
        let gap_changed = self.gaps.get_mut(command.target.as_ref()).unwrap() != &command.shape.gap;

        for axis in Axis::ALL {
            if gap_changed || initial_bounds[axis] != command.shape.bounds[axis] {
                self.transform_node(
                    command.target.0,
                    axis,
                    command.shape.bounds[axis],
                    command.shape.gap,
                    Positive,
                );
            }
        }

        for dir in Cardinal::ALL {
            // here we we are just fixing ordering; surfaces are allowed to connect arbitrarily, but we still want them to be well ordered.
            self.refresh_surface_connections(*self.to(command.target).to_side(dir));
        }

        if gap_changed {
            *self.gaps.get_mut(command.target.as_ref()).unwrap() = command.shape.gap;
        }
    }
}
