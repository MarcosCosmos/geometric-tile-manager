use crate::command::RawCommandExecutor;
use crate::command::transform::{Transform, TransformError};
use crate::error::{KeyedError, KeyedSnafu, QueryError};
use crate::geometry::Axis;
use crate::geometry::Sign::{Negative, Positive};
use crate::graph::Graph;
use crate::query::TryToQuery;
use crate::query::{Qry, StandardizableQuery, ToQuery};
use crate::surface::Surface;
use crate::{AreaBounds, Cardinal, SidedQuery, Sign};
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

impl StandardizableQuery for Qry<'_, Transform<Surface, SurfaceShape>> {
    type Error = TransformError;

    fn to_normalized(self) -> Self {
        self
    }

    fn to_validated(self) -> Result<Self, TransformError> {
        for axis in Axis::ALL {
            if self.shape.bounds[axis][Negative] > self.shape.bounds[axis][Positive] {
                Err(TransformError::InvertedBounds)?
            }
        }

        Ok(self)
    }
}

impl TryToQuery<Transform<Surface, SurfaceShape>> for Graph {
    type OutKey = Transform<Surface, SurfaceShape>;

    type ErrorDetail =
        QueryError<Surface, <Self as TryToQuery<Surface>>::ErrorDetail, TransformError>;

    fn try_to(
        &self,
        key: Transform<Surface, SurfaceShape>,
    ) -> Result<
        Qry<'_, Self::OutKey>,
        KeyedError<Transform<Surface, SurfaceShape>, Self::ErrorDetail>,
    > {
        (|| {
            Ok(self
                .to(Transform::new(*self.try_to(key.target)?, key.shape))
                .to_normalized()
                .to_validated()?)
        })()
        .with_context(|_| KeyedSnafu { key })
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
