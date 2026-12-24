pub mod area;
pub mod hint;
pub mod surface;

use crate::Node;
use crate::area::Area;
use crate::command::UncheckedCommandExecutor;
use crate::error::{EithErr, KeyedError, KeyedSnafu, LeftSnafu, RightSnafu};
use crate::geometry::Axis::{Horizontal, Vertical};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{AreaBounds, Axis, NORTH_EAST, NORTH_WEST, SOUTH_EAST, SOUTH_WEST, Sign};
use crate::prelude::*;
use crate::query::KeyResolver;
use crate::query::{BoundedInformation, Qry, Query};
use geotm_macros::Shorthand;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, Snafu};
use std::error::Error;
use std::fmt::{Debug, Display};

/// todo: transforming a surface by one axis might get weird with the gap so I'll have to redesign the params?
#[derive(Copy, Clone, Default, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("Transform({target:?}, {shape:?})")]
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

impl IntoIterator for TransformSurroundings {
    type Item = SegmentedArea;
    type IntoIter = std::iter::Flatten<std::array::IntoIter<Option<SegmentedArea>, 2>>;

    fn into_iter(self) -> Self::IntoIter {
        match self {
            TransformSurroundings::Negative(fragment)
            | TransformSurroundings::Positive(fragment) => {
                [Some(fragment), None].into_iter().flatten()
            }
            TransformSurroundings::Bidirectional(neg, pos) => {
                [Some(neg), Some(pos)].into_iter().flatten()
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
        let mut result = self.initial_bounds();
        if let Some(surroundings) = self.surroundings() {
            for sign in Sign::ALL {
                if let Some(part) = surroundings.part(sign) {
                    for axis in Axis::ALL {
                        result[axis] =
                            result[axis].span(&(*self.graph()).to(part.area()).bounds()[axis])
                    }
                }
            }
        }
        result
    }
}

#[derive(Debug, Snafu)]
#[snafu(visibility(pub(crate)))]
pub enum TransformError {
    /// The area to transform is not well-formed! To be transformable, both sides of the area along the axis that is not being transformed must be well-formed lines (straight and connected)
    Malformed,
    /// The requested bounds is malformed (the negative end lies after the positive end).
    InvertedBounds,
    /// Selected a surface when it was non-empty.
    UnnecessarySentinel,
    /// Unable to transform the surrounding area to satisfy the requested action
    IncompatibleSurroundings,
    // There is insufficient space available for the requested size
    InsufficientSpace,
}

impl<T, S> TransformQuery for Qry<'_, Node<T, S>>
where
    T: Copy,
    S: Copy,
    for<'a> Qry<'a, T>: TransformQuery,
    for<'a> Qry<'a, S>: TransformQuery,
{
    fn surroundings(&self) -> Option<TransformSurroundings> {
        self.variants()
            .tile()
            .as_ref()
            .and_then(TransformQuery::surroundings)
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

impl<C, T, S> UncheckedCommandExecutor<Node<T, S>> for C
where
    T: Copy,
    S: Copy,
    Self: UncheckedCommandExecutor<T>
        + UncheckedCommandExecutor<S, Outcome = <Self as UncheckedCommandExecutor<T>>::Outcome>,
{
    type Outcome = <Self as UncheckedCommandExecutor<T>>::Outcome;

    fn execute(&mut self, command: Node<T, S>) -> Self::Outcome {
        match command {
            Node::Tile(tile) => self.execute(tile),
            Node::Surface(surface) => self.execute(surface),
        }
    }
}

/// A special overload of key resolver for resolving the incomplete shape half of a transform key.
/// Facilitates recombination a little better than just having one KeyResolver, especially given how "principled" Rust traits are.
pub trait ShapeResolver<K>
where
    K: Display + Debug,
{
    type Resolved: Copy;
    type Error: Error + 'static;
    fn resolve_shape(&self, key: K) -> Result<Self::Resolved, Self::Error>;
}

#[macro_export]
macro_rules! transform_key_resolver {
    ($command:ident) => {
        impl<C, K, S, Q, R, E, F> KeyResolver<$command<K, S>> for C
        where
            K: Copy + Display + Debug + 'static,
            S: Copy + Display + Debug + 'static,
            Q: Copy + Display + Debug + 'static,
            R: Copy, // note: this should be R and not a $command<Q,Z> because sometimes we need to return an enum of multiple $command variants (usually Node)
            E: Error + 'static,
            F: Error + 'static,
            Self: KeyResolver<K, Resolved = Q, Error = E>
                + ShapeResolver<$command<Q, S>, Resolved = R, Error = F>,
        {
            type Resolved = R;

            type Error = KeyedError<$command<K, S>, EithErr<E, F>>;

            fn resolve(&self, key: $command<K, S>) -> Result<Self::Resolved, Self::Error> {
                (|| {
                    self.resolve_shape($command::new(
                        self.resolve(key.target).context(LeftSnafu)?,
                        key.shape,
                    ))
                    .context(RightSnafu)
                })()
                .with_context(|_| KeyedSnafu { key })
            }
        }
    };
}

transform_key_resolver!(Transform);
