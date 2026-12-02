use crate::command::RawCommandExecutor;
use crate::command::add::Add;
use crate::command::transform::{Transform, TransformError};
use crate::context::QueryContext;
use crate::error::{KeyedError, KeyedSnafu, QueryError};
use crate::graph::{Graph, NeighbourhoodGroup};
use crate::key::Nil;
use crate::query::{Bounded, Qry, Standardisation, ToQuery};
use crate::surface::{Surface, SurfaceGeometry};
use snafu::ResultExt;
use crate::area::Area;
use crate::geometry::{Axis, Cardinal, Sign};
use crate::geometry::Sign::{Negative, Positive};

impl Standardisation for Qry<'_, Transform<Surface, SurfaceGeometry>> {
    type Error = TransformError;

    fn to_normalized(mut self) -> Self {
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

impl QueryContext<Transform<Surface, SurfaceGeometry>> for Graph {
    type OutKey = Transform<Surface, SurfaceGeometry>;

    type ErrorDetail = QueryError<
        Surface,
        <Self as QueryContext<Surface>>::ErrorDetail,
        TransformError,
    >;

    fn resolve(
        &self,
        key: Transform<Surface, SurfaceGeometry>,
    ) -> Result<
        Qry<'_, Self::OutKey>,
        KeyedError<Transform<Surface, SurfaceGeometry>, Self::ErrorDetail>,
    > {
        (|| {
            Ok(self
                .to(Transform::new(*self.resolve(key.target)?, key.axis, key.shape))
                .to_normalized()
                .to_validated()?)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl RawCommandExecutor<Transform<Surface, SurfaceGeometry>> for Graph {
    type Response = ();

    fn execute(&mut self, command: Transform<Surface, SurfaceGeometry>) -> Self::Response {
        let initial_bounds = self.bounds[command.target.as_ref()];
        let gap = self.gaps.get_mut(command.target.as_ref()).unwrap();
        let gap_changed = if gap != &command.shape.gap {
            *gap = command.shape.gap;
            true
        } else {
            false
        };

        for axis in Axis::ALL {
            if gap_changed || initial_bounds[axis] != command.shape.bounds[axis] {
                self.transform_node(command.target.0, axis, command.shape.bounds[axis], Positive);
            }
        }
    }
}
