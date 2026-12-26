use crate::area::Area;
use crate::caret::{Caret, CaretQuery};
use crate::error::{EithErr, KeyedError, KeyedSnafu, LeftSnafu, RightSnafu};
use crate::geometry::{Cardinal, LineBounds, Sign, Sign::*};
use crate::iter::{IterableQuery, NavIter, Navigation, QueryOptionExt};
use crate::query::KeyResolver;
use crate::query::{
    BoundedInformation, GroupInformation, GroupQuery, Qry, Query, QueryFactory, QueryKinds,
};
use crate::surface::{DirectedInteriorQuery, InteriorQuery, Surface};
use crate::tile::Tile;
use crate::{Graph, Neighbours};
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
#[derive(Copy, Clone, Eq, PartialEq, Hash, Serialize, Deserialize, Shorthand)]
#[fmt("[{negative:?}..{positive:?}].{direction}")]
pub struct Line<K = Tile> {
    #[serde(bound = "K: Serialize + DeserializeOwned")]
    pub negative: K,
    #[serde(bound = "K: Serialize + DeserializeOwned")]
    pub positive: K,
    pub direction: Cardinal,
}

impl From<Line<Uuid>> for Line {
    fn from(value: Line<Uuid>) -> Self {
        Line::new(
            Tile(value[Negative]),
            Tile(value[Positive]),
            value.direction,
        )
    }
}

impl<K> Line<K> {
    pub const fn new(negative: K, positive: K, direction: Cardinal) -> Self {
        Self {
            negative,
            positive,
            direction,
        }
    }

    pub fn end(&self, sign: Sign) -> Caret<K>
    where
        K: Copy,
    {
        Caret::new(self[sign], self.direction)
    }

    pub fn into_singular(self) -> Option<Caret<K>>
    where
        K: Copy + PartialEq,
    {
        if self[Negative] == self[Positive] {
            Some(self.end(Negative))
        } else {
            None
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
    fn to_end(self, sign: Sign) -> <Self::Kinds as QueryKinds>::Query<Caret<Tile>>;

    /// Opposable as in is facing towards an opposing line.
    /// That is, a line with the same axis-bounds, on the inverse side of the opposing tile(s).
    fn to_parallel_opposable(self) -> Option<Self>;

    fn to_parallel_opposing(self) -> Option<Self>;

    fn to_all_opposing(self) -> Option<Self>;

    /// This method finds the line that includes at least one of the existing ends but where both ends have the same `bounds().side_location`, if any exists.
    /// It will use given sign to choose which direction to scan towards.
    fn to_straightened(self, direction: Sign) -> Option<Self>;

    fn to_area<F>(self, f: F) -> Option<<Self::Kinds as QueryKinds>::Query<Area>>
    where
        F: FnOnce(NavIter<Self>) -> Option<Self>;
}

pub trait LineNavigationMut {
    fn set_side(&mut self, side: Cardinal);
    fn set_nodes(&mut self, negative: Uuid, positive: Uuid);
}

impl BoundedInformation for Qry<'_, Line> {
    type Bounds = LineBounds;
    fn bounds(&self) -> Self::Bounds {
        let neg_bounds = self.to_end(Negative).bounds();
        let pos_bounds = self.to_end(Positive).bounds();
        LineBounds {
            side: self.direction,
            side_location: (!self.direction.sign)
                .select(neg_bounds.side_location, pos_bounds.side_location),
            axis_bounds: neg_bounds.axis_bounds.span(&pos_bounds.axis_bounds),
        }
    }
}

impl GroupInformation for Qry<'_, Line> {
    fn is_connected(&self) -> bool {
        self.to_end(Negative)
            .to_siblings(Positive)
            .inclusive()
            .any(|n| n.node == self[Positive])
    }
    fn is_straight(&self) -> bool {
        self.into_iter()
            .map(|caret| caret.bounds().side_location)
            .dedup()
            .count()
            == 1
    }

    fn has_valid_bounds(&self) -> bool {
        let bounds = self.bounds();
        bounds.axis_bounds[Negative] <= bounds.axis_bounds[Positive]
    }

    fn outer_bounds(&self) -> <Self as BoundedInformation>::Bounds {
        let neg_bounds = self.to_end(Negative).bounds();
        let pos_bounds = self.to_end(Positive).bounds();
        LineBounds {
            side: self.direction,
            side_location: self
                .direction
                .sign
                .select(neg_bounds.side_location, pos_bounds.side_location),
            axis_bounds: neg_bounds.axis_bounds.span(&pos_bounds.axis_bounds),
        }
    }
}

impl GroupQuery for Qry<'_, Line> {
    type Component = Caret<Tile>;

    fn to_singular(self) -> Option<<Self::Kinds as QueryKinds>::Query<Self::Component>> {
        self.into_singular().map(|caret| self.to(caret))
    }
}

impl InteriorQuery for Qry<'_, Line> {
    fn to_surface(self) -> <<Self as Query>::Kinds as QueryKinds>::Query<Surface> {
        self.to_end(Negative).to_surface()
    }
}

impl DirectedInteriorQuery for Qry<'_, Line> {
    fn to_sentinel(self) -> Option<<Self::Kinds as QueryKinds>::Query<Caret<Surface>>> {
        self.to_end(Negative).to_sentinel()
    }
}

impl LineQuery for Qry<'_, Line> {
    fn to_end(self, sign: Sign) -> <Self::Kinds as QueryKinds>::Query<Caret<Tile>> {
        self.to(self.end(sign))
    }

    /// Opposable as in is facing towards an opposing line.
    /// That is, a line with the same axis-bounds, on the inverse side of the opposing tile(s).
    /// Note: currently a Some value does not garauntee that there is an opposing line (to avoid doubling up on checks)
    fn to_parallel_opposable(mut self) -> Option<Self> {
        let [cross_neg, cross_pos] = self.direction.to_perpendiculars();
        self[Negative] = self
            .to_end(Negative)
            .to_siblings(Negative)
            .inclusive()
            .find(|&caret| {
                self.to(Caret::new(caret.node, cross_neg))
                    .peek(self.direction.sign)
                    .is_some()
            })?
            .node;
        self[Positive] = self
            .to_end(Positive)
            .to_siblings(Positive)
            .inclusive()
            .find(|&caret| {
                self.to(Caret::new(caret.node, cross_pos))
                    .peek(self.direction.sign)
                    .is_some()
            })?
            .node;
        Some(self)
    }

    fn to_parallel_opposing(self) -> Option<Self> {
        if self.is_connected() {
            let [cross_neg, cross_pos] = self.direction.to_perpendiculars();
            Some(
                self.to(Line::new(
                    self.to(Caret::new(self[Negative], cross_neg))
                        .to_next(self.direction.sign)?
                        .node,
                    self.to(Caret::new(self[Positive], cross_pos))
                        .to_next(self.direction.sign)?
                        .node,
                    !self.direction,
                )),
            )
        } else {
            None
        }
    }

    fn to_all_opposing(mut self) -> Option<Self> {
        // I guess this needs to be not checked for the pathological DeleteTile case; it's only used for change_connections which should be safe?
        // debug_assert!(self.is_connected());

        self[Negative] = self
            .to_end(Negative)
            .to_neighbours()
            .into_iter()
            .next()?
            .node;
        self[Positive] = self
            .to_end(Positive)
            .to_neighbours()
            .into_iter()
            .next_back()?
            .node;
        self.direction = !self.direction;
        Some(self)
    }

    /// This method finds the line that includes at least one of the existing ends but where both ends have the same `bounds().side_location`, if any exists.
    /// It will use given sign to choose which direction to scan towards.
    fn to_straightened(mut self, direction: Sign) -> Option<Self> {
        let [cross_neg, cross_pos] = self.direction.to_perpendiculars();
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

    fn to_area<F>(self, f: F) -> Option<<Self::Kinds as QueryKinds>::Query<Area>>
    where
        F: FnOnce(NavIter<Self>) -> Option<Self>,
    {
        let opp = f(self.to_siblings(!self.direction.sign))?;
        Some(self.to(Area::from_lines(*self, *opp)))
    }
}

pub(crate) fn peek_line<'a, I>(
    initial: &Qry<'a, Line>,
    neg_iter: &mut I,
    pos_iter: &mut I,
    direction: Sign,
) -> Option<Qry<'a, Line>>
where
    I: Iterator<Item = Qry<'a, Caret<Tile>>>,
{
    let target_side = Cardinal::new(initial.direction.axis, direction);
    let [cross_neg, cross_pos] = initial.direction.to_perpendiculars();
    let next = if initial.direction.sign != direction {
        let initial_neg = initial.to(Caret::new(initial[Negative], cross_neg));
        let initial_pos = initial.to(Caret::new(initial[Positive], cross_pos));
        Some((initial_neg, initial_pos))
    } else if let Some(neg) = neg_iter.next()
        && let Some(pos) = pos_iter.next()
    {
        Some((neg, pos))
    } else {
        None
    };
    if let Some((mut neg, mut pos)) = next {
        if initial.direction.sign == direction && initial.is_connected() {
            let candidate = initial.to(Line::new(neg.node, pos.node, !initial.direction));
            if candidate.is_connected() {
                return Some(candidate);
            }
        }
        neg.direction = target_side;
        pos.direction = target_side;
        let mut neg_location = neg.bounds().side_location;
        let mut pos_location = pos.bounds().side_location;
        loop {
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
                        pos_location = pos.bounds().side_location;
                    }
                    _ => break,
                };
            }

            let candidate = initial.to(Line::new(neg.node, pos.node, target_side));
            if !candidate.is_connected()
                && let (Some(next_neg), Some(next_pos)) = (neg_iter.next(), pos_iter.next())
            {
                neg.node = next_neg.node;
                pos.node = next_pos.node;

                neg_location = neg.bounds().side_location;
                pos_location = pos.bounds().side_location;
            } else {
                debug_assert!(candidate.has_valid_bounds());
                break Some(candidate);
            }
        }
    } else {
        None
    }
}

/// For `Line` queries, navigation is among 'siblings' occupying the same row/column area:
/// - A group of 'sibling' lines must all be parallel, with the same axis bounds, and there must be perpendiclar lines at those bounds consisting entirely of collinear carets.
impl Navigation for Qry<'_, Line> {
    type Direction = Sign;

    fn peek(&self, direction: Self::Direction) -> Option<Line> {
        debug_assert!(self.has_valid_bounds());
        let [cross_neg, cross_pos] = self.direction.to_perpendiculars();
        let mut neg_iter = self
            .to(Caret::new(self[Negative], cross_neg))
            .to_siblings(direction);
        let mut pos_iter = self
            .to(Caret::new(self[Positive], cross_pos))
            .to_siblings(direction);
        peek_line(self, &mut neg_iter, &mut pos_iter, direction).key()
    }
}

#[derive(Copy, Clone)]
pub struct Iter<'a> {
    current: Option<Tile>,
    back_current: Option<Tile>,
    direction: Cardinal,
    cut_point: i32,
    graph: &'a Graph,
}

impl<'a> Iter<'a> {
    fn peek(&self, from: &Tile, to: &Tile) -> Option<Tile> {
        let search_direction = Cardinal {
            axis: !self.direction.axis,
            sign: Positive,
        };
        let neighbours = self.graph.to(Neighbours::new(*from, search_direction));
        let filtered = neighbours
            .into_iter()
            .filter(|caret| caret.bounds().axis_bounds.contains(self.cut_point))
            .map(|caret| caret.node);
        match self.direction.sign {
            Negative => filtered.find_or_first(|node| node == to),
            Positive => filtered.find_or_last(|node| node == to),
        }
    }
}

impl<'a> Iterator for Iter<'a> {
    type Item = Qry<'a, Caret<Tile>>;

    fn next(&mut self) -> Option<Self::Item> {
        let current = self.current?;
        if self
            .back_current
            .is_some_and(|back_current| back_current == current)
        {
            self.current = None;
            self.back_current = None;
        } else {
            self.current = self.peek(&current, self.back_current.as_ref().unwrap());
        }
        Some(self.graph.to(Caret::new(current, self.direction)))
    }
}

impl<'a> DoubleEndedIterator for Iter<'a> {
    fn next_back(&mut self) -> Option<Self::Item> {
        let back_current = self.back_current?;
        if self.current.is_some_and(|current| current == back_current) {
            self.current = None;
            self.back_current = None;
        } else {
            self.back_current = self.peek(&back_current, self.current.as_ref().unwrap());
        }
        Some(self.graph.to(Caret::new(back_current, self.direction)))
    }
}

impl<'a> IntoIterator for Qry<'a, Line> {
    type Item = Qry<'a, Caret<Tile>>;
    type IntoIter = Iter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        debug_assert!(self.has_valid_bounds());
        Iter {
            current: Some(self[Negative]),
            back_current: Some(self[Positive]),
            direction: self.direction,
            cut_point: self.bounds().side_location,
            graph: self.graph,
        }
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

pub fn validate(qry: Qry<Line>) -> Result<Line, KeyedError<Line, LineError>> {
    (|| {
        let neg = qry.to_end(Negative).to_node();
        let pos = qry.to_end(Positive).to_node();
        ensure!(
            neg.to_surface().deref() != pos.to_surface().deref(),
            MultipleSurfacesSnafu
        );
        ensure!(
            qry.to_end(Negative).bounds().side_location
                > qry.to_end(Positive).bounds().side_location,
            WrongOrderSnafu
        );
        Ok(*qry)
    })()
    .with_context(|_| KeyedSnafu { key: *qry })
}

impl<T, K, Q, E, F> KeyResolver<Line<K>> for T
where
    K: Copy + Display + Debug + 'static,
    E: Error + 'static,
    F: Error + 'static,
    Self: KeyResolver<K, Resolved = Q, Error = E> + QueryFactory,
    for<'a> Qry<'a, Q>: TryInto<Qry<'a, Tile>, Error = F>,
{
    type Resolved = Line;

    type Error = KeyedError<Line<K>, EithErr<EithErr<E, F>, KeyedError<Line, LineError>>>;

    fn resolve(&self, key: Line<K>) -> Result<Self::Resolved, Self::Error> {
        (|| {
            let mut qry = (|| {
                let [neg, pos] = Sign::ALL.map(|sign| {
                    Ok(*self
                        .try_to(key[sign])
                        .context(LeftSnafu)?
                        .try_into()
                        .context(RightSnafu)?)
                });

                Ok(self.to(Line::new(neg?, pos?, key.direction)))
            })()
            .context(LeftSnafu)?;

            if qry.to_end(Negative).bounds().side_location
                > qry.to_end(Positive).bounds().side_location
            {
                let tmp = qry.positive;
                qry.positive = qry.negative;
                qry.negative = tmp;
            }

            validate(qry).context(RightSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}
