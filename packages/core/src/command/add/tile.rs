use crate::area::{Area, AreaQuery};
use crate::caret::Caret;
use crate::command::RawCommandExecutor;
use crate::command::transform::{
    IncompatibleSurroundingsSnafu, InsufficientSpaceSnafu, InvertedBoundsSnafu, NotConnectedSnafu,
    Transform, TransformQuery, TransformSurroundings,
};
use crate::command::transform::{TransformError, UnnecessarySentinelSnafu};
use crate::error::{KeyedError, KeyedSnafu, LookupSnafu, QueryError, ValidationSnafu};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{
    AreaBounds, AxisBounds, Cardinal, EAST, LineBounds, NORTH, SOUTH, Sign, WEST,
};
use crate::graph::Graph;
use crate::navigation::IterableQuery;
use crate::query::{Auto, Query, TryToQuery};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt::{Debug, Display, Formatter};

use crate::command::transform::area::AxisShape;
use crate::line::{Line, LineQuery};
use crate::query::BoundedQuery;
use crate::query::{GroupInformation, Qry, StandardizableQuery, ToQuery};
use crate::surface::{Surface, SurfaceQuery};
use crate::tile::Tile;
use crate::{
    CaretQuery, InteriorQuery, Node, SentinelQuery, SidedQuery, SurfaceShape, ToVariantsQuery,
};
use geotm_macros::Shorthand;
use snafu::{ResultExt, ensure};

// todo: expand the concept of the guide to include both a line and an axis bounds?
/// A simple selection for injecting a new tile along a line.
/// It always results in space being subtracted from each of the selection's areas.
/// It has the loosest requirements: only that there is some non-zero area in the row/column around the line.
/// Unlike other selections, it will never expand the selection line.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("AddTile({destination}, {shape})")]
pub struct AddTile<D, S> {
    #[serde(bound = "D: Serialize + DeserializeOwned")]
    pub destination: D,

    #[serde(bound = "S: Serialize + DeserializeOwned")]
    pub shape: S,
}

impl<D, S> AddTile<D, S> {
    pub fn new(destination: D, shape: S) -> Self {
        Self { destination, shape }
    }
}

impl<D, S> BoundedQuery<AreaBounds> for Qry<'_, AddTile<D, S>>
where
    D: Copy,
    S: Copy,
    for<'a> Qry<'a, D>: BoundedQuery<LineBounds>,
{
    fn bounds(&self) -> AreaBounds {
        self.to(self.destination).bounds().into()
    }
}
impl <S> TransformQuery for Qry<'_, AddTile<Line, S>>
    where S: Copy,
    Self: BoundedQuery<AreaBounds>
{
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

impl TransformQuery for Qry<'_, AddTile<Caret<Surface>, Auto>> {
    fn surroundings(&self) -> Option<TransformSurroundings> {
        None
    }
}

impl StandardizableQuery for Qry<'_, AddTile<Line, AxisBounds>> {
    type Error = KeyedError<AddTile<Line, AxisBounds>, TransformError>;
    fn to_normalized(mut self) -> Self {
        let destination = self.to(self.destination);
        if let Some(opposable) = destination.to_opposable() {
            self.destination = *opposable;
        }

        self
    }

    fn to_validated(self) -> Result<Self, Self::Error> {
        (|| {
            if self.shape[Negative] > self.shape[Positive] {
                InvertedBoundsSnafu.fail()?
            }

            let destination = self.to(self.destination);
            if !destination.is_connected() {
                NotConnectedSnafu.fail()?
            }

            for sign in Sign::ALL {
                if let Some(sentinel) = destination.to_sentinel() {
                    if self.shape[destination.side.sign] != sentinel.bounds().side_location {
                        IncompatibleSurroundingsSnafu.fail()?
                    }
                } else {
                    let start = if sign != destination.side.sign {
                        Some(destination)
                    } else {
                        destination.to_opposing()
                    };
                    if let Some(start) = start {
                        if let Some(end) = start.to_siblings(!sign).inclusive().last() {
                            let end_location = end.bounds().side_location;
                            match sign {
                                Negative if self.shape[sign] <= end_location => {}
                                Positive if self.shape[sign] >= end_location => {}
                                _ => InsufficientSpaceSnafu.fail()?,
                            }
                        } else {
                            IncompatibleSurroundingsSnafu.fail()?
                        }
                    }
                }
            }
            Ok(self)
        })()
        .with_context(|_| KeyedSnafu { key: *self })
    }
}

impl StandardizableQuery for Qry<'_, AddTile<Caret<Surface>, Auto>> {
    type Error = KeyedError<AddTile<Caret<Surface>, Auto>, TransformError>;
    fn to_normalized(self) -> Self {
        self
    }

    fn to_validated(self) -> Result<Self, Self::Error> {
        if self.to(self.destination.node).to_interior().is_some() {
            UnnecessarySentinelSnafu
                .fail()
                .with_context(|_| KeyedSnafu { key: *self })
        } else {
            Ok(self)
        }
    }
}

impl<D, S, E> TryToQuery<AddTile<D, S>> for Graph
where
    D: Copy + Display + Debug + 'static,
    S: Copy + Debug + 'static,
    E: Error + 'static,
    Self: TryToQuery<D, OutKey = D>,
    AddTile<D, S>: Copy + Display,
    for<'a> Qry<'a, AddTile<D, S>>: StandardizableQuery<Error = E>,
{
    type OutKey = AddTile<D, S>;

    type Error = KeyedError<AddTile<D, S>, QueryError<<Self as TryToQuery<D>>::Error, E>>;

    fn try_to(&self, key: AddTile<D, S>) -> Result<Qry<Self::OutKey>, Self::Error> {
        (|| {
            (|| Ok(self.to(AddTile::new(*self.try_to(key.destination)?, key.shape))))()
                .context(LookupSnafu)?
                .to_normalized()
                .to_validated()
                .context(ValidationSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl RawCommandExecutor<AddTile<Line, AxisBounds>> for Graph {
    type Outcome = Tile;

    fn execute(&mut self, command: AddTile<Line, AxisBounds>) -> Self::Outcome {
        let id = Self::new_id();
        let surface = self.to(command.destination).to_surface();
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
                .flat_map(|caret| caret.to_neighbours().into_iter());
            let first = neighbours.next().unwrap();
            let last = neighbours.next_back().unwrap_or(first);
            let neighbouring = Line::new(first.node, last.node, !command.destination.side);
            self.change_connections(
                neighbouring,
                Some(command.destination),
                Some(Line::new(Tile(id), Tile(id), command.destination.side)),
            );
            Some(neighbouring)
        };
        self.change_connections(
            command.destination,
            neighbouring_line,
            Some(Line::new(Tile(id), Tile(id), !command.destination.side)),
        );

        for sign in Sign::ALL {
            let mut cross_side = Line::new(
                Tile(id),
                Tile(id),
                Cardinal::new(!command.destination.side.axis, sign),
            );
            cross_side[!command.destination.side.sign] = command.destination[sign];
            self.refresh_tile_connections(cross_side);
        }

        self.execute(Transform::new(
            Area::from(Tile(id)),
            AxisShape::new(command.destination.side.axis, command.shape),
        ));

        Tile(id)
    }
}

impl RawCommandExecutor<AddTile<Caret<Surface>, Auto>> for Graph {
    type Outcome = Tile;

    fn execute(&mut self, command: AddTile<Caret<Surface>, Auto>) -> Self::Outcome {
        let id = Self::new_id();
        let destination = self.to(command.destination);
        let initial_bounds = self.to(command.destination.node).bounds();
        self.containing_surfaces.insert(id, destination.node.0);
        self.tile_neighbourhoods
            .insert(id, crate::graph::NeighbourhoodGroup::new());
        self.bounds.insert(id, initial_bounds);

        for dir in [NORTH, SOUTH, EAST, WEST] {
            self.add_connection(
                *self
                    .to(command.destination.node)
                    .to_side(dir)
                    .to_sentinel_links(),
                Caret::new(Tile(id), dir),
            );
        }

        Tile(id)
    }
}
