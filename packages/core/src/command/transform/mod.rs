pub mod area;
pub mod surface;

use crate::area::Area;
use crate::command::Command;
use crate::error::ValidationError;
use crate::geometry::Axis::{Horizontal, Vertical};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{AreaBounds, Axis, AxisBounds, Sign, NORTH_EAST, NORTH_WEST, SOUTH_EAST, SOUTH_WEST};
use crate::key::QueryKey;
use crate::query::{Bounded, Information, Standardisation};
use geotm_macros::{QueryKey, ValidationError};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::Snafu;
use std::fmt::{Debug, Display, Formatter};
/// todo: transforming a surface by one axis might get weird with the gap so I'll have to redesign the params?
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, QueryKey, Command)]
pub struct Transform<K, G = AxisBounds>
where
    K: QueryKey,
    G: 'static + Copy + Clone + Debug + Eq + PartialEq + Serialize + Display + DeserializeOwned,
{
    #[serde(bound(deserialize = "K: QueryKey"))]
    pub target: K,
    pub axis: Axis,
    #[serde(bound(deserialize = "G: DeserializeOwned"))]
    pub shape: G,
}

impl<K, B> Transform<K, B>
where
    K: QueryKey,
    B: 'static + Copy + Clone + Debug + Eq + PartialEq + Serialize + Display + DeserializeOwned,
{
    pub fn new(target: K, axis: Axis, intended_bounds: B) -> Self {
        Self {
            target,
            axis,
            shape: intended_bounds,
        }
    }
}

impl<K, B> Display for Transform<K, B>
where
    K: QueryKey,
    B: 'static + Copy + Clone + Debug + Eq + PartialEq + Serialize + Display + DeserializeOwned,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "TransformArea({},{},{})",
            self.target, self.axis, self.shape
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
pub trait TransformInformation: Information + Bounded<AreaBounds> {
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
