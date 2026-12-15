use crate::area::{Area, AreaQuery};
use crate::caret::{Caret, CaretQuery};
use crate::error::{
    KeyedError, KeyedSnafu, LeftSnafu, EitherError, RightSnafu, WrongKindError,
};
use crate::geometry::{Cardinal, LineBounds, Sign, Sign::*};
use crate::graph::Graph;
use crate::navigation::{IterableQuery, NavIter, Navigation, RangeIter};
use crate::query::KeyResolver;
use crate::query::SidedQuery;
use crate::query::{
    BoundedQuery, GroupInformation, GroupQuery, Qry, Query, QueryFactory, StandardizableQuery,
};

use crate::LinksQuery;
use crate::surface::{InteriorQuery, Surface};
use crate::tile::Tile;
use geotm_macros::Shorthand;
use itertools::Itertools;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, Snafu, ensure};
use std::cmp::Ordering;
use std::error::Error;
use std::fmt::{Debug, Display};
use std::ops::{Deref, Index, IndexMut};
use uuid::Uuid;

// As in, a line between two parallel Carets.
// This line may or may not be fully "connected" (without cutting through the interior of any tiles)
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("[{negative:?}..{positive:?}].{side}")]
pub struct Line<K = Tile> {
    #[serde(bound = "K: Serialize + DeserializeOwned")]
    pub negative: K,
    #[serde(bound = "K: Serialize + DeserializeOwned")]
    pub positive: K,
    pub side: Cardinal,
}

impl From<Line<Uuid>> for Line {
    fn from(value: Line<Uuid>) -> Self {
        Line::new(Tile(value[Negative]), Tile(value[Positive]), value.side)
    }
}

impl<K> Line<K> {
    pub fn new(negative: K, positive: K, side: Cardinal) -> Self {
        Self {
            negative,
            positive,
            side,
        }
    }
}

impl<K> Index<Sign> for Line<K> {
    type Output = K;

    fn index(&self, index: Sign) -> &Self::Output {
        match index {
            Negative => &self.negative,
            Positive => &self.positive,
        }
    }
}

impl<N> IndexMut<Sign> for Line<N> {
    fn index_mut(&mut self, index: Sign) -> &mut Self::Output {
        match index {
            Negative => &mut self.negative,
            Positive => &mut self.positive,
        }
    }
}

pub trait LineQuery: Query + Sized + IterableQuery {
    fn to_end(self, sign: Sign) -> <Self::Context as QueryFactory>::Query<Caret<Tile>>;

    /// Opposable as in is facing towards an opposing line.
    /// That is, a line with the same axis-bounds, on the inverse side of the opposing tile(s).
    fn to_opposable(self) -> Option<Self>;

    fn to_opposing(self) -> Option<Self>;

    /// a special case of to opposing that obtains the sentinel side of the containing surface is this line is touching it.
    fn to_sentinel(self) -> Option<<Self::Context as QueryFactory>::Query<Caret<Surface>>>;

    /// This method finds the line that includes at least one of the existing ends but where both ends have the same `bounds().side_location`, if any exists.
    /// It will use given sign to choose which direction to scan towards.
    fn to_straightened(self, direction: Sign) -> Option<Self>;

    fn to_area<F>(self, f: F) -> Option<<Self::Context as QueryFactory>::Query<Area>>
    where
        F: FnOnce(NavIter<Self>) -> Option<Self>;
}

pub trait LineNavigationMut {
    fn set_side(&mut self, side: Cardinal);
    fn set_nodes(&mut self, negative: Uuid, positive: Uuid);
}

impl BoundedQuery<LineBounds> for Qry<'_, Line> {
    fn bounds(&self) -> LineBounds {
        let neg_bounds = self.to_end(Negative).bounds();
        let pos_bounds = self.to_end(Positive).bounds();
        LineBounds {
            side: self.side,
            side_location: match self.side.sign {
                Positive => i32::min(neg_bounds.side_location, pos_bounds.side_location),
                Negative => i32::max(neg_bounds.side_location, pos_bounds.side_location),
            },
            axis_bounds: neg_bounds.axis_bounds.span(&pos_bounds.axis_bounds),
        }
    }
}

impl GroupInformation for Qry<'_, Line> {
    fn is_connected(&self) -> bool {
        self.to_end(Negative)
            .to_siblings(Positive)
            .inclusive()
            .any(|n| n.node == self.negative)
    }
}

impl GroupQuery for Qry<'_, Line> {
    type Component = Tile;

    fn to_singular(self) -> Option<<Self::Context as QueryFactory>::Query<Self::Component>> {
        let mut deduped = Sign::ALL.into_iter().map(|dir| self[dir]).dedup();
        if let Some(first) = deduped.next()
            && deduped.next().is_none()
        {
            Some(self.to(first))
        } else {
            None
        }
    }
}

impl InteriorQuery for Qry<'_, Line> {
    fn to_surface(self) -> <<Self as Query>::Context as QueryFactory>::Query<Surface> {
        self.to_end(Negative).to_surface()
    }
}

// todo later: implement nested key swapping reverse engineer the input that corresponded to each error.
#[derive(Debug, Snafu)]
pub enum LineError {
    /// A Line cannot span multiple surfaces
    MultipleSurfaces,
    /// The ends of the line are arranged in the wrong order
    WrongOrder,
}

impl StandardizableQuery for Qry<'_, Line> {
    type Error = KeyedError<Line, LineError>;

    fn to_normalized(mut self) -> Self {
        if self.to_end(Negative).bounds().side_location
            > self.to_end(Positive).bounds().side_location
        {
            let tmp = self.positive;
            self.positive = self.negative;
            self.negative = tmp;
        }
        self
    }

    /// checks and gaurantees that the ends of the line are arranged in normalised (Negative < Positive) order along the axis between them.
    /// note that this can result in them being converted into a line over a single caret if one subsumes the other
    fn to_validated(self) -> Result<Self, Self::Error> {
        (|| {
            let neg = self.to_end(Negative).to_node();
            let pos = self.to_end(Positive).to_node();
            ensure!(
                neg.to_surface().deref() != pos.to_surface().deref(),
                MultipleSurfacesSnafu
            );
            ensure!(
                self.to_end(Negative).bounds().side_location
                    > self.to_end(Positive).bounds().side_location,
                WrongOrderSnafu
            );
            Ok(self)
        })()
        .with_context(|_| KeyedSnafu { key: *self })
    }
}

impl LineQuery for Qry<'_, Line> {
    fn to_end(self, sign: Sign) -> <Self::Context as QueryFactory>::Query<Caret<Tile>> {
        self.to(Caret::new(self[sign], self.side))
    }

    /// Opposable as in is facing towards an opposing line.
    /// That is, a line with the same axis-bounds, on the inverse side of the opposing tile(s).
    fn to_opposable(mut self) -> Option<Self> {
        let [cross_neg, cross_pos] = self.side.to_perpendiculars();
        self[Negative] = self
            .to_end(Negative)
            .to_siblings(Negative)
            .inclusive()
            .find(|&caret| {
                self.to(Caret::new(caret.node, cross_neg))
                    .peek(self.side.sign)
                    .is_some()
            })?
            .node;
        self[Positive] = self
            .to_end(Positive)
            .to_siblings(Positive)
            .inclusive()
            .find(|&caret| {
                self.to(Caret::new(caret.node, cross_pos))
                    .peek(self.side.sign)
                    .is_some()
            })?
            .node;
        Some(self)
    }

    fn to_opposing(self) -> Option<Self> {
        let [cross_neg, cross_pos] = self.side.to_perpendiculars();
        Some(
            self.to(Line::new(
                self.to(Caret::new(self[Negative], cross_neg))
                    .to_next(self.side.sign)?
                    .node,
                self.to(Caret::new(self[Positive], cross_pos))
                    .to_next(self.side.sign)?
                    .node,
                !self.side,
            )),
        )
    }

    fn to_sentinel(self) -> Option<<Self::Context as QueryFactory>::Query<Caret<Surface>>> {
        let surface = self.to_end(Negative).to_node();
        let sentinel = surface.to_side(self.side);
        if sentinel.to_neighbours().is_empty() {
            Some(sentinel.to_surface().to_side(self.side))
        } else {
            None
        }
    }

    /// This method finds the line that includes at least one of the existing ends but where both ends have the same `bounds().side_location`, if any exists.
    /// It will use given sign to choose which direction to scan towards.
    fn to_straightened(mut self, direction: Sign) -> Option<Self> {
        let [cross_neg, cross_pos] = self.side.to_perpendiculars();
        let neg_location = self.to_end(Negative).bounds().side_location;
        let pos_location = self.to_end(Positive).bounds().side_location;
        let current_neg = self.to(Caret::new(self[Negative], cross_neg));
        let current_pos = self.to(Caret::new(self[Positive], cross_pos));
        match (direction, neg_location.cmp(&pos_location)) {
            (_, Ordering::Equal) => Some(self),
            (Negative, Ordering::Greater) | (Positive, Ordering::Less)
                if let Some(neg_target) = current_neg
                    .to_siblings(direction)
                    .find(|caret| caret.bounds().side_location == pos_location) =>
            {
                self[Negative] = neg_target.node;
                Some(self)
            }
            (Negative, Ordering::Less) | (Positive, Ordering::Greater)
                if let Some(pos_target) = current_pos
                    .to_siblings(direction)
                    .find(|caret| caret.bounds().side_location == neg_location) =>
            {
                self[Positive] = pos_target.node;
                Some(self)
            }
            _ => None,
        }
    }

    fn to_area<F>(self, f: F) -> Option<<Self::Context as QueryFactory>::Query<Area>>
    where
        F: FnOnce(
            NavIter<<Self::Context as QueryFactory>::Query<Line>>,
        ) -> Option<<Self::Context as QueryFactory>::Query<Line>>,
    {
        let opp = f(self.to_siblings(!self.side.sign))?;
        let result: Qry<Area> = self.to(Area::default());
        Some(result.with_side(*self).with_side(*opp))
    }
}

// impl Ord for Qry<'_, Line> {
//     fn cmp(&self, other: &Self) -> Ordering {
//         self.bounds()
//             .side_location
//             .cmp(&other.bounds().side_location)
//     }
// }
//
// impl PartialOrd for Qry<'_, Line> {
//     fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
//         Some(self.cmp(other))
//     }
// }

/// For `Line` queries, navigation is among 'siblings' occupying the same row/column area:
/// - A group of 'sibling' lines must all be parallel, with the same axis bounds, and there must be perpendiclar lines at those bounds consisting entirely of collinear carets.
impl Navigation for Qry<'_, Line> {
    type Direction = Sign;

    fn peek(&self, direction: Self::Direction) -> Option<Line> {
        let target_side = Cardinal::new(self.side.axis, direction);
        let candidate = Line {
            side: target_side,
            ..**self
        };
        if self.side.sign != direction && self.to(candidate).is_connected() {
            Some(candidate)
        } else {
            let [cross_neg, cross_pos] = self.side.to_perpendiculars();
            let mut neg_iter = self
                .to(Caret::new(self[Negative], cross_neg))
                .to_siblings(direction);
            let mut pos_iter = self
                .to(Caret::new(self[Positive], cross_pos))
                .to_siblings(direction);
            if let (Some(next_neg), Some(next_pos)) = (neg_iter.next(), pos_iter.next()) {
                if self.side.sign == direction && self.is_connected() {
                    let candidate = Line::new(next_neg.node, next_pos.node, !self.side);
                    assert!(self.to(candidate).is_connected());
                    Some(candidate)
                } else {
                    let mut neg = self.to(Caret::new(next_neg.node, target_side));
                    let mut pos = self.to(Caret::new(next_pos.node, target_side));
                    let mut neg_location;
                    let mut pos_location;
                    loop {
                        let candidate = self.to(Line::new(neg.node, pos.node, target_side));
                        if !candidate.is_connected()
                            && let (Some(next_neg), Some(next_pos)) =
                                (neg_iter.next(), pos_iter.next())
                        {
                            neg.node = next_neg.node;
                            pos.node = next_pos.node;

                            neg_location = neg.bounds().side_location;
                            pos_location = pos.bounds().side_location;
                        } else {
                            break Some(*candidate);
                        }

                        loop {
                            match (direction, neg_location.cmp(&pos_location)) {
                                (Negative, Ordering::Greater) | (Positive, Ordering::Less)
                                    if let Some(next_neg) = neg_iter.next() =>
                                {
                                    neg.node = next_neg.node;
                                    neg_location = neg.bounds().side_location;
                                }
                                (Negative, Ordering::Less) | (Positive, Ordering::Greater)
                                    if let Some(next_pos) = pos_iter.next() =>
                                {
                                    pos.node = next_pos.node;
                                    pos_location = self.bounds().side_location;
                                }
                                _ => break,
                            };
                        }
                    }
                }
            } else {
                None
            }
        }
    }
}

impl<'a> IntoIterator for Qry<'a, Line> {
    type Item = Qry<'a, Caret<Tile>>;
    type IntoIter = RangeIter<Self::Item, <Self as Navigation>::Direction>;

    fn into_iter(self) -> Self::IntoIter {
        debug_assert!(self.is_connected());
        RangeIter::new(self.to_end(Negative), self.to_end(Positive), Positive)
    }
}

impl<T, K, E, F, G> KeyResolver<Line<K>> for T
where
    K: Copy + Display + Debug + 'static,
    E: Error + 'static,
    F: Error + 'static,
    G: Error + 'static,
    Self: KeyResolver<K,Error=E>,
    for<'a> &'a Self: QueryFactory<
        Query<<Self as KeyResolver<K>>::Resolved>: TryInto<
            <&'a Self as QueryFactory>::Query<Tile>,
            Error = F,
        >,
        Query<Line>: StandardizableQuery<Error = G>,
    >,
{
    type Resolved = Line;

    type Error = KeyedError<Line<K>, EitherError<EitherError<E, F>, G>>;

    fn resolve(&self, key: Line<K>) -> Result<Self::Resolved, Self::Error> {
        let qry = (|| {
            (|| {
                let mut line = Line {
                    side: key.side,
                    negative: Default::default(),
                    positive: Default::default(),
                };
                for sign in Sign::ALL {
                    line[sign] = *self
                        .try_to(key[sign])
                        .context(LeftSnafu)?
                        .try_into()
                        .context(RightSnafu)?
                }
                Ok(self.to(line))
            })()
            .context(LeftSnafu)?
            .to_normalized()
            .to_validated()
            .context(RightSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })?;
        Ok(*qry)
    }
}
