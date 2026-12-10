pub mod area;
pub mod surface;

use crate::area::Area;
use crate::command::RawCommandExecutor;
use crate::error::{
    KeyedError, KeyedSnafu, LookupSnafu, QueryError, ValidationError, ValidationSnafu,
};
use crate::geometry::Axis::{Horizontal, Vertical};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{AreaBounds, Axis, NORTH_EAST, NORTH_WEST, SOUTH_EAST, SOUTH_WEST, Sign};
use crate::query::{BoundedQuery, Qry, Query};
use crate::{
    AddTile, AxisShape, Caret, Graph, Line, Node, StandardizableQuery, Surface, SurfaceShape, Tile,
    ToQuery, ToVariantsQuery, TryToQuery,
};
use geotm_macros::{Shorthand, ValidationError};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, Snafu};
use std::error::Error;
use std::fmt::{Debug, Display};

/// todo: transforming a surface by one axis might get weird with the gap so I'll have to redesign the params?
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("Transform({target}, {shape})")]
pub struct Transform<T, S> {
    #[serde(bound = "T: Serialize + DeserializeOwned")]
    pub target: T,
    #[serde(bound = "S: Serialize + DeserializeOwned")]
    pub shape: S,
}

impl<T, S> Transform<T, S> {
    pub fn new(target: T, shape: S) -> Self {
        Self { target, shape }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SegmentedArea {
    pub segments: Vec<Area>,
    pub axis: Axis,
}

impl SegmentedArea {
    pub fn new(segments: Vec<Area>, axis: Axis) -> Self {
        Self { segments, axis }
    }

    pub fn area(&self) -> Area {
        let start = self.segments.first().unwrap();
        let end = self.segments.last().unwrap();
        match self.axis {
            Horizontal => Area::new(
                start[NORTH_WEST],
                end[NORTH_EAST],
                start[SOUTH_WEST],
                end[SOUTH_EAST],
            ),
            Vertical => Area::new(
                start[NORTH_WEST],
                start[NORTH_EAST],
                end[SOUTH_WEST],
                end[SOUTH_EAST],
            ),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub enum TransformSurroundings {
    Negative(SegmentedArea),
    Positive(SegmentedArea),
    Bidirectional(SegmentedArea, SegmentedArea),
}

impl TransformSurroundings {
    pub fn new(neg: Option<SegmentedArea>, pos: Option<SegmentedArea>) -> Option<Self> {
        match (neg, pos) {
            (Some(negative), None) => Some(Self::Negative(negative)),
            (None, Some(positive)) => Some(Self::Positive(positive)),
            (Some(negative), Some(positive)) => Some(Self::Bidirectional(negative, positive)),
            (None, None) => None,
        }
    }
    pub fn part(&self, sign: Sign) -> Option<&SegmentedArea> {
        match (sign, self) {
            (Negative, TransformSurroundings::Negative(fragment))
            | (Positive, TransformSurroundings::Positive(fragment))
            | (Negative, TransformSurroundings::Bidirectional(fragment, _))
            | (Positive, TransformSurroundings::Bidirectional(_, fragment)) => Some(fragment),
            _ => None,
        }
    }
    pub fn area(&self) -> Area {
        match self {
            TransformSurroundings::Negative(neg) => neg.area(),
            TransformSurroundings::Positive(pos) => pos.area(),
            TransformSurroundings::Bidirectional(neg, pos) => {
                let start = neg.segments.first().unwrap();
                let end = pos.segments.last().unwrap();
                match neg.axis {
                    Horizontal => Area::new(
                        start[NORTH_WEST],
                        end[NORTH_EAST],
                        start[SOUTH_WEST],
                        end[SOUTH_EAST],
                    ),
                    Vertical => Area::new(
                        start[NORTH_WEST],
                        start[NORTH_EAST],
                        end[SOUTH_WEST],
                        end[SOUTH_EAST],
                    ),
                }
            }
        }
    }
}

// todo: when we refactor XInformation traits into structs with derived provider traits, the existing TransformDetails will become that struct for transform queries.
pub trait TransformQuery: BoundedQuery<AreaBounds> {
    fn surroundings(&self) -> Option<TransformSurroundings>;
}

#[derive(Debug, Snafu, ValidationError)]
#[snafu(visibility(pub(crate)))]
pub enum TransformError {
    /// The area to transform is not cleanly connected! To be transformable, all sides of the area must be a straight line of parallel tiles.
    NotConnected,
    /// The requested bounds is malformed (the negative end lies after the positive end).
    InvertedBounds,
    /// Selected a surface when it was non-empty.
    UnnecessarySentinel,
    /// Unable to transform the surrounding area to satisfy the requested action
    IncompatibleSurroundings,
    // There is insufficient space available for the requested size
    InsufficientSpace,
}

impl<T, S> BoundedQuery<AreaBounds> for Qry<'_, Node<T, S>>
where
    T: Copy,
    S: Copy,
    for<'a> Qry<'a, T>: TransformQuery,
    for<'a> Qry<'a, S>: TransformQuery,
{
    fn bounds(&self) -> AreaBounds {
        match self.variants() {
            Node::Tile(tile) => tile.bounds(),
            Node::Surface(surface) => surface.bounds(),
        }
    }
}

impl<'a, T, S> StandardizableQuery for Qry<'a, Node<T, S>>
where
    T: Copy,
    S: Copy,
    Qry<'a, T>: StandardizableQuery,
    Qry<'a, S>: StandardizableQuery,
{
    type Error = Node<<Qry<'a, T> as StandardizableQuery>::Error,<Qry<'a, S> as StandardizableQuery>::Error>;

    fn to_normalized(self) -> Self {
        self.to(match self.variants() {
            Node::Tile(tile) => Node::Tile(*tile.to_normalized()),
            Node::Surface(surface) => Node::Surface(*surface.to_normalized()),
        })
    }

    fn to_validated(self) -> Result<Self, Self::Error> {
        match self.variants() {
            Node::Tile(tile) => {
                tile.to_validated().map_err(Node::Tile)?;
            },
            Node::Surface(surface) => {
                surface.to_validated().map_err(Node::Surface)?;
            },
        }
        Ok(self)
    }
}

impl<T, S> TransformQuery for Qry<'_, Node<T, S>>
where
    T: Copy,
    S: Copy,
    for<'a> Qry<'a, T>: TransformQuery,
    for<'a> Qry<'a, S>: TransformQuery,
{
    fn surroundings(&self) -> Option<TransformSurroundings> {
        match self.variants() {
            Node::Tile(tile) => tile.surroundings(),
            Node::Surface(_) => None,
        }
    }
}

impl<T, S> RawCommandExecutor<Node<T, S>> for Graph
where
    T: Copy,
    S: Copy,
    Self: RawCommandExecutor<T>
        + RawCommandExecutor<S, Outcome = <Self as RawCommandExecutor<T>>::Outcome>,
{
    type Outcome = <Self as RawCommandExecutor<T>>::Outcome;

    fn execute(&mut self, command: Node<T, S>) -> Self::Outcome {
        match self.to(command).variants() {
            Node::Tile(tile) => self.execute(*tile),
            Node::Surface(surface) => self.execute(*surface),
        }
    }
}
impl<T, S, E> TryToQuery<Transform<T, S>> for Graph
where
    T: Copy + Display + Debug + 'static,
    S: Copy + Debug + 'static,
    E: Error + 'static,
    Self: TryToQuery<T, OutKey = T>,
    Transform<T, S>: Copy + Display,
    for<'a> Qry<'a, Transform<T, S>>: StandardizableQuery<Error = E>,
{
    type OutKey = Transform<T, S>;

    type Error = KeyedError<Transform<T, S>, QueryError<<Self as TryToQuery<T>>::Error, E>>;

    fn try_to(&self, key: Transform<T, S>) -> Result<Qry<Self::OutKey>, Self::Error> {
        (|| {
            (|| Ok(self.to(Transform::new(*self.try_to(key.target)?, key.shape))))()
                .context(LookupSnafu)?
                .to_normalized()
                .to_validated()
                .context(ValidationSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}
