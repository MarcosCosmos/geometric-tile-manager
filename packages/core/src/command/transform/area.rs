use crate::area::{Area, AreaQuery};
use crate::command::transform::{
    IncompatibleSurroundingsSnafu, InsufficientSpaceSnafu, InvertedBoundsSnafu, MalformedSnafu,
    Transform, TransformError, TransformQuery, TransformSurroundings,
};
use crate::command::{Nil, UncheckedCommandExecutor};
use crate::error::{KeyedError, KeyedSnafu};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{AreaBounds, Cardinal, Sign};
use crate::graph::Graph;
use crate::iter::IterableQuery;
use crate::line::LineQuery;
use crate::query::{BoundedInformation, GroupInformation, Qry, Query, SidedQuery};
use crate::surface::SurfaceInformation;
use crate::{Axis, AxisBounds, InteriorQuery, QueryFactory, ShapeResolver};
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("AxisShape({axis:?}, {bounds:?})")]
pub struct AxisShape {
    pub axis: Axis,
    pub bounds: AxisBounds,
}

impl AxisShape {
    pub fn new(axis: Axis, bounds: AxisBounds) -> Self {
        Self { axis, bounds }
    }
}

pub trait GapBoundedQuery<B> {
    fn gapped_bounds(&self) -> B;
}

// impl<'a, K> GapBoundedQuery<AxisBounds> for Qry<'a, K>
// where
//     Self: Copy + BoundedInformation<LineBounds> + InteriorQuery<Kinds=Qryz<'a>>,
// {
//     fn gapped_bounds(&self) -> AxisBounds {
//         let mut result = self.bounds().axis_bounds;
//         for sign in Sign::ALL {
//             let surface = self.to_surface();
//             result[sign] += sign * surface.gap();
//         }
//         result
//     }
// }

impl TransformQuery for Qry<'_, Transform<Area, AxisShape>> {
    fn surroundings(&self) -> Option<TransformSurroundings> {
        let target = self.to(self.target);
        let initial_bounds = target.bounds()[self.shape.axis];

        let [maybe_neg, maybe_pos] = Sign::ALL.map(|sign| {
            if self.shape.bounds[sign] == initial_bounds[sign] {
                None
            } else {
                target
                    .to_side(Cardinal::new(self.shape.axis, sign))
                    .to_parallel_opposing()
                    .map(|start| {
                        start
                            .to_area(|iter| iter.last())
                            .unwrap()
                            .to_segmented(self.shape.axis)
                    })
            }
        });

        TransformSurroundings::new(maybe_neg, maybe_pos)
    }

    fn initial_bounds(&self) -> AreaBounds {
        self.to(self.target).bounds()
    }

    fn axis(&self) -> Axis {
        self.shape.axis
    }
}

impl<C> ShapeResolver<Transform<Area, AxisShape>> for C
where
    Self: QueryFactory,
{
    type Resolved = Transform<Area, AxisShape>;
    type Error = KeyedError<Transform<Area, AxisShape>, TransformError>;

    fn resolve_shape(
        &self,
        key: Transform<Area, AxisShape>,
    ) -> Result<Self::Resolved, Self::Error> {
        (|| {
            if key.shape.bounds[Negative] > key.shape.bounds[Positive] {
                InvertedBoundsSnafu.fail()?
            }
            let mut target = self.to(key.target);

            let initial_bounds = self.to(key).initial_bounds()[key.shape.axis];
            for sign in Sign::ALL {
                if key.shape.bounds[sign] != initial_bounds[sign] {
                    let direction = Cardinal::new(key.shape.axis, sign);
                    // todo: this can probably be improved by outscanning in a more complex way but for now it's not that important.
                    if let Some(updated_side) = target.to_side(direction).to_parallel_opposable() {
                        target = target.with_side(*updated_side);
                    }
                }
            }
            // we actually only need the non-transformed lines to be well connected and the transform axis to be non-inverted
            if !target.has_valid_bounds() || !Sign::ALL.into_iter().all(|sign| {
                target
                    .to_side(Cardinal::new(!key.shape.axis, sign))
                    .is_connected()
            })
            {
                MalformedSnafu.fail()?
            };

            for sign in Sign::ALL {
                if key.shape.bounds[sign] != initial_bounds[sign] {
                    if let Some(start) = target
                        .to_side(Cardinal::new(key.shape.axis, sign))
                        .to_parallel_opposing()
                        && let Some(end) = start.to_siblings(sign).last()
                    {
                        debug_assert_eq!(end.direction, !start.direction);
                        let end_location = end.bounds().side_location;
                        match sign {
                            Negative if key.shape.bounds[sign] >= end_location => {}
                            Positive if key.shape.bounds[sign] <= end_location => {}
                            _ => InsufficientSpaceSnafu.fail()?,
                        }
                    } else {
                        IncompatibleSurroundingsSnafu.fail()?
                    }
                }
            }

            Ok(Transform {
                target: *target,
                ..key
            })
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl UncheckedCommandExecutor<Transform<Area, AxisShape>> for Graph {
    type Outcome = Nil;

    fn execute(&mut self, command: Transform<Area, AxisShape>) -> Self::Outcome {
        let mut surrounding_area = command.target;
        let total_bounds = self.to(command).total_bounds()[command.shape.axis];
        let gap = self.to(command.target).to_surface().gap();
        if let Some(surroundings) = self.to(command).surroundings() {
            for sign in Sign::ALL {
                if let Some(part) = surroundings.part(sign) {
                    let area = self.to(part.area());
                    let old_bounds = area.bounds()[command.shape.axis];
                    let mut new_bounds = old_bounds;
                    new_bounds[!sign] = (!sign).select(
                        total_bounds[sign],
                        command.shape.bounds[sign] + (sign * gap),
                    );
                    self.transform_area(part, new_bounds, None, Positive);
                    let area = self.to(part.area());
                    surrounding_area = *self
                        .to(surrounding_area)
                        .with_side(*area.to_side(Cardinal::new(command.shape.axis, sign)));
                }
            }
        };
        self.transform_area(
            &self.to(command.target).to_segmented(command.shape.axis),
            command.shape.bounds,
            None,
            Positive,
        );
        for sign in Sign::ALL {
            let cross_side = self
                .to(surrounding_area)
                .to_side(Cardinal::new(!command.shape.axis, sign));
            if let Some(cross_opposing) = cross_side.to_all_opposing() {
                self.refresh_tile_connections(*cross_side, *cross_opposing);
            }
        }

        Nil
    }
}
