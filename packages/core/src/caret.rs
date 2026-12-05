use crate::error::{KeyedError, KeyedSnafu};
use crate::geometry::{AxisBounds, Cardinal, LineBounds, Sign};
use crate::graph::Graph;
use crate::key::{Key};
use crate::links::Neighbours;
use crate::node::{NodeKey, NodeQuery};
use crate::query::{
    BoundedQuery, GapBoundedQuery, Navigation, NavigationMut, Qry, ToQuery,
};
use crate::resolve::QueryResolver;

use crate::surface::{InteriorQuery, Surface};
use crate::tile::Tile;
use geotm_macros::{Encode, Key};
use serde::{Deserialize, Serialize};
use serde::de::DeserializeOwned;
use snafu::ResultExt;
use std::cmp::Ordering;

/// A caret is a position on the side of a node.
/// they provide the step function for navigating along the gutter of carets parallel to them.
#[derive(Copy, Clone, Eq, PartialEq, Key, Serialize, Deserialize, Encode)]
#[encode("{node}.{side}")]
pub struct Caret<K>
where
    K: Key,
{
    #[serde(bound = "K: Serialize + DeserializeOwned")]
    pub node: K,
    pub side: Cardinal,
}

impl<K> Caret<K>
where
    K: Key,
{
    pub fn new(node: K, side: Cardinal) -> Self {
        Self { node, side }
    }
}

pub trait CaretQuery: ToQuery {
    type Node: Key;
    type Neighbours: Key;
    fn to_node(self) -> Self::Query<Self::Node>;

    fn to_neighbours(self) -> Self::Query<Self::Neighbours>;
}

pub trait CaretNavigationMut<N>: NavigationMut
where
    N: Key,
{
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


impl<'a, N> CaretQuery for Qry<'_, Caret<N>>
where
    N: NodeKey,
    Self: ToQuery,
{
    type Node = N;
    type Neighbours = Neighbours<N>;

    fn to_node(self) -> Self::Query<Self::Node> {
        self.to(self.node)
    }

    fn to_neighbours(self) -> Self::Query<Self::Neighbours> {
        self.to(Neighbours(*self))
    }
}


impl<N> InteriorQuery for Qry<'_, Caret<N>>
where
    N: NodeKey,
    Self: ToQuery<Query<N>: InteriorQuery + ToQuery<Query<Surface>=Self::Query<Surface>>>,
{
    fn to_surface(self) -> Self::Query<Surface> {
        self.to_node().to_surface()
    }
}

impl<'a, N> Ord for Qry<'a, Caret<N>>
where
    N: NodeKey,
    Self: GapBoundedQuery<AxisBounds>,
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

impl<N> QueryResolver<Caret<N>> for Graph
where
    Self: QueryResolver<N, OutKey = N>,
    N: NodeKey + 'static,
{
    type OutKey = Caret<N>;
    type ErrorDetail = KeyedError<N, <Self as QueryResolver<N>>::ErrorDetail>;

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
