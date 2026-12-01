use crate::command::transform::SegmentedArea;
use crate::context::QueryContext;
use crate::error::{KeyedError, KeyedSnafu, QueryError, ValidationError};
use crate::geometry::Axis::{Horizontal, Vertical};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{
    AreaBounds, Axis, AxisBounds, Cardinal, Diagonal, EAST, NORTH, NORTH_EAST, NORTH_WEST, SOUTH,
    SOUTH_EAST, SOUTH_WEST, Sign, WEST,
};
use crate::graph::Graph;
use crate::iter::{IterExt, IterativeQueryNavigation, RangeIter};
use crate::key::{QueryKey, query_impl};
use crate::line::{Line, LineQuery};
use crate::node::CanonNode;
use crate::query::{
    ElementInformation, ElementInformation1D, ElementInformation2D, ElementKind, GroupInformation,
    Qry, Query, Standardisation, ToQuery,
};
use crate::surface::Surface;
use crate::tile::Tile;
use geotm_macros::{Encode, QueryKey, ValidationError};
use itertools::Itertools;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, Snafu};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::fmt::{Debug, Display, Formatter};
use std::ops::{Index, IndexMut};

/// Generally dividers will be clean lines that don't intersect any tiles,
/// but the start or end may or may not result in cutting through some tiles
/// Note: it is possible for a transform container to start and end with the same pair of ids and have no dividers.
///     in this case it is a single row/column or even single tile.
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, QueryKey, Encode)]
#[encode("[{north_west}..{north_east}..{south_west}..{south_east}]")]
pub struct Area<K = Tile>
where
    K: QueryKey,
{
    #[serde(bound(deserialize = "K: QueryKey"))]
    pub north_west: K,
    #[serde(bound(deserialize = "K: QueryKey"))]
    pub north_east: K,
    #[serde(bound(deserialize = "K: QueryKey"))]
    pub south_west: K,
    #[serde(bound(deserialize = "K: QueryKey"))]
    pub south_east: K,
}

impl<N> From<N> for Area<N>
where
    N: QueryKey,
{
    fn from(value: N) -> Self {
        Area {
            north_west: value,
            north_east: value,
            south_west: value,
            south_east: value,
        }
    }
}

query_impl! { From<Tile> for Area }

impl<K> Area<K>
where
    K: QueryKey,
{
    pub fn new(north_west: K, north_east: K, south_west: K, south_east: K) -> Self {
        Self {
            north_west,
            north_east,
            south_west,
            south_east,
        }
    }
}

impl<K> Index<Diagonal> for Area<K>
where
    K: QueryKey,
{
    type Output = K;

    fn index(&self, index: Diagonal) -> &Self::Output {
        match index {
            Diagonal {
                horizontal: Negative,
                vertical: Negative,
            } => &self.north_west,
            Diagonal {
                horizontal: Negative,
                vertical: Positive,
            } => &self.north_east,
            Diagonal {
                horizontal: Positive,
                vertical: Negative,
            } => &self.south_west,
            Diagonal {
                horizontal: Positive,
                vertical: Positive,
            } => &self.south_east,
        }
    }
}

impl<K> IndexMut<Diagonal> for Area<K>
where
    K: CanonNode,
{
    fn index_mut(&mut self, index: Diagonal) -> &mut Self::Output {
        match index {
            Diagonal {
                horizontal: Negative,
                vertical: Negative,
            } => &mut self.north_west,
            Diagonal {
                horizontal: Negative,
                vertical: Positive,
            } => &mut self.north_east,
            Diagonal {
                horizontal: Positive,
                vertical: Negative,
            } => &mut self.south_west,
            Diagonal {
                horizontal: Positive,
                vertical: Positive,
            } => &mut self.south_east,
        }
    }
}

pub trait AreaQuery: ToQuery {
    fn to_side(self, side: Cardinal) -> Self::Query<Line>;
    fn to_corner(self, corner: Diagonal) -> Self::Query<Tile>;

    fn to_segmented(self, axis: Axis) -> SegmentedArea {
        SegmentedArea::new(self.to_segments(axis).collect(), axis)
    }

    fn to_segments(self, axis: Axis) -> impl Iterator<Item = Area>;
    /// Constrain an area by updating one of its sides with a line.
    /// Useful for constraining selection areas e.g. delete selections cannot include the deleted tile, and generally need to start from a given line.
    /// Note: the resulting area may become invalid. If not pre-asserted, check with into_validated!
    fn with_side(self, constraint: Line) -> Self;
    fn to_lines(self, axis: Axis) -> RangeIter<Self::Query<Line>, Sign>;
}

impl ElementInformation for Qry<'_, Area> {
    fn kind(&self) -> ElementKind {
        ElementKind::Tile
    }
}

impl ElementInformation2D for Qry<'_, Area> {
    fn bounds(&self) -> AreaBounds {
        AreaBounds::new(
            AxisBounds::new(
                self.to_side(WEST).bounds().side_location,
                self.to_side(EAST).bounds().side_location,
            ),
            AxisBounds::new(
                self.to_side(NORTH).bounds().side_location,
                self.to_side(SOUTH).bounds().side_location,
            ),
        )
    }
}

impl GroupInformation for Qry<'_, Area> {
    fn is_connected(&self) -> bool {
        self.to_side(NORTH).is_connected()
            && self.to_side(EAST).is_connected()
            && self.to_side(SOUTH).is_connected()
            && self.to_side(WEST).is_connected()
    }
}

#[derive(Debug, Snafu, ValidationError)]
pub enum AreaError {
    #[snafu(display("An Area cannot span multiple surfaces"))]
    MultipleSurfaces,
    #[snafu(display("The following sides were in the wrong order: {bad_sides:?}"))]
    WrongOrder { bad_sides: Vec<Cardinal> },
}

impl<'a> AreaQuery for Qry<'a, Area> {
    fn to_side(self, side: Cardinal) -> Qry<'a, Line> {
        self.to(match side {
            Cardinal {
                axis: Horizontal,
                sign: Negative,
            } => Line::new(self.north_west, self.south_west, side),
            Cardinal {
                axis: Horizontal,
                sign: Positive,
            } => Line::new(self.north_east, self.south_east, side),
            Cardinal {
                axis: Vertical,
                sign: Negative,
            } => Line::new(self.north_east, self.north_west, side),
            Cardinal {
                axis: Vertical,
                sign: Positive,
            } => Line::new(self.south_east, self.south_west, side),
        })
    }

    fn to_corner(self, corner: Diagonal) -> Qry<'a, Tile> {
        self.to(self[corner])
    }

    fn to_segments(self, axis: Axis) -> impl Iterator<Item = Area> {
        debug_assert!(self.is_connected());

        self.to_lines(axis)
            .tuples()
            .map(move |(start, end)| match axis {
                Horizontal => Area {
                    north_west: start[Negative],
                    north_east: end[Negative],
                    south_east: end[Positive],
                    south_west: start[Positive],
                },
                Vertical => Area {
                    north_west: start[Negative],
                    north_east: start[Positive],
                    south_west: end[Negative],
                    south_east: end[Positive],
                },
            })
    }

    /// Constrain an area by updating one of its sides with a line.
    /// Useful for constraining selection areas e.g. delete selections cannot include the deleted tile, and generally need to start from a given line.
    /// Note: the resulting area may become invalid. If not pre-asserted, check with into_validated!
    fn with_side(mut self, side: Line) -> Self {
        match side.side {
            Cardinal {
                axis: Horizontal,
                sign: Negative,
            } => {
                self[NORTH_WEST] = side[Negative];
                self[SOUTH_WEST] = side[Positive];
            }
            Cardinal {
                axis: Horizontal,
                sign: Positive,
            } => {
                self[NORTH_EAST] = side[Negative];
                self[SOUTH_EAST] = side[Positive];
            }
            Cardinal {
                axis: Vertical,
                sign: Negative,
            } => {
                self[NORTH_WEST] = side[Negative];
                self[NORTH_EAST] = side[Positive];
            }
            Cardinal {
                axis: Vertical,
                sign: Positive,
            } => {
                self[SOUTH_WEST] = side[Negative];
                self[SOUTH_EAST] = side[Positive];
            }
        }
        self
    }

    fn to_lines(self, axis: Axis) -> RangeIter<Qry<'a, Line>, Sign> {
        let [start, end] = axis.to_cardinals().map(|direction| self.to_side(direction));
        RangeIter::new(start, end, Positive)
    }
}

impl Standardisation for Qry<'_, Area> {
    type Error = AreaError;

    fn to_validated(self) -> Result<Self, AreaError> {
        if Diagonal::ALL
            .map(|diagonal| Qry::<Surface>::from(self.to_corner(diagonal)).0)
            .iter()
            .collect::<HashSet<_>>()
            .len()
            != 1
        {
            Err(AreaError::MultipleSurfaces)
        } else {
            let bad_sides: Vec<Cardinal> = Cardinal::ALL
                .into_iter()
                .filter(|&side| self.to_side(side).to_validated().is_err())
                .collect();
            if !bad_sides.is_empty() {
                Err(AreaError::WrongOrder { bad_sides })
            } else {
                Ok(self)
            }
        }
    }
}

impl QueryContext<Area> for Graph {
    type OutKey = Area;

    type ErrorDetail = QueryError<Tile, <Self as QueryContext<Tile>>::ErrorDetail, AreaError>;

    fn resolve(
        &self,
        key: Area,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Area, Self::ErrorDetail>> {
        (|| {
            Ok(self
                .to(Area {
                    north_west: *self.resolve(key.north_west)?,
                    north_east: *self.resolve(key.north_east)?,
                    south_east: *self.resolve(key.south_east)?,
                    south_west: *self.resolve(key.south_west)?,
                })
                .to_validated()?)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}
