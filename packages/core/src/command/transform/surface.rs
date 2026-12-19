use crate::command::transform::{InvertedBoundsSnafu, Transform, TransformError};
use crate::command::{Nil, UncheckedCommandExecutor};
use crate::error::{KeyedError, KeyedSnafu};
use crate::geometry::Axis;
use crate::geometry::Sign::{Negative, Positive};
use crate::graph::Graph;
use crate::surface::{Surface, SurfaceInformation};
use crate::{
    AddSurface, AreaBounds, AreaQuery, BoundedInformation, Cardinal, KeyResolver, QueryFactory,
    ShapeResolver, SidedQuery, SurfaceQuery, transform_key_resolver,
};
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("SurfaceShape({gap:?}, {bounds:?})")]
pub struct SurfaceShape {
    pub gap: i32,
    pub bounds: AreaBounds,
}

impl SurfaceShape {
    pub fn new(gap: i32, bounds: AreaBounds) -> Self {
        Self { gap, bounds }
    }
}

pub fn validate(
    shape: SurfaceShape,
) -> Result<SurfaceShape, KeyedError<SurfaceShape, TransformError>> {
    for axis in Axis::ALL {
        if shape.bounds[axis][Negative] > shape.bounds[axis][Positive] {
            InvertedBoundsSnafu
                .fail()
                .with_context(|_| KeyedSnafu { key: shape })?
        }
    }
    Ok(shape)
}

impl<C> ShapeResolver<Transform<Surface, SurfaceShape>> for C {
    type Resolved = Transform<Surface, SurfaceShape>;

    type Error =
        KeyedError<Transform<Surface, SurfaceShape>, KeyedError<SurfaceShape, TransformError>>;

    fn resolve_shape(
        &self,
        key: Transform<Surface, SurfaceShape>,
    ) -> Result<Self::Resolved, Self::Error> {
        Ok(Transform::new(
            key.target,
            validate(key.shape).with_context(|_| KeyedSnafu { key })?,
        ))
    }
}

// todo: transforming a surface should also cause a re-ordering of connections, but we only have code for tile connection refresh so far
impl UncheckedCommandExecutor<Transform<Surface, SurfaceShape>> for Graph {
    type Outcome = Nil;

    fn execute(&mut self, command: Transform<Surface, SurfaceShape>) -> Self::Outcome {
        let target = self.to(command.target);
        let initial_bounds = target.bounds();
        let old_gap_taxes = {
            let old_gap = target.gap();
            let result = if old_gap == command.shape.gap {
                None
            } else {
                target.to_interior().map(|interior| {
                    Axis::ALL.map(|axis| old_gap * interior.to_segments(axis).count() as i32)
                })
            };
            *self.gaps.get_mut(command.target.as_ref()).unwrap() = command.shape.gap;
            result
        };

        for (i, axis) in Axis::ALL.into_iter().enumerate() {
            if initial_bounds[axis] != command.shape.bounds[axis] || old_gap_taxes.is_some() {
                self.transform_node(
                    command.target.0,
                    axis,
                    command.shape.bounds[axis],
                    old_gap_taxes.map(|taxes| taxes[i]),
                    Positive,
                );
            }
        }

        for dir in Cardinal::ALL {
            // here we are just fixing ordering; surfaces are allowed to connect arbitrarily, but we still want them to be well ordered.
            self.refresh_surface_connections(*self.to(command.target).to_side(dir));
        }

        Nil
    }
}
