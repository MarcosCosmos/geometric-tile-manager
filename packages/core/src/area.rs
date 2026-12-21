use crate::command::transform::SegmentedArea;
use crate::error::{EithErr, KeyedError, KeyedSnafu, LeftSnafu, RightSnafu};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{
    AreaBounds, Axis, AxisBounds, Cardinal, Diagonal, EAST, NORTH, NORTH_WEST, SOUTH, Sign, WEST,
};
use crate::iter::RangeIter;
use std::error::Error;

use crate::line::Line;
use crate::node::NodeKey;
use crate::query::{BoundedInformation, GroupInformation, GroupQuery, KeyResolver, Qry};
use crate::query::{Query, QueryFactory, QueryKinds, SidedQuery};
use crate::surface::{InteriorQuery, Surface};
use crate::tile::Tile;
use geotm_macros::Shorthand;
use itertools::{Itertools, Tuples};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, Snafu, ensure};
use std::fmt::{Debug, Display};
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

    pub fn side(&self, direction: Cardinal) -> Line<K>
    where
        K: Copy,
    {
        let [neg, pos] = direction.to_diagonals();
        Line::new(self[neg], self[pos], direction)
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
    type SegmentIter: Iterator<Item = <Self::Kinds as QueryKinds>::Query<Area>>;
    fn to_corner(self, corner: Diagonal) -> <Self::Kinds as QueryKinds>::Query<Tile>;

    fn to_segmented(self, axis: Axis) -> SegmentedArea;

    fn to_segments(self, axis: Axis) -> Self::SegmentIter;
    /// Constrain an area by updating one of its sides with a line.
    /// Useful for constraining selection areas e.g. delete selections cannot include the deleted tile, and generally need to start from a given line.
    /// Note: the resulting area may become invalid. If not pre-asserted, check with into_validated!
    fn with_side(self, constraint: Line) -> Self;
    fn to_lines(self, axis: Axis) -> RangeIter<<Self::Kinds as QueryKinds>::Query<Line>, Sign>;
}

impl SidedQuery for Qry<'_, Area> {
    type Side = Line;

    fn to_side(self, direction: Cardinal) -> <Self::Kinds as QueryKinds>::Query<Self::Side> {
        self.to(self.side(direction))
    }
}

impl BoundedInformation for Qry<'_, Area> {
    type Bounds = AreaBounds;
    fn bounds(&self) -> Self::Bounds {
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

    fn is_straight(&self) -> bool {
        Cardinal::ALL
            .iter()
            .all(|&dir| self.to_side(dir).is_straight())
    }

    fn has_valid_bounds(&self) -> bool {
        Cardinal::ALL
            .iter()
            .all(|&dir| self.to_side(dir).has_valid_bounds())
    }
}

impl GroupQuery for Qry<'_, Area> {
    type Component = Tile;

    fn to_singular(self) -> Option<<Self::Kinds as QueryKinds>::Query<Self::Component>> {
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
            RangeIter<<Self::Kinds as QueryKinds>::Query<Line>, Sign>,
            (
                <Self::Kinds as QueryKinds>::Query<Line>,
                <Self::Kinds as QueryKinds>::Query<Line>,
            ),
        >,
        fn(
            (
                <Self::Kinds as QueryKinds>::Query<Line>,
                <Self::Kinds as QueryKinds>::Query<Line>,
            ),
        ) -> <Self::Kinds as QueryKinds>::Query<Area>,
    >;

    fn to_corner(self, corner: Diagonal) -> <Self::Kinds as QueryKinds>::Query<Tile> {
        self.to(self[corner])
    }

    fn to_segmented(self, axis: Axis) -> SegmentedArea {
        SegmentedArea::new(self.to_segments(axis).map(|qry| *qry).collect(), axis)
    }

    fn to_segments(self, axis: Axis) -> Self::SegmentIter {
        debug_assert!(self.is_connected()); // is connected should hold even though we do allow non-straight lines.
        self.to_lines(axis)
            .tuples()
            .map(|(start, end)| start.to(Area::default()).with_side(*start).with_side(*end))
    }

    /// Constrain an area by updating one of its sides with a line.
    /// Useful for constraining selection areas e.g. delete selections cannot include the deleted tile, and generally need to start from a given line.
    /// Note: the resulting area may become invalid. If not pre-asserted, check with into_validated!
    fn with_side(mut self, side: Line) -> Self {
        for (dir, sign) in side.direction.to_diagonals().into_iter().zip(Sign::ALL) {
            self[dir] = side[sign]
        }
        self
    }

    fn to_lines(self, axis: Axis) -> RangeIter<<Self::Kinds as QueryKinds>::Query<Line>, Sign> {
        let [start, end] = axis.to_cardinals().map(|direction| self.to_side(direction));
        RangeIter::new(start, end, Positive)
    }
}

impl InteriorQuery for Qry<'_, Area> {
    fn to_surface(self) -> <<Self as Query>::Kinds as QueryKinds>::Query<Surface> {
        self.to_corner(NORTH_WEST).to_surface()
    }
}

impl<'a, K> TryInto<Qry<'a, Tile>> for Qry<'a, Area<Area<K>>> {
    type Error = !;

    fn try_into(self) -> Result<Qry<'a, Tile>, !> {
        panic!()
    }
}

impl<C, K, Q, E, F> KeyResolver<Area<K>> for C
where
    K: Copy + Display + Debug + 'static,
    E: Error + 'static,
    F: Error + 'static,
    Self: QueryFactory + KeyResolver<K, Resolved = Q, Error = E>,
    for<'a> Qry<'a, Q>: TryInto<Qry<'a, Tile>, Error = F>,
{
    type Resolved = Area;

    type Error = KeyedError<Area<K>, EithErr<EithErr<E, F>, KeyedError<Area, AreaError>>>;

    fn resolve(&self, key: Area<K>) -> Result<Self::Resolved, Self::Error> {
        (|| {
            let qry = (|| {
                let mut result = Area::<Tile>::default();
                for dir in Diagonal::ALL {
                    result[dir] = *self
                        .try_to(key[dir])
                        .context(LeftSnafu)?
                        .try_into()
                        .context(RightSnafu)?
                }
                Ok(self.to(result))
            })()
            .context(LeftSnafu)?;

            (|| {
                ensure!(
                    Diagonal::ALL
                        .map(|diagonal| qry.to_corner(diagonal).to_surface().0)
                        .iter()
                        .dedup()
                        .count()
                        == 1,
                    MultipleSurfacesSnafu
                );

                let bad_sides: Vec<Cardinal> = Cardinal::ALL
                    .into_iter()
                    .filter(|&side| crate::line::validate(qry.to_side(side)).is_err())
                    .collect();
                ensure!(bad_sides.is_empty(), WrongOrderSnafu { bad_sides });

                Ok(*qry)
            })()
            .with_context(|_| KeyedSnafu { key: *qry })
            .context(RightSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}
