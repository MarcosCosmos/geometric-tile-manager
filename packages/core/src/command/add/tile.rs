use crate::area::{Area, AreaQuery};
use crate::caret::Caret;
use crate::command::RawCommandExecutor;
use crate::command::add::Add;
use crate::command::transform::{Transform, TransformInformation, TransformSurroundings};
use crate::command::transform::{TransformError, UnnecessarySentinelSnafu};
use crate::context::QueryContext;
use crate::error::{KeyedError, KeyedSnafu, QueryError};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{
    AreaBounds, AxisBounds, Cardinal, EAST, LineBounds, NORTH, SOUTH, Sign, WEST,
};
use crate::graph::Graph;
use crate::iter::IterativeQueryNavigation;
use crate::key::QueryKey;
use crate::line::{Line, LineQuery};
use crate::links::Neighbours;
use crate::query::Bounded;
use crate::query::{
    ElementInformation, ElementKind, GroupInformation, Qry, Standardisation, ToQuery,
};
use crate::surface::{Surface, SurfaceQuery};
use crate::tile::Tile;
use serde::Serialize;
use serde::de::DeserializeOwned;
use snafu::{ResultExt, ensure};
use std::fmt::{Debug, Display};
use std::ops::Deref;

impl<D, S> Bounded<AreaBounds> for Qry<'_, Add<Tile, D, S>>
where
    D: QueryKey,
    S: 'static + Copy + Clone + Debug + Eq + PartialEq + Serialize + DeserializeOwned + Display,
    Self: ToQuery<Query<D>: Bounded<LineBounds>>
        + ElementInformation
        + Deref<Target = Add<Tile, D, S>>,
{
    fn bounds(&self) -> AreaBounds {
        self.to(self.destination).bounds().into()
    }
}
impl TransformInformation for Qry<'_, Add<Tile, Line, AxisBounds>> {
    fn surroundings(&self) -> Option<TransformSurroundings> {
        let destination = self.to(self.destination);
        let mut maybe_neg = destination
            .to_area(|iter| iter.last())
            .map(|area| area.to_segmented(destination.side.axis));

        // we don't need to force the opposing line here
        let mut maybe_pos = destination
            .to_opposing()
            .and_then(|opposing_guide| opposing_guide.to_area(|iter| iter.last()))
            .map(|area| area.to_segmented(destination.side.axis));

        if self.destination.side.sign == Negative {
            std::mem::swap(&mut maybe_neg, &mut maybe_pos);
        }

        TransformSurroundings::new(maybe_neg, maybe_pos)
    }
}

impl Standardisation for Qry<'_, Add<Tile, Line, AxisBounds>> {
    type Error = TransformError;
    fn to_normalized(mut self) -> Self {
        let destination = self.to(self.destination);
        if let Some(opposable) = destination.to_opposable() {
            self.destination = *opposable;
        }

        self
    }

    fn to_validated(self) -> Result<Self, TransformError> {
        if self.shape[Negative] > self.shape[Positive] {
            Err(TransformError::InvertedBounds)?
        }

        let destination = self.to(self.destination);
        if !destination.is_connected() {
            Err(TransformError::NotConnected)?
        }

        for sign in Sign::ALL {
            if let Some(sentinel) = destination.to_sentinel() {
                if self.shape[destination.side.sign] != sentinel.bounds().side_location {
                    Err(TransformError::IncompatibleSurroundings)?
                }
            } else {
                let start = if sign != destination.side.sign {
                    Some(destination)
                } else {
                    destination.to_opposing()
                };
                if let Some(start) = start {
                    match start.kind() {
                        ElementKind::Tile => {
                            if let Some(end) = start.to_siblings(!sign).inclusive().last() {
                                let end_location = end.bounds().side_location;
                                match sign {
                                    Negative if self.shape[sign] <= end_location => {}
                                    Positive if self.shape[sign] >= end_location => {}
                                    _ => Err(TransformError::InsufficientSpace)?,
                                }
                            } else {
                                Err(TransformError::IncompatibleSurroundings)?
                            }
                        }
                        _ => {
                            panic!(
                                "Invalid program state: a mixed line should not have arisen from internal logic."
                            )
                        }
                    }
                }
            }
        }

        Ok(self)
    }
}

impl Standardisation for Qry<'_, Add<Tile, Caret<Surface>, AxisBounds>> {
    type Error = TransformError;
    fn to_normalized(self) -> Self {
        self
    }

    fn to_validated(self) -> Result<Self, TransformError> {
        ensure!(
            self.to(self.destination.node).to_interior().is_none(),
            UnnecessarySentinelSnafu
        );
        Ok(self)
    }
}

impl QueryContext<Add<Tile, Line, AxisBounds>> for Graph {
    type OutKey = Add<Tile, Line, AxisBounds>;

    type ErrorDetail = QueryError<Line, <Self as QueryContext<Line>>::ErrorDetail, TransformError>;

    fn resolve(
        &self,
        key: Add<Tile, Line, AxisBounds>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Add<Tile, Line, AxisBounds>, Self::ErrorDetail>>
    {
        (|| {
            Ok(self
                .to(Add::new(*self.resolve(key.destination)?, key.shape))
                .to_normalized()
                .to_validated()?)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl QueryContext<Add<Tile, Caret<Surface>, AxisBounds>> for Graph {
    type OutKey = Add<Tile, Caret<Surface>, AxisBounds>;

    type ErrorDetail = QueryError<
        Caret<Surface>,
        <Self as QueryContext<Caret<Surface>>>::ErrorDetail,
        TransformError,
    >;

    fn resolve(
        &self,
        key: Add<Tile, Caret<Surface>, AxisBounds>,
    ) -> Result<
        Qry<'_, Self::OutKey>,
        KeyedError<Add<Tile, Caret<Surface>, AxisBounds>, Self::ErrorDetail>,
    > {
        (|| {
            Ok(self
                .to(Add::new(*self.resolve(key.destination)?, key.shape))
                .to_normalized()
                .to_validated()?)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl RawCommandExecutor<Add<Tile, Line, AxisBounds>> for Graph {
    type Response = Tile;

    fn execute(&mut self, command: Add<Tile, Line, AxisBounds>) -> Self::Response {
        let id = Self::new_id();
        let surface = Qry::<Surface>::from(self.to(command.destination[Negative]));
        let initial_bounds = self.to(command.destination).bounds().into();
        // move most of this into transform's execution
        self.containing_surfaces.insert(id, surface.0);
        self.tile_neighbourhoods
            .insert(id, crate::graph::NeighbourhoodGroup::new());
        self.bounds.insert(id, initial_bounds);

        let destination = self.to(command.destination);
        let neighbouring_line = if let Some(sentinel) = destination.to_sentinel() {
            self.replace_sentinels(
                *sentinel,
                command.destination,
                Line::new(Tile(id), Tile(id), command.destination.side),
            );
            None
        } else {
            let mut neighbours = self
                .to(command.destination)
                .into_iter()
                .flat_map(|caret| Qry::<Neighbours<_>>::from(caret).into_iter());
            let first = neighbours.next().unwrap();
            let last = neighbours.next_back().unwrap_or(first);
            let neighbouring = Line::new(*first, *last, !command.destination.side);
            self.replace_neighbours(
                neighbouring,
                Some(command.destination),
                Line::new(Tile(id), Tile(id), command.destination.side),
            );
            Some(neighbouring)
        };
        self.replace_neighbours(
            command.destination,
            neighbouring_line,
            Line::new(Tile(id), Tile(id), !command.destination.side),
        );

        for sign in Sign::ALL {
            let mut cross_side = Line::new(
                Tile(id),
                Tile(id),
                Cardinal::new(!command.destination.side.axis, sign),
            );
            cross_side[!command.destination.side.sign] = command.destination[sign];
            self.update_connections(cross_side);
        }

        self.execute(Transform::new(
            Area::from(Tile(id)),
            command.destination.side.axis,
            command.shape,
        ));

        Tile(id)
    }
}

/// todo: this logic assumes that it only applies to empty surfaces. All other cases should be normalised to the interior via decoding in the utils?
impl RawCommandExecutor<Add<Tile, Caret<Surface>, AxisBounds>> for Graph {
    type Response = Tile;

    fn execute(&mut self, command: Add<Tile, Caret<Surface>, AxisBounds>) -> Self::Response {
        let id = Self::new_id();
        let destination = self.to(command.destination);
        let initial_bounds = self.to(command.destination.node).bounds();
        self.containing_surfaces.insert(id, destination.node.0);
        self.tile_neighbourhoods
            .insert(id, crate::graph::NeighbourhoodGroup::new());
        self.bounds.insert(id, initial_bounds);

        for dir in [NORTH, SOUTH, EAST, WEST] {
            self.link_sentinel(Caret::new(command.destination.node, dir), Tile(id));
        }

        Tile(id)
    }
}
