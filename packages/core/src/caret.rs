use crate::error::{KeyedError, KeyedSnafu};
use crate::geometry::{Cardinal, LineBounds, Sign};
use crate::links::Neighbours;
use crate::node::NodeKey;
use crate::prelude::*;
use crate::query::{Qry, Qryz, QueryKinds};
use crate::tile::Tile;
use crate::{Line, Surface};
use geotm_macros::Shorthand;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::cmp::Ordering;
use std::fmt::{Debug, Display};

/// A caret is a position on the side of a node.
/// they provide the step function for navigating along the gutter of carets parallel to them.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Serialize, Deserialize, Shorthand)]
#[fmt("{node:?}.{direction}")]
pub struct Caret<K> {
    #[serde(bound = "K: Serialize + DeserializeOwned")]
    pub node: K,
    pub direction: Cardinal,
}

impl<K> Caret<K> {
    pub fn new(node: K, direction: Cardinal) -> Self {
        Self { node, direction }
    }
}

impl<K> From<Caret<K>> for Line<K>
where
    K: Copy,
{
    fn from(value: Caret<K>) -> Self {
        Line::new(value.node, value.node, value.direction)
    }
}

pub trait CaretQuery: Query {
    type Node: Copy;
    fn to_node(self) -> <Self::Kinds as QueryKinds>::Query<Self::Node>;

    fn to_neighbours(self) -> <Self::Kinds as QueryKinds>::Query<Neighbours<Self::Node>>;
}

pub trait CaretNavigationMut<N> {
    fn set_node(&mut self, node: N);

    fn set_direction(&mut self, side: Cardinal);
}

impl<N> BoundedInformation for Qry<'_, Caret<N>>
where
    N: NodeKey,
{
    type Bounds = LineBounds;
    fn bounds(&self) -> Self::Bounds {
        let bounds = self.to(self.node).bounds();
        LineBounds {
            side: self.direction,
            side_location: bounds[self.direction.axis][self.direction.sign],
            axis_bounds: bounds[!self.direction.axis],
        }
    }
}

impl<N> CaretQuery for Qry<'_, Caret<N>>
where
    N: NodeKey,
{
    type Node = N;

    fn to_node(self) -> <Self::Kinds as QueryKinds>::Query<Self::Node> {
        self.to(self.node)
    }

    fn to_neighbours(self) -> <Self::Kinds as QueryKinds>::Query<Neighbours<Self::Node>> {
        self.to(Neighbours(*self))
    }
}

impl<'a, N> InteriorQuery for Qry<'a, Caret<N>>
where
    N: NodeKey,
    Qry<'a, N>: InteriorQuery<Kinds = Qryz<'a>>,
{
    fn to_surface(self) -> <<Self as Query>::Kinds as QueryKinds>::Query<Surface> {
        self.to_node().to_surface()
    }
}

impl<'a, N> DirectedInteriorQuery for Qry<'a, Caret<N>>
where
    N: NodeKey,
    Self: InteriorQuery<Kinds = Qryz<'a>>,
    Qry<'a, Neighbours<N>>: LinksQuery,
{
    fn to_sentinel(self) -> Option<<Self::Kinds as QueryKinds>::Query<Caret<Surface>>> {
        if self.to_neighbours().is_empty() {
            Some(self.to_surface().to_side(self.direction))
        } else {
            None
        }
    }
}

impl<N> Ord for Qry<'_, Caret<N>>
where
    Self: Eq + BoundedInformation<Bounds = LineBounds>,
{
    fn cmp(&self, other: &Self) -> Ordering {
        self.bounds().axis_bounds.cmp(&other.bounds().axis_bounds)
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
            axis: !self.direction.axis,
            sign: direction,
        };
        self.to(Neighbours::new(self.node, search_direction))
            .into_iter()
            .map(|node| node.to_node().to_side(self.direction))
            .find(|c| c.bounds().side_location == location)
            .map(|c| *c)
    }
}

impl<C, K, R> KeyResolver<Caret<K>> for C
where
    R: Copy,
    K: Copy + Display + Debug + 'static,
    Self: KeyResolver<K, Resolved = R>,
    for<'a> Qry<'a, Caret<R>>: CaretQuery,
{
    type Resolved = Caret<R>;
    type Error = KeyedError<Caret<K>, <Self as KeyResolver<K>>::Error>;

    fn resolve(&self, key: Caret<K>) -> Result<Self::Resolved, Self::Error> {
        Ok(Caret::new(
            self.resolve(key.node)
                .with_context(|_| KeyedSnafu { key })?,
            key.direction,
        ))
    }
}
