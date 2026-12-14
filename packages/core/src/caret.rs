use crate::error::{KeyedError, KeyedSnafu};
use crate::geometry::{Cardinal, LineBounds, Sign};
use crate::graph::Graph;
use crate::links::Neighbours;
use crate::node::NodeKey;
use crate::query::{BoundedQuery, Qry, Query, SidedQuery, UncheckedQueryFactory};

use crate::navigation::Navigation;
use crate::query::KeyResolver;
use crate::tile::Tile;
use crate::{Node, Surface};
use geotm_macros::Shorthand;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::cmp::Ordering;
use std::fmt::{Debug, Display};

/// A caret is a position on the side of a node.
/// they provide the step function for navigating along the gutter of carets parallel to them.
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("{node:?}.{side}")]
pub struct Caret<K> {
    #[serde(bound = "K: Serialize + DeserializeOwned")]
    pub node: K,
    pub side: Cardinal,
}

impl<K> Caret<K> {
    pub fn new(node: K, side: Cardinal) -> Self {
        Self { node, side }
    }
}

pub trait CaretQuery: Query {
    type Node: Copy;
    fn to_node(self) -> <Self::Context as UncheckedQueryFactory>::Query<Self::Node>;

    fn to_neighbours(
        self,
    ) -> <Self::Context as UncheckedQueryFactory>::Query<Neighbours<Self::Node>>;
}

pub trait CaretNavigationMut<N> {
    fn set_node(&mut self, node: N);

    fn set_side(&mut self, side: Cardinal);
}

impl<N> BoundedQuery<LineBounds> for Qry<'_, Caret<N>>
where
    N: NodeKey,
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

impl<N> CaretQuery for Qry<'_, Caret<N>>
where
    N: Copy,
{
    type Node = N;

    fn to_node(self) -> <Self::Context as UncheckedQueryFactory>::Query<Self::Node> {
        self.to(self.node)
    }

    fn to_neighbours(
        self,
    ) -> <Self::Context as UncheckedQueryFactory>::Query<Neighbours<Self::Node>> {
        self.to(Neighbours(*self))
    }
}

impl<N> PartialOrd for Qry<'_, Caret<N>>
where
    Self: Ord,
{
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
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
            .map(|node| node.to_node().to_side(self.side))
            .find(|c| c.bounds().side_location == location)
            .map(|c| *c)
    }
}

impl KeyResolver<Caret<Tile>> for Graph {
    type Resolved = Caret<Tile>;
    type Error = KeyedError<Caret<Tile>, <Self as KeyResolver<Tile>>::Error>;

    fn resolve(&self, key: Caret<Tile>) -> Result<Self::Resolved, Self::Error> {
        Ok(Caret::new(
            self.resolve(key.node)
                .with_context(|_| KeyedSnafu { key })?,
            key.side,
        ))
    }
}

impl KeyResolver<Caret<Surface>> for Graph {
    type Resolved = Caret<Surface>;
    type Error = KeyedError<Caret<Surface>, <Self as KeyResolver<Surface>>::Error>;

    fn resolve(&self, key: Caret<Surface>) -> Result<Self::Resolved, Self::Error> {
        Ok(Caret::new(
            self.resolve(key.node)
                .with_context(|_| KeyedSnafu { key })?,
            key.side,
        ))
    }
}

impl<N> KeyResolver<Caret<N>> for Graph
where
    N: Copy + Display + Debug + 'static,
    Self: KeyResolver<N, Resolved = Node>,
{
    type Resolved = Caret<<Self as KeyResolver<N>>::Resolved>;
    type Error = KeyedError<Caret<N>, <Self as KeyResolver<N>>::Error>;

    fn resolve(&self, key: Caret<N>) -> Result<Self::Resolved, Self::Error> {
        Ok(Caret::new(
            self.resolve(key.node)
                .with_context(|_| KeyedSnafu { key })?,
            key.side,
        ))
    }
}
