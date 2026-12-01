use crate::area::Area;
use crate::caret::Caret;
use crate::context::QueryContext;
use crate::error::{KeyedError, KeyedSnafu};
use crate::geometry::AreaBounds;
use crate::geometry::Cardinal;
use crate::graph::Graph;
use crate::key::QueryKey;
use crate::line::Line;
use crate::query::{ElementInformation, ElementInformation2D, ElementKind, Qry, ToQuery};
use crate::query_impl;
use crate::surface::Surface;
use crate::tile::Tile;
use geotm_macros::{Encode, QueryKey};
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, Snafu};
use std::fmt::Debug;
use std::fmt::Display;
use std::fmt::Formatter;
use std::ops::Deref;
use uuid::Uuid;

pub(crate) trait CanonNode: QueryKey + AsRef<Uuid> + From<Uuid> + Into<Uuid> {}

#[derive(Copy, Clone, Eq, PartialEq, Hash, Serialize, Deserialize, QueryKey, Encode)]
#[encode("?{}")]
#[repr(transparent)]
pub struct Node<K = Uuid>(#[serde(bound(deserialize = "K: QueryKey"))] pub K)
where
    K: QueryKey;

impl AsRef<Uuid> for Node {
    fn as_ref(&self) -> &Uuid {
        &self.0
    }
}

impl CanonNode for Node {}

impl From<Node> for Uuid {
    fn from(value: Node) -> Self {
        value.0
    }
}

impl From<Uuid> for Node {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl From<Surface> for Node {
    fn from(value: Surface) -> Self {
        Self(value.0)
    }
}

impl From<Tile> for Node {
    fn from(value: Tile) -> Self {
        Self(value.0)
    }
}

impl<N> From<Caret<N>> for Node
where
    N: CanonNode,
{
    fn from(value: Caret<N>) -> Self {
        Self(*value.node.as_ref())
    }
}
impl TryFrom<Line> for Node {
    type Error = <Tile as TryFrom<Line>>::Error;

    fn try_from(value: Line) -> Result<Self, Self::Error> {
        Ok(Tile::try_from(value)?.into())
    }
}

impl TryFrom<Area> for Node {
    type Error = <Tile as TryFrom<Area>>::Error;

    fn try_from(value: Area) -> Result<Self, Self::Error> {
        Ok(Tile::try_from(value)?.into())
    }
}

query_impl! { TryFrom<Line | Area> for Node }
query_impl! { <N> From<Caret<N>> for Node where N : CanonNode }

pub trait NodeQuery<N>: ToQuery
where
    N: QueryKey,
{
    fn to_side(self, side: Cardinal) -> Self::Query<Caret<N>>;
}

impl<N> ElementInformation for Qry<'_, N>
where
    N: CanonNode,
{
    fn kind(&self) -> ElementKind {
        if self.context.containing_surfaces.contains_key(self.as_ref()) {
            ElementKind::Tile
        } else {
            ElementKind::Surface
        }
    }
}

impl<N> ElementInformation2D for Qry<'_, N>
where
    N: CanonNode,
{
    fn bounds(&self) -> AreaBounds {
        self.context.bounds[self.as_ref()]
    }
}

impl<'a, N> NodeQuery<N> for Qry<'a, N>
where
    N: CanonNode,
    Self: ToQuery<Query<Caret<N>> = Qry<'a, Caret<N>>> + Deref<Target = N>,
{
    fn to_side(self, side: Cardinal) -> Self::Query<Caret<N>> {
        self.to(Caret::new(*self, side))
    }
}

#[derive(Debug, Snafu)]
#[snafu(visibility(pub(in super)))]
#[snafu(display(
    "Ambiguous attempt to convert a key that spans multiple nodes into a single node: {key:?}"
))]
pub struct TooManyNodesError<K>
where
    K: QueryKey,
{
    key: K,
}

#[derive(Debug, Snafu)]
#[snafu(visibility(pub))]
#[snafu(display("No matching node could be found"))]
pub struct NodeNotFound;

impl QueryContext<Node> for Graph {
    type OutKey = Node;
    type ErrorDetail = NodeNotFound;

    fn resolve(
        &self,
        key: Node,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Node, Self::ErrorDetail>> {
        if !self.bounds.contains_key(key.as_ref()) {
            Err(NodeNotFound).with_context(|_| KeyedSnafu { key })
        } else {
            Ok(self.to(key))
        }
    }
}
