pub mod area;
pub mod surface;

use crate::area::Area;
use crate::command::Command;
use crate::error::ValidationError;
use crate::geometry::Axis::{Horizontal, Vertical};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{
    AreaBounds, Axis, NORTH_EAST, NORTH_WEST, SOUTH_EAST, SOUTH_WEST, Sign,
};
use crate::key::{Key};
use crate::query::{BoundedQuery};
use geotm_macros::{Key, ValidationError};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::Snafu;
use std::fmt::{Debug, Display, Formatter};
/// todo: transforming a surface by one axis might get weird with the gap so I'll have to redesign the params?
#[derive(Copy, Clone, Debug, Eq, PartialEq, Key, Serialize, Deserialize, Command)]
pub struct Transform<K, S>
where K: Key,
    S: Key,
{
    #[serde(bound = "K: Serialize + DeserializeOwned")]
    pub target: K,
    #[serde(bound = "S: Serialize + DeserializeOwned")]
    pub shape: S,
}

impl<K, S> Transform<K, S>
where K: Key,
      S: Key,
{
    pub fn new(target: K, shape: S) -> Self {
        Self {
            target,
            shape,
        }
    }
}

impl<K, S> Display for Transform<K, S>
where K: Key,
      S: Key,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "TransformArea({},{})",
            self.target, self.shape
        )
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
    /// Unable to transform the surrounding area to satisfy the requested bounds
    IncompatibleSurroundings,
    // There is insufficient space available for the requested size
    InsufficientSpace,
}
