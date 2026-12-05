use crate::key::Key;
use crate::AreaBounds;
use crate::command::RawCommandExecutor;
use crate::command::transform::{Transform, TransformError};
use crate::error::{KeyedError, KeyedSnafu, QueryError};
use crate::geometry::Axis;
use crate::geometry::Sign::{Negative, Positive};
use crate::graph::Graph;
use crate::query::{Qry, StandardizableQuery, ToQuery};
use crate::resolve::QueryResolver;
use crate::surface::Surface;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::fmt::{Debug, Display, Formatter};
use geotm_macros::Key;

#[derive(Copy, Clone, Debug, Eq, PartialEq, Key, Serialize, Deserialize)]
pub struct SurfaceShape {
    pub gap: i32,
    pub bounds: AreaBounds,
}

impl SurfaceShape {
    pub fn new(gap: i32, bounds: AreaBounds) -> Self {
        Self { gap, bounds }
    }
}

impl Display for SurfaceShape {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Debug::fmt(self, f)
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

impl QueryResolver<Transform<Surface, SurfaceShape>> for Graph {
    type OutKey = Transform<Surface, SurfaceShape>;

    type ErrorDetail =
        QueryError<Surface, <Self as QueryResolver<Surface>>::ErrorDetail, TransformError>;

    fn resolve(
        &self,
        key: Transform<Surface, SurfaceShape>,
    ) -> Result<
        Qry<'_, Self::OutKey>,
        KeyedError<Transform<Surface, SurfaceShape>, Self::ErrorDetail>,
    > {
        (|| {
            Ok(self
                .to(Transform::new(
                    *self.resolve(key.target)?,
                    key.shape,
                ))
                .to_normalized()
                .to_validated()?)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl RawCommandExecutor<Transform<Surface, SurfaceShape>> for Graph {
    type Response = ();

    fn execute(&mut self, command: Transform<Surface, SurfaceShape>) -> Self::Response {
        let initial_bounds = self.bounds[command.target.as_ref()];
        let gap_changed = self.gaps.get_mut(command.target.as_ref()).unwrap() != &command.shape.gap;

        for axis in Axis::ALL {
            if gap_changed || initial_bounds[axis] != command.shape.bounds[axis] {
                self.transform_node(command.target.0, axis, command.shape.bounds[axis], command.shape.gap, Positive);
                println!("{axis} intermediate: {:#?}", self);
            }
        }

        if gap_changed {
            *self.gaps.get_mut(command.target.as_ref()).unwrap() = command.shape.gap;
        }
    }
}