use crate::area::AreaQuery;
use crate::caret::Caret;
use crate::command::UncheckedCommandExecutor;
use crate::command::transform::{
    IncompatibleSurroundingsSnafu, InsufficientSpaceSnafu, InvertedBoundsSnafu, MalformedSnafu,
    ShapeResolver, Transform, TransformSurroundings,
};
use crate::command::transform::{TransformError, UnnecessarySentinelSnafu};
use crate::error::{EithErr, KeyedError, KeyedSnafu, LeftSnafu, RightSnafu};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{AreaBounds, AxisBounds, Cardinal, EAST, NORTH, SOUTH, Sign, WEST};
use crate::graph::Graph;
use crate::query::Query;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt::{Debug, Display};

use crate::command::transform::area::AxisShape;
use crate::command::transform::hint::Hint;
use crate::line::Line;
use crate::prelude::*;
use crate::query::Qry;
use crate::surface::Surface;
use crate::tile::Tile;
use crate::{Auto, Axis, Node, transform_key_resolver};
use geotm_macros::Shorthand;
use snafu::{ensure, OptionExt, ResultExt};

// todo: expand the concept of the guide to include both a line and an axis bounds?
/// A simple selection for injecting a new tile along a line.
/// It always results in space being subtracted from each of the selection's areas.
/// It has the loosest requirements: only that there is some non-zero area in the row/column around the line.
/// Unlike other selections, it will never expand the selection line.
#[derive(Copy, Clone, Default, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("AddTile({target:?}, {shape:?})")]
pub struct AddTile<K, S> {
    #[serde(bound = "K: Serialize + DeserializeOwned")]
    pub target: K,

    #[serde(bound = "S: Serialize + DeserializeOwned")]
    pub shape: S,
}

impl<K, S> AddTile<K, S> {
    pub fn new(destination: K, shape: S) -> Self {
        Self {
            target: destination,
            shape,
        }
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
            .map(|area| area.to_segmented(destination.direction.axis));

        // we don't need to force the opposing line here
        let mut maybe_pos = destination
            .to_parallel_opposing()
            .and_then(|opposing_guide| opposing_guide.to_area(|iter| iter.last()))
            .map(|area| area.to_segmented(destination.direction.axis));

        if self.target.direction.sign == Negative {
            std::mem::swap(&mut maybe_neg, &mut maybe_pos);
        }

        TransformSurroundings::new(maybe_neg, maybe_pos)
    }

    fn initial_bounds(&self) -> AreaBounds {
        self.to(self.target).bounds().into()
    }

    fn axis(&self) -> Axis {
        self.target.direction.axis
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

transform_key_resolver!(AddTile);


// todo: to enable proper centering on insertion, the shape needs tobe implemented as extent, not axis bounds.
//  Then placement will be more uniform, but that will require some adjustments to the placement logic,
//   or an alternative atomic command. 
impl<C> ShapeResolver<AddTile<Line, AxisBounds>> for C
where
    Self: QueryFactory,
{
    type Resolved = AddTile<Line, AxisBounds>;

    type Error = KeyedError<AddTile<Line, AxisBounds>, TransformError>;

    fn resolve_shape(&self, key: AddTile<Line, AxisBounds>) -> Result<Self::Resolved, Self::Error> {
        (|| {
            let target = self.to(key.target);
            ensure!(
                target.has_valid_bounds() && target.is_connected(),
                MalformedSnafu
            );
            if key.shape[Negative] > key.shape[Positive] {
                InvertedBoundsSnafu.fail()?
            }

            for sign in Sign::ALL {
                if let Some(sentinel) = target.to_sentinel() {
                    if key.shape[target.direction.sign] != sentinel.bounds().side_location {
                        IncompatibleSurroundingsSnafu.fail()?
                    }
                } else {
                    let start = if sign != target.direction.sign {
                        Some(target)
                    } else {
                        target.to_parallel_opposing()
                    };
                    if let Some(start) = start {
                        if let Some(end) = start.to_siblings(!sign).inclusive().last() {
                            let end_location = end.bounds().side_location;
                            match sign {
                                Negative if key.shape[sign] <= end_location => {}
                                Positive if key.shape[sign] >= end_location => {}
                                _ => InsufficientSpaceSnafu.fail()?,
                            }
                        } else {
                            IncompatibleSurroundingsSnafu.fail()?
                        }
                    }
                }
            }
            Ok(key)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl ShapeResolver<AddTile<Surface, Auto>> for Graph {
    type Resolved = AddTile<Surface, Auto>;

    type Error = KeyedError<AddTile<Surface, Auto>, TransformError>;

    fn resolve_shape(&self, key: AddTile<Surface, Auto>) -> Result<Self::Resolved, Self::Error> {
        if self.to(key.target).to_interior().is_some() {
            UnnecessarySentinelSnafu
                .fail()
                .with_context(|_| KeyedSnafu { key })
        } else {
            Ok(key)
        }
    }
}

impl<C, S> ShapeResolver<AddTile<Caret<Tile>, S>> for C
where
    S: Copy + Display + Debug + 'static,
    Self: QueryFactory + ShapeResolver<AddTile<Line, S>>,
{
    type Resolved = <Self as ShapeResolver<AddTile<Line, S>>>::Resolved;

    type Error = <Self as ShapeResolver<AddTile<Line, S>>>::Error;

    fn resolve_shape(&self, key: AddTile<Caret<Tile>, S>) -> Result<Self::Resolved, Self::Error> {
        self.resolve_shape(AddTile::new(*self.to(key.target).to_group(), key.shape))
    }
}

impl ShapeResolver<AddTile<Caret<Surface>, Auto>> for Graph {
    type Resolved = <Self as ShapeResolver<AddTile<Surface, Auto>>>::Resolved;

    type Error = <Self as ShapeResolver<AddTile<Surface, Auto>>>::Error;

    fn resolve_shape(
        &self,
        key: AddTile<Caret<Surface>, Auto>,
    ) -> Result<Self::Resolved, Self::Error> {
        self.resolve_shape(AddTile::new(key.target.node, key.shape))
    }
}

impl<C, S, R, P, E, F> ShapeResolver<AddTile<Caret<Node>, S>> for C
where
    S: Copy + Display + Debug + 'static,
    R: Copy,
    P: Copy,
    E: Error + 'static,
    F: Error + 'static,
    Self: QueryFactory
        + ShapeResolver<AddTile<Caret<Tile>, S>, Resolved = R, Error = E>
        + ShapeResolver<AddTile<Caret<Surface>, Auto>, Resolved = P, Error = F>,
{
    type Resolved = Node<R, P>;
    type Error = EithErr<E, F>;

    fn resolve_shape(&self, key: AddTile<Caret<Node>, S>) -> Result<Self::Resolved, Self::Error> {
        match self.to(key.target).variants() {
            Node::Tile(tile) => self
                .resolve_shape(AddTile::new(*tile, key.shape))
                .map(Self::Resolved::Tile)
                .context(LeftSnafu),
            Node::Surface(surface) => self
                .resolve_shape(AddTile::new(*surface, Auto))
                .map(Self::Resolved::Surface)
                .context(RightSnafu),
        }
    }
}

impl<C, R, E> ShapeResolver<AddTile<Line, Hint<AxisBounds>>> for C
where
    R: Copy,
    E: Error + 'static,
    Self: QueryFactory
        + ShapeResolver<AddTile<Line, AxisBounds>, Resolved = R, Error = E>
        + ShapeResolver<AddTile<Line, Auto>, Resolved = R, Error = E>,
{
    type Resolved = R;

    type Error = E;

    fn resolve_shape(
        &self,
        key: AddTile<Line, Hint<AxisBounds>>,
    ) -> Result<Self::Resolved, Self::Error> {
        match key.shape {
            Hint::Maybe(shape) => self.resolve_shape(AddTile::new(key.target, shape)),
            Hint::Auto => self.resolve_shape(AddTile::new(key.target, Auto)),
        }
    }
}

impl<C> ShapeResolver<AddTile<Line, Auto>> for C
where
    Self: QueryFactory + ShapeResolver<AddTile<Line, AxisBounds>>,
{
    type Resolved = <Self as ShapeResolver<AddTile<Line, AxisBounds>>>::Resolved;
    type Error = <Self as ShapeResolver<AddTile<Line, AxisBounds>>>::Error;

    fn resolve_shape(&self, key: AddTile<Line, Auto>) -> Result<Self::Resolved, Self::Error> {
        let line = self.to(key.target);
        let shape = if let Some(surroundings) = self.to(key).surroundings() {
            let (mut size, count): (i32, i32) = Sign::ALL
                .into_iter()
                .filter_map(|sign| surroundings.part(sign))
                .map(|segmented| {
                    (
                        segmented
                            .segments
                            .iter()
                            .map(|area| {
                                self.to(*area).bounds()[key.target.direction.axis].extent() as i32
                            })
                            .sum(),
                        segmented.segments.len() as i32,
                    )
                })
                .reduce(|(size_acc, count_acc), (size, count)| (size_acc + size, count_acc + count))
                .unwrap();
            let gap = line.to_surface().gap();
            size = i32::max(0, size - gap as i32);
            let extent = size / (count + 1);
            let small_half = extent / 2;
            let large_half = extent - small_half;
            let location = line.bounds().side_location;
            let mut shape = AxisBounds::new(location, location);
            let total_bounds = self.to(key).total_bounds()[line.direction.axis];
            shape[line.direction.sign] += line.direction.sign * large_half;
            shape[!line.direction.sign] += !line.direction.sign * small_half;
            if shape[Negative] < total_bounds[Negative] {
                let diff = total_bounds[Negative] - shape[Negative];
                shape[Negative] += diff;
                shape[Positive] += diff;
            } else if shape[Positive] > total_bounds[Positive] {
                let diff = total_bounds[Positive] - shape[Positive];
                shape[Negative] += diff;
                shape[Positive] += diff;
            }
            shape
        } else {
            let location = line.bounds().side_location;
            AxisBounds::new(location, location)
        };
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

        let target = self.to(command.target);
        let neighbouring_line = if let Some(sentinel) = target.to_sentinel() {
            self.change_sentinel_links(
                *sentinel.to_sentinel_links(),
                Some(command.target),
                Some(Line::new(Tile(id), Tile(id), command.target.direction)),
            );
            None
        } else {
            let all_opposing = *target.to_all_opposing().unwrap();
            self.change_neighbours(
                all_opposing,
                Some(command.target),
                Some(Line::new(Tile(id), Tile(id), command.target.direction)),
            );
            Some(all_opposing)
        };
        self.change_neighbours(
            command.target,
            neighbouring_line,
            Some(Line::new(Tile(id), Tile(id), !command.target.direction)),
        );

        for sign in Sign::ALL {
            let cross_dir = Cardinal::new(!command.target.direction.axis, sign);
            let cross_end = self.to(Caret::new(command.target[sign], cross_dir));
            let mut cross_side = cross_end.to_group();
            if let Some(cross_opposing) = cross_side.to_all_opposing() {
                cross_side[command.target.direction.sign] = Tile(id);
                self.refresh_tile_connections(*cross_side, *cross_opposing);
            } else {
                self.add_connection(
                    *cross_end.to_sentinel().unwrap().to_sentinel_links(),
                    Caret::new(Tile(id), cross_dir),
                )
            }
        }

        self.execute(Transform::new(
            *self.to(Tile(id)).to_group(),
            AxisShape::new(command.target.direction.axis, command.shape),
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
                *self.to(command.target).to_side(dir).to_sentinel_links(),
                Caret::new(Tile(id), dir),
            );
        }

        Tile(id)
    }
}
