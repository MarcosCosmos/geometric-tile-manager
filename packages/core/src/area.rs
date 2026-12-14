use crate::command::transform::SegmentedArea;
use crate::error::{KeyedError, KeyedSnafu, LookupSnafu, QueryError, ValidationSnafu};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{
    AreaBounds, Axis, AxisBounds, Cardinal, Diagonal, EAST, NORTH, NORTH_WEST, SOUTH, Sign, WEST,
};
use crate::graph::Graph;
use crate::navigation::RangeIter;

use crate::line::Line;
use crate::node::NodeKey;
use crate::query::{
    BoundedQuery, GroupInformation, GroupQuery, KeyResolver, Qry, StandardizableQuery,
};
use crate::query::{Query, SidedQuery, UncheckedQueryFactory};
use crate::surface::{InteriorQuery, Surface};
use crate::tile::Tile;
use geotm_macros::Shorthand;
use itertools::{Itertools, Tuples};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, Snafu};
use std::fmt::Debug;
use std::iter::Map;
use std::ops::{Index, IndexMut};
use uuid::Uuid;

/// Generally dividers will be clean lines that don't intersect any tiles,
/// but the start or end may or may not result in cutting through some tiles
/// Note: it is possible for a transform container to start and end with the same pair of ids and have no dividers.
///     in this case it is a single row/column or even single tile.
#[derive(Copy, Clone, Default, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("[{north_west:?}..{north_east:?}..{south_west:?}..{south_east:?}]")]
pub struct Area<K = Tile> {
    #[serde(bound = "K: Serialize + DeserializeOwned")]
    pub north_west: K,
    #[serde(bound = "K: Serialize + DeserializeOwned")]
    pub north_east: K,
    #[serde(bound = "K: Serialize + DeserializeOwned")]
    pub south_west: K,
    #[serde(bound = "K: Serialize + DeserializeOwned")]
    pub south_east: K,
}

impl<N> From<N> for Area<N>
where
    N: Copy,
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

impl From<Area<Uuid>> for Area {
    fn from(value: Area<Uuid>) -> Self {
        Self {
            north_west: Tile(value.north_west),
            north_east: Tile(value.north_east),
            south_west: Tile(value.south_west),
            south_east: Tile(value.south_east),
        }
    }
}

impl<K> Area<K> {
    pub fn new(north_west: K, north_east: K, south_west: K, south_east: K) -> Self {
        Self {
            north_west,
            north_east,
            south_west,
            south_east,
        }
    }
}

impl<K> Index<Diagonal> for Area<K> {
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
            } => &self.south_west,
            Diagonal {
                horizontal: Positive,
                vertical: Negative,
            } => &self.north_east,
            Diagonal {
                horizontal: Positive,
                vertical: Positive,
            } => &self.south_east,
        }
    }
}

impl<K> IndexMut<Diagonal> for Area<K>
where
    K: NodeKey,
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
            } => &mut self.south_west,
            Diagonal {
                horizontal: Positive,
                vertical: Negative,
            } => &mut self.north_east,
            Diagonal {
                horizontal: Positive,
                vertical: Positive,
            } => &mut self.south_east,
        }
    }
}

pub trait AreaQuery: Query {
    type SegmentIter: Iterator<Item = <Self::Context as UncheckedQueryFactory>::Query<Area>>;
    fn to_corner(self, corner: Diagonal) -> <Self::Context as UncheckedQueryFactory>::Query<Tile>;

    fn to_segmented(self, axis: Axis) -> SegmentedArea;

    fn to_segments(self, axis: Axis) -> Self::SegmentIter;
    /// Constrain an area by updating one of its sides with a line.
    /// Useful for constraining selection areas e.g. delete selections cannot include the deleted tile, and generally need to start from a given line.
    /// Note: the resulting area may become invalid. If not pre-asserted, check with into_validated!
    fn with_side(self, constraint: Line) -> Self;
    fn to_lines(
        self,
        axis: Axis,
    ) -> RangeIter<<Self::Context as UncheckedQueryFactory>::Query<Line>, Sign>;
}

impl SidedQuery for Qry<'_, Area> {
    type Side = Line;

    fn to_side(
        self,
        side: Cardinal,
    ) -> <Self::Context as UncheckedQueryFactory>::Query<Self::Side> {
        let [neg, pos] = side.to_diagonals();
        self.to(Line::new(self[neg], self[pos], side))
    }
}

impl BoundedQuery<AreaBounds> for Qry<'_, Area> {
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
        Cardinal::ALL
            .iter()
            .all(|&dir| self.to_side(dir).is_connected())
    }
}

impl GroupQuery for Qry<'_, Area> {
    type Component = Tile;

    fn to_singular(
        self,
    ) -> Option<<Self::Context as UncheckedQueryFactory>::Query<Self::Component>> {
        let mut deduped = Diagonal::ALL.into_iter().map(|dir| self[dir]).dedup();
        if let Some(first) = deduped.next()
            && deduped.next().is_none()
        {
            Some(self.to(first))
        } else {
            None
        }
    }
}

#[derive(Debug, Snafu)]
pub enum AreaError {
    #[snafu(display("An Area cannot span multiple surfaces"))]
    MultipleSurfaces,
    #[snafu(display("The following sides were in the wrong order: {bad_sides:?}"))]
    WrongOrder { bad_sides: Vec<Cardinal> },
}

impl AreaQuery for Qry<'_, Area> {
    type SegmentIter = Map<
        Tuples<
            RangeIter<<Self::Context as UncheckedQueryFactory>::Query<Line>, Sign>,
            (
                <Self::Context as UncheckedQueryFactory>::Query<Line>,
                <Self::Context as UncheckedQueryFactory>::Query<Line>,
            ),
        >,
        fn(
            (
                <Self::Context as UncheckedQueryFactory>::Query<Line>,
                <Self::Context as UncheckedQueryFactory>::Query<Line>,
            ),
        ) -> <Self::Context as UncheckedQueryFactory>::Query<Area>,
    >;

    fn to_corner(self, corner: Diagonal) -> <Self::Context as UncheckedQueryFactory>::Query<Tile> {
        self.to(self[corner])
    }

    fn to_segmented(self, axis: Axis) -> SegmentedArea {
        SegmentedArea::new(self.to_segments(axis).map(|qry| *qry).collect(), axis)
    }

    fn to_segments(self, axis: Axis) -> Self::SegmentIter {
        debug_assert!(self.is_connected());
        self.to_lines(axis)
            .tuples()
            .map(|(start, end)| start.to(Area::default()).with_side(*start).with_side(*end))
    }

    /// Constrain an area by updating one of its sides with a line.
    /// Useful for constraining selection areas e.g. delete selections cannot include the deleted tile, and generally need to start from a given line.
    /// Note: the resulting area may become invalid. If not pre-asserted, check with into_validated!
    fn with_side(mut self, side: Line) -> Self {
        for (dir, sign) in side.side.to_diagonals().into_iter().zip(Sign::ALL) {
            self[dir] = side[sign]
        }
        self
    }

    fn to_lines(
        self,
        axis: Axis,
    ) -> RangeIter<<Self::Context as UncheckedQueryFactory>::Query<Line>, Sign> {
        let [start, end] = axis.to_cardinals().map(|direction| self.to_side(direction));
        RangeIter::new(start, end, Positive)
    }
}

impl InteriorQuery for Qry<'_, Area> {
    fn to_surface(self) -> <Self::Context as UncheckedQueryFactory>::Query<Surface> {
        self.to_corner(NORTH_WEST).to_surface()
    }
}

impl StandardizableQuery for Qry<'_, Area> {
    type Error = KeyedError<Area, AreaError>;

    fn to_validated(self) -> Result<Self, Self::Error> {
        (|| {
            if Diagonal::ALL
                .map(|diagonal| self.to_corner(diagonal).to_surface().0)
                .iter()
                .dedup()
                .count()
                != 1
            {
                MultipleSurfacesSnafu.fail()?
            } else {
                let bad_sides: Vec<Cardinal> = Cardinal::ALL
                    .into_iter()
                    .filter(|&side| self.to_side(side).to_validated().is_err())
                    .collect();
                if !bad_sides.is_empty() {
                    WrongOrderSnafu { bad_sides }.fail()
                } else {
                    Ok(self)
                }
            }
        })()
        .with_context(|_| KeyedSnafu { key: *self })
    }
}

impl KeyResolver<Area> for Graph {
    type Resolved = Area;

    type Error = KeyedError<
        Area,
        QueryError<
            <Self as KeyResolver<Tile>>::Error,
            <Qry<'static, Area> as StandardizableQuery>::Error,
        >,
    >;

    fn resolve(&self, key: Area) -> Result<Self::Resolved, Self::Error> {
        let qry = (|| {
            (|| {
                let mut result = Area::default();
                for dir in Diagonal::ALL {
                    result[dir] = self.resolve(key[dir])?
                }
                Ok(self.to(result))
            })()
            .context(LookupSnafu)?
            .to_normalized()
            .to_validated()
            .context(ValidationSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })?;
        Ok(*qry)
    }
}

impl KeyResolver<Area<Uuid>> for Graph {
    type Resolved = <Self as KeyResolver<Area>>::Resolved;

    type Error = <Self as KeyResolver<Area>>::Error;

    fn resolve(&self, key: Area<Uuid>) -> Result<Self::Resolved, Self::Error> {
        let key: Area = key.into();
        self.resolve(key)
    }
}
