use crate::context::QueryContext;
use crate::error::{KeyedError, KeyedSnafu};
use crate::geometry::{AxisBounds, Cardinal, LineBounds, Sign};
use crate::graph::Graph;
use crate::key::QueryKey;
use crate::line::Line;
use crate::links::Neighbours;
use crate::node::{CanonNode, Node, NodeQuery};
use crate::query::{ElementInformation, Bounded, ElementKind, GapBounded, Navigation, NavigationMut, Qry, ToQuery};
use crate::query_impl;
use crate::surface::Surface;
use crate::tile::Tile;
use geotm_macros::{Encode, QueryKey};
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::cmp::Ordering;
use std::fmt::{Debug, Display, Formatter};
use std::ops::Deref;

/// A caret is a position on the side of a node.
/// they provide the step function for navigating along the gutter of carets parallel to them.

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, QueryKey, Encode)]
#[encode("{node}.{side}")]
pub struct Caret<K>
where
    K: QueryKey,
{
    #[serde(bound(deserialize = "K: QueryKey"))]
    pub node: K,
    pub side: Cardinal,
}

impl<K> Caret<K>
where
    K: QueryKey,
{
    pub fn new(node: K, side: Cardinal) -> Self {
        Self { node, side }
    }
}

impl<K> TryFrom<Line<K>> for Caret<K>
where
    K: QueryKey + TryFrom<Line<K>>,
{
    type Error = <K as TryFrom<Line<K>>>::Error;
    fn try_from(value: Line<K>) -> Result<Self, Self::Error> {
        let node = K::try_from(value)?;
        Ok(Caret::new(node, value.side))
    }
}

impl<N> From<Neighbours<N>> for Caret<N>
where
    N: QueryKey,
{
    fn from(value: Neighbours<N>) -> Self {
        value.0
    }
}

query_impl! { TryFrom<Line> for Caret<Tile> }
query_impl! { <N> From<Neighbours<N>> for Caret<N> where N: CanonNode }

impl<'a> TryFrom<Qry<'a, Caret<Node>>> for Qry<'a, Caret<Tile>> {
    type Error = <Qry<'a, Tile> as TryFrom<Qry<'a, Node>>>::Error;
    fn try_from(value: Qry<'a, Caret<Node>>) -> Result<Self, Self::Error> {
        let tile = Qry::<Tile>::try_from(Qry::<Node>::from(value))?;
        Ok(value.to(Caret::new(*tile, value.side)))
    }
}

impl From<Caret<Tile>> for Caret<Node> {
    fn from(value: Caret<Tile>) -> Self {
        Self::new(value.node.into(), value.side)
    }
}

impl From<Caret<Surface>> for Caret<Node> {
    fn from(value: Caret<Surface>) -> Self {
        Self::new(value.node.into(), value.side)
    }
}

pub trait CaretQuery<N>: ToQuery + Deref<Target = Caret<N>>
where
    N: QueryKey,
{
    fn to_node(self) -> Self::Query<N>;
}

pub trait CaretNavigationMut<N>: NavigationMut + Deref<Target = Caret<N>>
where
    N: QueryKey,
{
    fn set_node(&mut self, node: N);

    fn set_side(&mut self, side: Cardinal);
}

impl<N> ElementInformation for Qry<'_, Caret<N>>
where
    N: CanonNode,
{
    fn kind(&self) -> ElementKind {
        self.to(self.node).kind()
    }
}

impl<N> Bounded<LineBounds> for Qry<'_, Caret<N>>
where
    N: CanonNode,
{
    fn bounds(&self) -> LineBounds {
        let bounds = self.to(self.node).bounds();
        LineBounds {
            side: self.side,
            side_location: bounds[self.side.axis][self.side.sign],
            axis_bounds: bounds[!self.side.axis],
        }
    }
}

impl<'a, N> CaretQuery<N> for Qry<'_, Caret<N>>
where
    N: CanonNode,
    Self: ToQuery<Query<N> = Qry<'a, N>> + Deref<Target = Caret<N>>,
{
    fn to_node(self) -> Self::Query<N> {
        self.to(self.node)
    }
}

impl<'a, N> Ord for Qry<'a, Caret<N>>
where
    N: CanonNode,
    Self: GapBounded<AxisBounds>,
{
    fn cmp(&self, other: &Self) -> Ordering {
        self.gapped_bounds().cmp(&other.gapped_bounds())
    }
}

/// For `Caret` queries, navigation is amongst collinear carets.
impl Navigation for Qry<'_, Caret<Tile>> {
    type Direction = Sign;

    fn peek(&self, direction: Sign) -> Option<Caret<Tile>> {
        let location = self.bounds().side_location;
        let search_direction = Cardinal {
            axis: !self.side.axis,
            sign: direction,
        };
        self.to(Neighbours::new(self.node, search_direction))
            .into_iter()
            .map(|node| node.to_side(self.side))
            .find(|c| c.bounds().side_location == location)
            .map(|c| *c)
    }
}

impl<N> QueryContext<Caret<N>> for Graph
where
    Self: QueryContext<N, OutKey = N>,
    N: CanonNode + 'static,
{
    type OutKey = Caret<N>;
    type ErrorDetail = KeyedError<N, <Self as QueryContext<N>>::ErrorDetail>;

    fn resolve(
        &self,
        key: Caret<N>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Caret<N>, Self::ErrorDetail>> {
        Ok(self.to(Caret::new(
            *self
                .resolve(key.node)
                .with_context(|_| KeyedSnafu { key })?,
            key.side,
        )))
    }
}
