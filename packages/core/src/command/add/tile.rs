use crate::area::AreaQuery;
use crate::caret::Caret;
use crate::command::UncheckedCommandExecutor;
use crate::command::transform::{
    IncompatibleSurroundingsSnafu, InsufficientSpaceSnafu, InvertedBoundsSnafu, NotConnectedSnafu,
    ShapeResolver, Transform, TransformQuery, TransformSurroundings,
};
use crate::command::transform::{TransformError, UnnecessarySentinelSnafu};
use crate::error::{KeyedError, KeyedSnafu, LookupSnafu, QueryError, ValidationSnafu};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{
    AreaBounds, AxisBounds, Cardinal, EAST, NORTH, SOUTH, Sign, WEST,
};
use crate::graph::Graph;
use crate::navigation::IterableQuery;
use crate::query::{Auto, Query, QueryFactory, UncheckedQueryFactory};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fmt::{Debug, Display};

use crate::command::transform::area::AxisShape;
use crate::command::transform::hint::Hint;
use crate::line::{Line, LineQuery};
use crate::query::BoundedQuery;
use crate::query::{GroupInformation, Qry, StandardizableQuery};
use crate::surface::{Surface, SurfaceQuery};
use crate::tile::Tile;
use crate::{Axis, CaretQuery, GroupableQuery, InteriorQuery, Node, SentinelQuery, SidedQuery, ToVariantsQuery};
use crate::query::KeyResolver;
use geotm_macros::Shorthand;
use snafu::ResultExt;

// todo: expand the concept of the guide to include both a line and an axis bounds?
/// A simple selection for injecting a new tile along a line.
/// It always results in space being subtracted from each of the selection's areas.
/// It has the loosest requirements: only that there is some non-zero area in the row/column around the line.
/// Unlike other selections, it will never expand the selection line.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("AddTile({target}, {shape})")]
pub struct AddTile<K, S> {
    #[serde(bound = "K: Serialize + DeserializeOwned")]
    pub target: K,

    #[serde(bound = "S: Serialize + DeserializeOwned")]
    pub shape: S,
}

impl<K, S> AddTile<K, S> {
    pub fn new(destination: K, shape: S) -> Self {
        Self { target: destination, shape }
    }
}



impl<S> TransformQuery for Qry<'_, AddTile<Line, S>>
where
    S: Copy,
{
    fn surroundings(&self) -> Option<TransformSurroundings> {
        let destination = self.to(self.target);
        let mut maybe_neg = destination
            .to_area(|iter| iter.last())
            .map(|area| area.to_segmented(destination.side.axis));

        // we don't need to force the opposing line here
        let mut maybe_pos = destination
            .to_opposing()
            .and_then(|opposing_guide| opposing_guide.to_area(|iter| iter.last()))
            .map(|area| area.to_segmented(destination.side.axis));

        if self.target.side.sign == Negative {
            std::mem::swap(&mut maybe_neg, &mut maybe_pos);
        }

        TransformSurroundings::new(maybe_neg, maybe_pos)
    }

    fn initial_bounds(&self) -> AreaBounds {
        self.to(self.target).bounds().into()
    }

    fn axis(&self) -> Axis {
        self.target.side.axis
    }
}

impl TransformQuery for Qry<'_, AddTile<Surface, Auto>> {
    fn surroundings(&self) -> Option<TransformSurroundings> {
        None
    }

    fn initial_bounds(&self) -> AreaBounds {
        self.to(self.target).bounds()
    }

    fn axis(&self) -> Axis {
        Axis::Horizontal
    }

    fn total_bounds(&self) -> AreaBounds {
        self.initial_bounds()
    }
}

impl StandardizableQuery for Qry<'_, AddTile<Line, AxisBounds>> {
    type Error = KeyedError<AddTile<Line, AxisBounds>, TransformError>;

    fn to_validated(self) -> Result<Self, Self::Error> {
        (|| {
            if self.shape[Negative] > self.shape[Positive] {
                InvertedBoundsSnafu.fail()?
            }

            let destination = self.to(self.target);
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

impl StandardizableQuery for Qry<'_, AddTile<Surface, Auto>> {
    type Error = KeyedError<AddTile<Surface, Auto>, TransformError>;
    fn to_normalized(self) -> Self {
        self
    }

    fn to_validated(self) -> Result<Self, Self::Error> {
        if self.to(self.target).to_interior().is_some() {
            UnnecessarySentinelSnafu
                .fail()
                .with_context(|_| KeyedSnafu { key: *self })
        } else {
            Ok(self)
        }
    }
}

impl<Q, U, K, S> KeyResolver<AddTile<Q, U>> for Graph
where
    Q: Copy + Display + Debug + 'static,
    U: Copy + Display + Debug + 'static,
    K: Copy + Display + Debug + 'static,
    S: Copy + Display + Debug + 'static,
    Self: KeyResolver<Q, Resolved = K>,
    Self: ShapeResolver<AddTile<K, U>, Resolved=AddTile<K, S>>,
{
    type Resolved = AddTile<K, S>;

    type Error = KeyedError<
        AddTile<Q, U>,
        QueryError<<Self as KeyResolver<Q>>::Error, <Self as ShapeResolver<AddTile<K, U>>>::Error>,
    >;

    fn resolve(&self, key: AddTile<Q, U>) -> Result<Self::Resolved, Self::Error> {
        (|| {
            let destination = *self.try_to(key.target).context(LookupSnafu)?;
            self.resolve_shape(AddTile::new(destination, key.shape))
                .context(ValidationSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl ShapeResolver<AddTile<Line, AxisBounds>> for Graph {
    type Resolved = AddTile<Line, AxisBounds>;

    type Error = <Qry<'static, AddTile<Line, AxisBounds>> as StandardizableQuery>::Error;

    fn resolve_shape(&self, key: AddTile<Line, AxisBounds>) -> Result<Self::Resolved, Self::Error> {
        Ok(*self.to(key).to_normalized().to_validated()?)
    }
}

impl ShapeResolver<AddTile<Surface, Auto>> for Graph {
    type Resolved = AddTile<Surface, Auto>;

    type Error = <Qry<'static, AddTile<Surface, Auto>> as StandardizableQuery>::Error;

    fn resolve_shape(
        &self,
        key: AddTile<Surface, Auto>,
    ) -> Result<Self::Resolved, Self::Error> {
        Ok(*self.to(key).to_normalized().to_validated()?)
    }
}

impl<S> ShapeResolver<AddTile<Caret<Tile>, S>> for Graph
where
    S: Copy + Display + Debug + 'static,
    Self: ShapeResolver<AddTile<Line, S>>,
{
    type Resolved = <Self as ShapeResolver<AddTile<Line, S>>>::Resolved;

    type Error = <Self as ShapeResolver<AddTile<Line, S>>>::Error;

    fn resolve_shape(&self, key: AddTile<Caret<Tile>, S>) -> Result<Self::Resolved, Self::Error> {
        self.resolve_shape(AddTile::new(
            *self.to(key.target).to_group(),
            key.shape,
        ))
    }
}

impl<S> ShapeResolver<AddTile<Caret<Surface>, S>> for Graph
where
    S: Copy + Display + Debug + 'static,
    Self: ShapeResolver<AddTile<Surface, S>>,
{
    type Resolved = <Self as ShapeResolver<AddTile<Surface, S>>>::Resolved;

    type Error = <Self as ShapeResolver<AddTile<Surface, S>>>::Error;

    fn resolve_shape(&self, key: AddTile<Caret<Surface>, S>) -> Result<Self::Resolved, Self::Error> {
        self.resolve_shape(AddTile::new(
            key.target.node,
            key.shape,
        ))
    }
}

impl<S> KeyResolver<AddTile<Caret<Node>, S>> for Graph
where
    S: Copy + Display + Debug + 'static,
    Self: ShapeResolver<AddTile<Caret<Tile>, S>> + ShapeResolver<AddTile<Surface, Auto>>,
{
    type Resolved = Node<
        <Self as ShapeResolver<AddTile<Caret<Tile>, S>>>::Resolved,
        <Self as ShapeResolver<AddTile<Surface, Auto>>>::Resolved,
    >;
    type Error = Node<
        <Self as ShapeResolver<AddTile<Caret<Tile>, S>>>::Error,
        <Self as ShapeResolver<AddTile<Surface, Auto>>>::Error,
    >;

    fn resolve(&self, key: AddTile<Caret<Node>, S>) -> Result<Self::Resolved, Self::Error> {
        let result: Result<Self::Resolved, Self::Error> = match self.to(key.target).variants()
        {
            Node::Tile(tile) => self
                .resolve_shape(AddTile::new(*tile, key.shape))
                .map(Self::Resolved::Tile)
                .map_err(Self::Error::Tile),
            Node::Surface(surface) => self
                .resolve_shape(AddTile::<Surface, _>::new(surface.node, Auto))
                .map(Self::Resolved::Surface)
                .map_err(Self::Error::Surface),
        };
        result
    }
}

impl ShapeResolver<AddTile<Line, Hint<AxisBounds>>> for Graph {
    type Resolved = <Self as ShapeResolver<AddTile<Line, AxisBounds>>>::Resolved;

    type Error = <Self as ShapeResolver<Self::Resolved>>::Error;

    fn resolve_shape(
        &self,
        key: AddTile<Line, Hint<AxisBounds>>,
    ) -> Result<Self::Resolved, Self::Error> {
        match key.shape {
            Hint::Maybe(shape) => {
                self.resolve_shape(AddTile::new(key.target, shape))
            },
            Hint::Auto => self.resolve_shape(AddTile::new(key.target, Auto)),
        }
    }
}

impl ShapeResolver<AddTile<Line, Auto>> for Graph {
    type Resolved = <Self as ShapeResolver<AddTile<Line, AxisBounds>>>::Resolved;
    type Error = <Self as ShapeResolver<AddTile<Line, AxisBounds>>>::Error;

    fn resolve_shape(&self, key: AddTile<Line, Auto>) -> Result<Self::Resolved, Self::Error> {
        let mut line = self.to(key.target);
        line = line.to_opposable().unwrap_or(line);
        let surroundings = self.to(key).surroundings().unwrap();
        let (size, count): (i32, i32) = Sign::ALL
            .into_iter()
            .filter_map(|sign| surroundings.part(sign))
            .map(|segmented| {
                (
                    segmented
                        .segments
                        .iter()
                        .map(|area| self.to(*area).bounds()[key.target.side.axis].extent())
                        .sum(),
                    segmented.segments.len() as i32,
                )
            })
            .reduce(|(size_acc, count_acc), (size, count)| (size_acc + size, count_acc + count))
            .unwrap();
        let extent = size / (count + 1);
        let small_half = extent / 2;
        let large_half = extent - small_half;
        let location = line.bounds().side_location;
        let mut shape = AxisBounds::new(location, location);
        let total_bounds = self.to(key).total_bounds()[line.side.axis];
        shape[line.side.sign] += line.side.sign * large_half;
        shape[!line.side.sign] += !line.side.sign * small_half;
        if shape[Negative] < total_bounds[Negative] {
            let diff = total_bounds[Negative] - shape[Negative];
            shape[Negative] += diff;
            shape[Positive] += diff;
        } else if shape[Positive] > total_bounds[Positive] {
            let diff = total_bounds[Positive] - shape[Positive];
            shape[Negative] += diff;
            shape[Positive] += diff;
        }
        self.resolve_shape(AddTile::new(*line, shape))
    }
}

impl UncheckedCommandExecutor<AddTile<Line, AxisBounds>> for Graph {
    type Outcome = Tile;

    fn execute(&mut self, command: AddTile<Line, AxisBounds>) -> Self::Outcome {
        let id = Self::new_id();
        let surface = self.to(command.target).to_surface();
        let initial_bounds = self.to(command).initial_bounds();
        // move most of this into transform's execution
        self.containing_surfaces.insert(id, surface.0);
        self.tile_neighbourhoods
            .insert(id, crate::graph::NeighbourhoodGroup::new());
        self.bounds.insert(id, initial_bounds);

        let destination = self.to(command.target);
        let neighbouring_line = if let Some(sentinel) = destination.to_sentinel() {
            self.replace_sentinels(
                *sentinel,
                command.target,
                Line::new(Tile(id), Tile(id), command.target.side),
            );
            None
        } else {
            let mut neighbours = self
                .to(command.target)
                .into_iter()
                .flat_map(|caret| caret.to_neighbours().into_iter());
            let first = neighbours.next().unwrap();
            let last = neighbours.next_back().unwrap_or(first);
            let neighbouring = Line::new(first.node, last.node, !command.target.side);
            self.change_connections(
                neighbouring,
                Some(command.target),
                Some(Line::new(Tile(id), Tile(id), command.target.side)),
            );
            Some(neighbouring)
        };
        self.change_connections(
            command.target,
            neighbouring_line,
            Some(Line::new(Tile(id), Tile(id), !command.target.side)),
        );

        for sign in Sign::ALL {
            let mut cross_side = Line::new(
                Tile(id),
                Tile(id),
                Cardinal::new(!command.target.side.axis, sign),
            );
            cross_side[!command.target.side.sign] = command.target[sign];
            self.refresh_tile_connections(cross_side);
        }

        self.execute(Transform::new(
            *self.to(Tile(id)).to_group(),
            AxisShape::new(command.target.side.axis, command.shape),
        ));

        Tile(id)
    }
}

impl UncheckedCommandExecutor<AddTile<Surface, Auto>> for Graph {
    type Outcome = Tile;

    fn execute(&mut self, command: AddTile<Surface, Auto>) -> Self::Outcome {
        let id = Self::new_id();
        let initial_bounds = self.to(command).initial_bounds();
        self.containing_surfaces.insert(id, command.target.0);
        self.tile_neighbourhoods
            .insert(id, crate::graph::NeighbourhoodGroup::new());
        self.bounds.insert(id, initial_bounds);

        for dir in [NORTH, SOUTH, EAST, WEST] {
            self.add_connection(
                *self
                    .to(command.target)
                    .to_side(dir)
                    .to_sentinel_links(),
                Caret::new(Tile(id), dir),
            );
        }

        Tile(id)
    }
}
