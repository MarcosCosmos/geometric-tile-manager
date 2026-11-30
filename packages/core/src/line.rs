use crate::area::{Area, AreaQuery};
use crate::caret::{Caret, CaretQuery};
use crate::context::QueryContext;
use crate::error::{KeyedError, KeyedSnafu, QueryError, ValidationError};
use crate::geometry::{Cardinal, LineBounds, Sign, Sign::*};
use crate::graph::Graph;
use crate::iter::{IterativeQueryNavigation, NavIter, RangeIter};
use crate::key::QueryKey;
use crate::query::{ElementInformation, ElementInformation1D, ElementKind, GraphQuery,
    GroupInformation, Navigation, NavigationMut, Query, Standardisation,
};
use crate::query_impl;
use crate::surface::Surface;
use crate::tile::Tile;
use geotm_macros::{Encode, QueryKey, ValidationError};
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, Snafu};
use std::cmp::Ordering;
use std::fmt::{Debug, Display, Formatter};
use std::ops::{Deref, Index, IndexMut};
use uuid::Uuid;
use crate::links::SentinelLinks;
use crate::node::NodeQuery;

// As in, a line between two parallel Carets.
// This line may or may not be fully "connected" (without cutting through the interior of any tiles)
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, QueryKey, Encode)]
#[encode("[{negative}..{positive}].{side}")]
pub struct Line<K = Tile>
where
    K: QueryKey,
{
    #[serde(bound(deserialize = "K: QueryKey"))]
    negative: K,
    #[serde(bound(deserialize = "K: QueryKey"))]
    positive: K,
    pub side: Cardinal,
}

impl <K> Line<K>
where
    K: QueryKey,
{
    pub fn new(negative: K, positive: K, side: Cardinal) -> Self {
        Self {
            negative,
            positive,
            side,
        }
    }
}

impl<K> Index<Sign> for Line<K>
where
    K: QueryKey,
{
    type Output = K;

    fn index(&self, index: Sign) -> &Self::Output {
        match index {
            Negative => &self.negative,
            Positive => &self.positive,
        }
    }
}

impl<N> IndexMut<Sign> for Line<N>
where
    N: QueryKey,
{
    fn index_mut(&mut self, index: Sign) -> &mut Self::Output {
        match index {
            Negative => &mut self.negative,
            Positive => &mut self.positive,
        }
    }
}

impl <K> From<Caret<K>> for Line<K> where K: QueryKey +{
    fn from(value: Caret<K>) -> Self {
        Self::new(value.node, value.node, value.side)
    }
}

query_impl! { From<Caret<Tile>> for Line }

pub trait LineQuery<'a>:
    Deref<Target = Line>
    + ElementInformation1D
    + IterativeQueryNavigation
    + Navigation<Direction = Sign>
{
    fn to_end(self, sign: Sign) -> Query<'a, Caret<Tile>>;

    /// Opposable as in is facing towards an opposing line.
    /// That is, a line with the same axis-bounds, on the inverse side of the opposing tile(s).
    fn to_opposable(self) -> Option<Self>;

    fn to_opposing(self) -> Option<Self>;

    /// a special case of to opposing that obtains the sentinel side of the containing surface is this line is touching it.
    fn to_sentinel(self) -> Option<Query<'a, Caret<Surface>>>;

    /// This method finds the line that includes at least one of the existing ends but where both ends have the same `bounds().side_location`, if any exists.
    /// It will use given sign to choose which direction to scan towards.
    fn to_straightened(self, direction: Sign) -> Option<Self>;

    fn to_area<F>(self, f: F) -> Option<Query<'a, Area>>
    where
        F: FnOnce(NavIter<Query<Line>>) -> Option<Query<Line>>;
}

pub trait LineNavigationMut: NavigationMut + Deref<Target = Line>
{
    fn set_side(&mut self, side: Cardinal);
    fn set_nodes(&mut self, negative: Uuid, positive: Uuid);
}

impl ElementInformation for Query<'_, Line>
{
    fn kind(&self) -> ElementKind {
        ElementKind::Tile
    }
}

impl ElementInformation1D for Query<'_, Line>
{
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

impl GroupInformation for Query<'_, Line>
{
    fn is_connected(&self) -> bool {
        self.to_end(Negative)
            .to_iter(Positive)
            .inclusive()
            .any(|n| n.node == self.negative)
    }
}

// todo later: implement nested key swapping reverse engineer the input that corresponded to each error.
#[derive(Debug, Snafu, ValidationError)]
pub enum LineError {
    /// A Line cannot span multiple surfaces
    MultipleSurfaces,
    /// The ends of the line are arranged in the wrong order
    WrongOrder,
}

impl Standardisation for Query<'_, Line>
{
    type Error = LineError;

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
    fn to_validated(self) -> Result<Self, LineError> {
        let neg = self.to_end(Negative).to_node();
        let pos = self.to_end(Positive).to_node();
        if Query::<Surface>::from(neg).deref() != Query::<Surface>::from(pos).deref() {
            Err(LineError::MultipleSurfaces)
        } else if self.to_end(Negative).bounds().side_location
            > self.to_end(Positive).bounds().side_location
        {
            Err(LineError::WrongOrder)
        } else {
            Ok(self)
        }
    }
}

impl<'a> LineQuery<'a> for Query<'a, Line>
{
    fn to_end(self, sign: Sign) -> Query<'a, Caret<Tile>> {
        self.to(Caret::new(self[sign], self.side))
    }

    /// Opposable as in is facing towards an opposing line.
    /// That is, a line with the same axis-bounds, on the inverse side of the opposing tile(s).
    fn to_opposable(mut self) -> Option<Self> {
        let (cross_neg, cross_pos) = self.side.perpendicular_directions();
        self[Negative] = self
            .to_end(Negative)
            .to_iter(Negative)
            .inclusive()
            .find(|&caret| {
                self.to(Caret::new(caret.node, cross_neg))
                    .peek(self.side.sign)
                    .is_some()
            })?
            .node;
        self[Positive] = self
            .to_end(Positive)
            .to_iter(Positive)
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
        let (cross_neg, cross_pos) = self.side.perpendicular_directions();
        Some(
            self.to(Line::new(
                self.to(Caret::new(self[Negative], cross_neg))
                    .to_next(self.side.sign)?
                    .node,
                self.to(Caret::new(self[Positive], cross_pos))
                    .to_next(self.side.sign)?
                    .node,
                self.side,
            )),
        )
    }

    fn to_sentinel(mut self) -> Option<Query<'a, Caret<Surface>>> {
        let surface = Query::<Surface>::from(self.to_end(Negative).to_node());
        let sentinel = surface.to_side(self.side);
        if self.kind() == ElementKind::Surface
            || Query::<SentinelLinks>::from(sentinel)
                .into_iter()
                .any(|node| node.as_ref() == self[Negative].as_ref())
        {
            Some(sentinel)
        } else {
            None
        }
    }

    /// This method finds the line that includes at least one of the existing ends but where both ends have the same `bounds().side_location`, if any exists.
    /// It will use given sign to choose which direction to scan towards.
    fn to_straightened(mut self, direction: Sign) -> Option<Self> {
        let (cross_neg, cross_pos) = self.side.perpendicular_directions();
        let neg_location = self.to_end(Negative).bounds().side_location;
        let pos_location = self.to_end(Positive).bounds().side_location;
        let current_neg = self.to(Caret::new(self[Negative], cross_neg));
        let current_pos = self.to(Caret::new(self[Positive], cross_pos));
        match (direction, neg_location.cmp(&pos_location)) {
            (_, Ordering::Equal) => Some(self),
            (Negative, Ordering::Greater) | (Positive, Ordering::Less)
                if let Some(neg_target) = current_neg
                    .to_iter(direction)
                    .find(|caret| caret.bounds().side_location == pos_location) =>
            {
                self[Negative] = neg_target.node;
                Some(self)
            }
            (Negative, Ordering::Less) | (Positive, Ordering::Greater)
                if let Some(pos_target) = current_pos
                    .to_iter(direction)
                    .find(|caret| caret.bounds().side_location == neg_location) =>
            {
                self[Positive] = pos_target.node;
                Some(self)
            }
            _ => None,
        }
    }

    fn to_area<F>(self, f: F) -> Option<Query<'a, Area>>
    where
        F: FnOnce(NavIter<Query<Line>>) -> Option<Query<Line>>,
    {
        let opp = f(self.to_iter(!self.side.sign))?;
        let base_area: Query<Area> = self.to_end(Negative).to_node().into();
        Some(base_area.with_side(*self).with_side(*opp))
    }
}

impl Ord for Query<'_, Line>
{
    fn cmp(&self, other: &Self) -> Ordering {
        self.bounds()
            .side_location
            .cmp(&other.bounds().side_location)
    }
}

/// For `Line` queries, navigation is among 'siblings' occupying the same row/column area:
/// - A group of 'sibling' lines must all be parallel, with the same axis bounds, and there must be perpendiclar lines at those bounds consisting entirely of collinear carets.
impl Navigation for Query<'_, Line>
{
    type Direction = Sign;

    fn peek(&self, direction: Self::Direction) -> Option<Line> {
        match self.kind() {
            ElementKind::Tile => {
                let target_side = Cardinal::new(self.side.axis, direction);
                let candidate = Line {
                    side: target_side,
                    ..**self
                };
                if self.side.sign != direction && self.to(candidate).is_connected() {
                    Some(candidate)
                } else {
                    let (cross_neg, cross_pos) = self.side.perpendicular_directions();
                    let mut neg_iter = self
                        .to(Caret::new(self[Negative], cross_neg))
                        .to_iter(direction);
                    let mut pos_iter = self
                        .to(Caret::new(self[Positive], cross_pos))
                        .to_iter(direction);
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
                                        (Negative, Ordering::Greater)
                                        | (Positive, Ordering::Less)
                                            if let Some(next_neg) = neg_iter.next() =>
                                        {
                                            neg.node = next_neg.node;
                                            neg_location = neg.bounds().side_location;
                                        }
                                        (Negative, Ordering::Less)
                                        | (Positive, Ordering::Greater)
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
            _ => None,
        }
    }
}

impl<'a> IntoIterator for Query<'a, Line>
{
    type Item = Query<'a, Caret<Tile>>;
    type IntoIter = RangeIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        debug_assert!(self.is_connected());
        RangeIter::new(self.to_end(Negative), self.to_end(Positive), Positive)
    }
}

impl QueryContext<Line> for Graph
{
    type OutKey = Line<<Self as QueryContext<Tile>>::OutKey>;

    type ErrorDetail = QueryError<Tile, <Self as QueryContext<Tile>>::ErrorDetail, LineError>;

    fn resolve(
        &self,
        key: Line,
    ) -> Result<Query<'_, Self::OutKey>, KeyedError<Line, Self::ErrorDetail>> {
        (|| {
            Ok(Query::new(
                self,
                Line::new(
                    *self.resolve(key[Negative])?,
                    *self.resolve(key[Positive])?,
                    key.side,
                ),
            )
            .to_normalized()
            .to_validated()?)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}
