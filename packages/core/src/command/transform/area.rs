use crate::key::Key;
use std::fmt::{Debug, Display, Formatter};
use serde::{Deserialize, Serialize};
use crate::area::{Area, AreaQuery};
use crate::command::RawCommandExecutor;
use crate::command::transform::{Transform, TransformError, TransformQuery, TransformSurroundings};
use crate::error::{KeyedError, KeyedSnafu, QueryError};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{AreaBounds, Cardinal, Sign};
use crate::graph::Graph;
use crate::iter::IterableQuery;
use crate::resolve::QueryResolver;

use crate::line::LineQuery;
use crate::query::{BoundedQuery, GroupInformation, Qry, StandardizableQuery, ToQuery};
use snafu::ResultExt;
use geotm_macros::Key;
use crate::{Axis, AxisBounds, InteriorQuery};

#[derive(Copy, Clone, Debug, Eq, PartialEq, Key, Serialize, Deserialize)]
pub struct AxisShape {
    pub axis: Axis,
    pub bounds: AxisBounds,
}

impl AxisShape {
    pub fn new(axis: Axis, bounds: AxisBounds) -> Self {
        Self { axis, bounds }
    }
}

impl Display for AxisShape {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Debug::fmt(self, f)
    }
}
impl BoundedQuery<AreaBounds> for Qry<'_, Transform<Area, AxisShape>> {
    fn bounds(&self) -> AreaBounds {
        self.to(self.target).bounds()
    }
}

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
                    .to_opposing()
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
}

impl StandardizableQuery for Qry<'_, Transform<Area, AxisShape>> {
    type Error = TransformError;

    fn to_normalized(mut self) -> Self {
        let mut target = self.to(self.target);

        let initial_bounds = self.bounds()[self.shape.axis];
        for sign in Sign::ALL {
            if self.shape.bounds[sign] != initial_bounds[sign] {
                let direction = Cardinal::new(self.shape.axis, sign);
                // todo: this can probably be improved by outscanning in a more complex way but for now it's not that important.
                if let Some(updated_side) = target.to_side(direction).to_opposable() {
                    target = target.with_side(*updated_side);
                }
            }
        }

        self.target = *target;

        self
    }

    fn to_validated(self) -> Result<Self, TransformError> {
        if self.shape.bounds[Negative] > self.shape.bounds[Positive] {
            Err(TransformError::InvertedBounds)?
        }

        let target = self.to(self.target);
        if !target.is_connected() {
            Err(TransformError::NotConnected)?
        };

        let initial_bounds = self.bounds()[self.shape.axis];

        for sign in Sign::ALL {
            if self.shape.bounds[sign] != initial_bounds[sign] {
                if let Some(start) = target.to_side(Cardinal::new(self.shape.axis, sign)).to_opposing()
                    && let Some(end) = start.to_siblings(sign).last()
                {
                    debug_assert_eq!(end.side, !start.side);
                    let end_location = end.bounds().side_location;
                    match sign {
                        Negative if self.shape.bounds[sign] >= end_location => {}
                        Positive if self.shape.bounds[sign] <= end_location => {}
                        _ => Err(TransformError::InsufficientSpace)?,
                    }
                } else {
                    Err(TransformError::IncompatibleSurroundings)?
                }
            }
        }

        Ok(self)
    }
}

impl QueryResolver<Transform<Area, AxisShape>> for Graph {
    type OutKey = Transform<Area, AxisShape>;

    type ErrorDetail = QueryError<Area, <Self as QueryResolver<Area>>::ErrorDetail, TransformError>;

    fn resolve(
        &self,
        key: Transform<Area, AxisShape>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Transform<Area, AxisShape>, Self::ErrorDetail>> {
        (|| {
            let area: Area = *Into::<Qry<Area>>::into(self.resolve(key.target)?);
            Ok(self
                .to(Transform::new(area, key.shape))
                .to_normalized()
                .to_validated()?)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl RawCommandExecutor<Transform<Area, AxisShape>> for Graph {
    type Response = ();

    fn execute(&mut self, command: Transform<Area, AxisShape>) -> Self::Response {
        let mut surrounding_area = command.target;
        let gap = self.gaps[self.to(command.target).to_surface().as_ref()];
        if let Some(surroundings) = self.to(command).surroundings() {
            for sign in Sign::ALL {
                if let Some(part) = surroundings.part(sign) {
                    let area = self.to(part.area());
                    let old_bounds = area.bounds()[command.shape.axis];
                    let mut new_bounds = old_bounds;
                    new_bounds[!sign] = command.shape.bounds[sign] + (sign * gap);
                    self.transform_area(part, new_bounds, gap, sign);
                    let area = self.to(part.area());
                    surrounding_area = *self
                        .to(surrounding_area)
                        .with_side(*area.to_side(Cardinal::new(command.shape.axis, sign)));
                }
            }
        }
        self.transform_area(
            &self.to(command.target).to_segmented(command.shape.axis),
            command.shape.bounds,
            gap,
            Positive,
        );
        for sign in Sign::ALL {
            self.update_connections(
                *self
                    .to(surrounding_area)
                    .to_side(Cardinal::new(!command.shape.axis, sign)),
            );
        }
    }
}
