use crate::area::{Area, AreaQuery};
use crate::command::RawCommandExecutor;
use crate::command::transform::{
    Transform, TransformError, TransformInformation, TransformSurroundings,
};
use crate::context::QueryContext;
use crate::error::{KeyedError, KeyedSnafu, QueryError};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{AreaBounds, Cardinal, Sign};
use crate::graph::Graph;
use crate::iter::IterativeQueryNavigation;
use crate::line::LineQuery;
use crate::query::{
    ElementInformation, Bounded, ElementKind, GroupInformation,
    Qry, Standardisation, ToQuery,
};
use snafu::ResultExt;
use crate::surface::Surface;

impl ElementInformation for Qry<'_, Transform<Area>> {
    fn kind(&self) -> ElementKind {
        self.to(self.target).kind()
    }
}

impl Bounded<AreaBounds> for Qry<'_, Transform<Area>> {
    fn bounds(&self) -> AreaBounds {
        self.to(self.target).bounds()
    }
}

impl TransformInformation for Qry<'_, Transform<Area>> {
    fn surroundings(&self) -> Option<TransformSurroundings> {
        let target = self.to(self.target);
        let initial_bounds = target.bounds()[self.axis];

        let [maybe_neg, maybe_pos] = Sign::ALL.map(|sign| {
            if self.shape[sign] == initial_bounds[sign] {
                None
            } else {
                target
                    .to_side(Cardinal::new(self.axis, sign))
                    .to_opposing()
                    .map(|start| {
                        start
                            .to_area(|iter| iter.last())
                            .unwrap()
                            .to_segmented(self.axis)
                    })
            }
        });

        TransformSurroundings::new(maybe_neg, maybe_pos)
    }
}

impl Standardisation for Qry<'_, Transform<Area>> {
    type Error = TransformError;

    fn to_normalized(mut self) -> Self {
        let mut target = self.to(self.target);

        let initial_bounds = self.bounds()[self.axis];
        for sign in Sign::ALL {
            if self.shape[sign] != initial_bounds[sign] {
                let direction = Cardinal::new(self.axis, sign);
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
        if self.shape[Negative] > self.shape[Positive] {
            Err(TransformError::InvertedBounds)?
        }

        let target = self.to(self.target);
        if !target.is_connected() {
            Err(TransformError::NotConnected)?
        };

        let initial_bounds = self.bounds()[self.axis];

        for sign in Sign::ALL {
            if self.shape[sign] != initial_bounds[sign] {
                if let Some(start) = target.to_side(Cardinal::new(self.axis, sign)).to_opposing()
                    && let Some(end) = start.to_siblings(sign).last()
                {
                    debug_assert_eq!(end.side, !start.side);
                    let end_location = end.bounds().side_location;
                    match sign {
                        Negative if self.shape[sign] >= end_location => {}
                        Positive if self.shape[sign] <= end_location => {}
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

impl QueryContext<Transform<Area>> for Graph {
    type OutKey = Transform<Area>;

    type ErrorDetail = QueryError<Area, <Self as QueryContext<Area>>::ErrorDetail, TransformError>;

    fn resolve(
        &self,
        key: Transform<Area>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Transform<Area>, Self::ErrorDetail>> {
        (|| {
            let area: Area = *Into::<Qry<Area>>::into(self.resolve(key.target)?);
            Ok(self
                .to(Transform::new(area, key.axis, key.shape))
                .to_normalized()
                .to_validated()?)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl RawCommandExecutor<Transform<Area>> for Graph {
    type Response = ();

    fn execute(&mut self, command: Transform<Area>) -> Self::Response {
        let mut surrounding_area = command.target;
        let gap = self.gaps[Qry::<Surface>::from(self.to(command.target)).as_ref()];
        if let Some(surroundings) = self.to(command).surroundings() {
            for sign in Sign::ALL {
                if let Some(part) = surroundings.part(sign) {
                    let area = self.to(part.area());
                    let old_bounds =  area.bounds()[command.axis];
                    let mut new_bounds = old_bounds;
                    new_bounds[!sign] = command.shape[sign] + (sign * gap);
                    self.transform_area(part, new_bounds, sign);
                    let area = self.to(part.area());
                    surrounding_area = *self
                        .to(surrounding_area)
                        .with_side(*area.to_side(Cardinal::new(command.axis, sign)));
                }
            }
        }
        self.transform_area(
            &self.to(command.target).to_segmented(command.axis),
            command.shape,
            Positive,
        );
        for sign in Sign::ALL {
            self.update_connections(
                *self
                    .to(surrounding_area)
                    .to_side(Cardinal::new(!command.axis, sign)),
            );
        }
    }
}
