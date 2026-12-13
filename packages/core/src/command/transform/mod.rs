pub mod area;
pub mod surface;
pub mod hint;

use crate::area::Area;
use crate::command::UncheckedCommandExecutor;
use crate::error::{
    KeyedError, KeyedSnafu, LookupSnafu, QueryError, ValidationError, ValidationSnafu,
};
use crate::geometry::Axis::{Horizontal, Vertical};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{AreaBounds, Axis, NORTH_EAST, NORTH_WEST, SOUTH_EAST, SOUTH_WEST, Sign};
use crate::query::{BoundedQuery, Qry, Query, UncheckedQueryFactory};
use crate::{Graph, Node, StandardizableQuery, ToVariantsQuery};
use crate::query::KeyResolver;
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
pub trait TransformQuery: Query {
    fn surroundings(&self) -> Option<TransformSurroundings>;
    fn initial_bounds(&self) -> AreaBounds;

    fn axis(&self) -> Axis;

    fn total_bounds(&self) -> AreaBounds {
        let axis = self.axis();
        let mut result = self.initial_bounds();
        if let Some(surroundings) = self.surroundings() {
            for sign in Sign::ALL {
                if let Some(part) = surroundings.part(sign) {
                    result[axis] = result[axis].span(&(*self.graph()).to(part.area()).bounds()[axis])
                }
            }
        }
        result
    }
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

    fn axis(&self) -> Axis {
        match self.variants() {
            Node::Tile(tile) => tile.axis(),
            Node::Surface(_) => self.axis(),
        }
    }

    fn initial_bounds(&self) -> AreaBounds {
        match self.variants() {
            Node::Tile(tile) => tile.initial_bounds(),
            Node::Surface(_) => self.initial_bounds(),
        }
    }
}

impl<T, S> UncheckedCommandExecutor<Node<T, S>> for Graph
where
    T: Copy,
    S: Copy,
    Self: UncheckedCommandExecutor<T>
        + UncheckedCommandExecutor<S, Outcome = <Self as UncheckedCommandExecutor<T>>::Outcome>,
{
    type Outcome = <Self as UncheckedCommandExecutor<T>>::Outcome;

    fn execute(&mut self, command: Node<T, S>) -> Self::Outcome {
        match self.to(command).variants() {
            Node::Tile(tile) => self.execute(*tile),
            Node::Surface(surface) => self.execute(*surface),
        }
    }
}
impl<T, U, S, E> KeyResolver<Transform<T, S>> for Graph
where
    T: Copy + Display + Debug + 'static,
    U: Copy + Display + Debug + 'static,
    S: Copy + Debug + 'static,
    E: Error + 'static,
    Self: KeyResolver<T, Resolved=U>,
    Transform<T, S>: Copy + Display,
    for<'a> Qry<'a, Transform<U, S>>: StandardizableQuery<Error = E>,
{
    type Resolved = Transform<U, S>;

    type Error = KeyedError<Transform<T, S>, QueryError<<Self as KeyResolver<T>>::Error, E>>;

    fn resolve(&self, key: Transform<T, S>) -> Result<Self::Resolved, Self::Error> {
        let qry = (|| {
            (|| Ok(self.to(Transform::new(self.resolve(key.target)?, key.shape))))()
                .context(LookupSnafu)?
                .to_normalized()
                .to_validated()
                .context(ValidationSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })?;
        Ok(*qry)
    }
}

/// A special overload of key resolver for resolving the incomplete shape half of a transform key.
/// Potentially mitigates various issues with multi part keys by only resolving the shape part as a utility method for the key resolvers.
pub trait ShapeResolver<K>
where
    K: Display + Debug,
{

    type Resolved: Copy;
    type Error: Error + 'static;
    fn resolve_shape(&self, key: K) -> Result<Self::Resolved, Self::Error>;
}