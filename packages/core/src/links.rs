use crate::caret::Caret;
use crate::error::{KeyedError, KeyedSnafu, QueryError, WrongKindError};
use crate::geometry::Cardinal;
use crate::graph::Graph;
use crate::iter::{IterExt, MapWith};
use crate::key::{Key};
use crate::mix::ToEnumQuery;
use crate::node::{Node, NodeKey};
use crate::query::{Qry, ToQuery};
use crate::resolve::QueryResolver;
use crate::surface::Surface;
use crate::tile::Tile;
use crate::{CaretQuery, ToVariantsQuery};
use geotm_macros::{Encode, Key};
use serde::{Deserialize, Serialize};
use serde::de::DeserializeOwned;
use snafu::ResultExt;
use std::fmt::{Debug, Display};
use uuid::Uuid;

#[derive(Copy, Clone, Eq, PartialEq, Key, Serialize, Deserialize, Encode)]
#[encode("[{}]")]
#[repr(transparent)]
pub struct Neighbours<K>(#[serde(bound = "K: Serialize + DeserializeOwned")] pub Caret<K>)
where
    K: Key;

#[derive(Copy, Clone, Eq, PartialEq, Key, Serialize, Deserialize, Encode)]
#[encode("|{}|")]
#[repr(transparent)]
pub struct SentinelLinks<K = Uuid>(#[serde(bound = "K: Serialize + DeserializeOwned")] pub Caret<Surface<K>>)
where
    K: Key;

pub trait LinksQuery<'a>: ToQuery {
    type Owner: Key;
    type Node: Key;
    fn items(&self) -> &'a [Uuid];
    fn to_owner(self) -> Self::Query<Self::Owner>;
}

impl<K> Neighbours<K>
where
    K: Key,
{
    pub fn new(node: K, side: Cardinal) -> Self {
        Self(Caret { node, side })
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Key, Serialize, Deserialize, Encode)]
#[encode("?{}")]
pub enum Links<N=Neighbours<Node>, S=SentinelLinks> where N: Display + Debug, S: Display + Debug {
    Neighbours(N),
    Sentinel(S),
}

impl<N, S> Links<N, S>
where N: Display + Debug, S: Display + Debug
{
    pub fn is_neighbours(&self) -> bool {
        match self {
            Self::Neighbours(_) => true,
            _ => false,
        }
    }

    pub fn is_sentinel(&self) -> bool {
        match self {
            Self::Sentinel(_) => true,
            _ => false,
        }
    }

    pub fn neighbours(self) -> Option<N> {
        match self {
            Self::Neighbours(neighbours) => Some(neighbours),
            Self::Sentinel(_sentinel) => None,
        }
    }

    pub fn sentinel(self) -> Option<S> {
        match self {
            Self::Sentinel(sentinel) => Some(sentinel),
            Self::Neighbours(_) => None,
        }
    }

    pub fn unwrap_neighbours(self) -> N {
        match self {
            Self::Neighbours(neighbours) => neighbours,
            Self::Sentinel(sentinel) => panic!(
                "Called `Links::unwrap_neighbours() on a `Sentinel` value: {:#?}",
                sentinel
            ),
        }
    }

    pub fn unwrap_sentinel(self) -> S {
        match self {
            Self::Sentinel(sentinel) => sentinel,
            Self::Neighbours(neighbours) => panic!(
                "Called `Links::unwrap_sentinel() on a `Neighbours` value: {:#?}",
                neighbours
            ),
        }
    }
}

impl From<Caret<Tile>> for Neighbours<Tile> {
    fn from(value: Caret<Tile>) -> Self {
        Self(value)
    }
}

impl From<Caret<Surface>> for Neighbours<Surface> {
    fn from(value: Caret<Surface>) -> Self {
        Self(value)
    }
}

impl From<Neighbours<Tile>> for Neighbours<Node> {
    fn from(value: Neighbours<Tile>) -> Self {
        Self(Caret::<Node>::from(value.0))
    }
}

impl From<Neighbours<Surface>> for Neighbours<Node> {
    fn from(value: Neighbours<Surface>) -> Self {
        Self(Caret::<Node>::from(value.0))
    }
}


impl From<Caret<Node>> for Neighbours<Node> {
    fn from(value: Caret<Node>) -> Self {
        Self(value)
    }
}

impl From<Caret<Surface>> for SentinelLinks {
    fn from(value: Caret<Surface>) -> Self {
        Self(value)
    }
}

impl From<Neighbours<Tile>> for Links {
    fn from(value: Neighbours<Tile>) -> Self {
        Self::from(Neighbours::<Node>::from(value))
    }
}

impl From<Neighbours<Surface>> for Links {
    fn from(value: Neighbours<Surface>) -> Self {
        Self::from(Neighbours::<Node>::from(value))
    }
}

impl From<Neighbours<Node>> for Links {
    fn from(value: Neighbours<Node>) -> Self {
        Self::Neighbours(value)
    }
}

impl From<SentinelLinks> for Links {
    fn from(value: SentinelLinks) -> Self {
        Self::Sentinel(value)
    }
}

impl<'a> LinksQuery<'a> for Qry<'a, Neighbours<Tile>> {
    type Owner = Caret<Tile>;
    type Node = Tile;
    fn items(&self) -> &'a [Uuid] {
        self.graph
            .tile_neighbourhoods
            .get(self.0.node.as_ref())
            .map(|group| group[self.0.side].as_slice())
            .unwrap_or_default()
    }

    fn to_owner(self) -> Self::Query<Self::Owner> {
        self.to(self.0)
    }
}

impl <'a> LinksQuery<'a> for Qry<'a, Neighbours<Surface>> {
    type Owner = Caret<Surface>;
    type Node = Surface;
    fn items(&self) -> &'a [Uuid] {
        self.graph
            .surface_neighbourhoods
            .get(self.0.node.as_ref())
            .map(|group| group[self.0.side].as_slice())
            .unwrap_or_default()
    }
    fn to_owner(self) -> Self::Query<Self::Owner> {
        self.to(self.0)
    }
}

impl <'a> LinksQuery<'a> for Qry<'a, Neighbours<Node>> {
    type Owner = Caret<Node>;
    type Node = Node;
    fn items(&self) -> &'a [Uuid] {
        match self.to_variants() {
            Node::Tile(tile) => tile.items(),
            Node::Surface(surface) => surface.items(),
        }
    }
    fn to_owner(self) -> Self::Query<Self::Owner> {
        self.to(self.0)
    }
}

impl <'a> LinksQuery<'a> for Qry<'a, SentinelLinks> {
    type Owner = Caret<Surface>;
    type Node = Tile;
    fn items(&self) -> &'a [Uuid] {
        self.graph
            .sentinel_neighbourhoods
            .get(self.0.node.as_ref())
            .map(|group| group[self.0.side].as_slice())
            .unwrap_or_default()
    }
    fn to_owner(self) -> Self::Query<Self::Owner> {
        self.to(self.0)
    }
}

impl <'a> LinksQuery<'a> for Qry<'a, Links> {
    type Owner = Caret<Node>;
    type Node = Node;

    fn items(&self) -> &'a [Uuid] {
        match self.to_variants() {
            Links::Neighbours(neighbours) => neighbours.items(),
            Links::Sentinel(sentinel) => sentinel.items(),
        }
    }

    fn to_owner(self) -> Self::Query<Self::Owner> {
        match self.to_variants() {
            Links::Neighbours(neighbours) => neighbours.to_owner(),
            Links::Sentinel(sentinel) => sentinel.to_owner().to_enum(),
        }
    }
}

impl<'a> IntoIterator for Qry<'a, Neighbours<Tile>> {
    type Item = Qry<'a, Tile>;
    type IntoIter =
        MapWith<std::slice::Iter<'a, Uuid>, &'a Graph, fn(&'a Graph, &Uuid) -> Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.items()
            .iter()
            .map_with(self.graph, |graph, id| graph.to(Tile(*id)))
    }
}

impl<'a> IntoIterator for Qry<'a, Neighbours<Surface>> {
    type Item = Qry<'a, Surface>;
    type IntoIter =
        MapWith<std::slice::Iter<'a, Uuid>, &'a Graph, fn(&'a Graph, &Uuid) -> Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.items()
            .iter()
            .map_with(self.graph, |graph, id| graph.to(Surface(*id)))
    }
}

impl<'a> IntoIterator for Qry<'a, Neighbours<Node>> {
    type Item = Qry<'a, Node>;
    type IntoIter =
    MapWith<std::slice::Iter<'a, Uuid>, &'a Graph, fn(&'a Graph, &Uuid) -> Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        match self.to_variants() {
            Node::Tile(neighbours) => neighbours.items().iter()
                .map_with(self.graph, |graph, id| graph.to(Tile(*id)).to_enum()),
            Node::Surface(neighbours) => neighbours.items().iter()
                .map_with(self.graph, |graph, id| graph.to(Surface(*id)).to_enum()),
        }
    }
}

impl<'a> IntoIterator for Qry<'a, SentinelLinks> {
    type Item = Qry<'a, Tile>;
    type IntoIter =
        MapWith<std::slice::Iter<'a, Uuid>, &'a Graph, fn(&'a Graph, &Uuid) -> Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        let graph = self.graph;
        self.items()
            .iter()
            .map_with(graph, |graph, id| graph.to(Tile(*id)))
    }
}

impl<'a> IntoIterator for Qry<'a, Links> {
    type Item = Qry<'a, Node>;
    type IntoIter =
    MapWith<std::slice::Iter<'a, Uuid>, &'a Graph, fn(&'a Graph, &Uuid) -> Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        match self.to_variants() {
            Links::Neighbours(neighbours) => neighbours.into_iter(),
            Links::Sentinel(sentinel) =>  sentinel.items()
                .iter()
                .map_with(self.graph, |graph, id| graph.to(Tile(*id)).to_enum())
        }
    }
}

impl ToEnumQuery for Qry<'_, Neighbours<Tile>>
{
    type Enum = Neighbours<Node>;

    fn to_enum(self) -> Self::Query<Self::Enum> {
        self.to((*self).into())
    }
}

impl ToEnumQuery for Qry<'_, Neighbours<Surface>>
{
    type Enum = Neighbours<Node>;

    fn to_enum(self) -> Self::Query<Self::Enum> {
        self.to((*self).into())
    }
}

impl ToEnumQuery for Qry<'_, Neighbours<Node>>
{
    type Enum = Links;

    fn to_enum(self) -> Self::Query<Self::Enum> {
        self.to((*self).into())
    }
}

impl ToEnumQuery for Qry<'_, SentinelLinks>
{
    type Enum = Links;

    fn to_enum(self) -> Self::Query<Self::Enum> {
        self.to((*self).into())
    }
}


impl ToVariantsQuery for Qry<'_, Links> {
    type Variants = Links<Self::Query<Neighbours<Node>>, Self::Query<SentinelLinks>>;

    fn to_variants(self) -> Self::Variants {
        match *self {
            Links::Neighbours(neighbours) => Links::Neighbours(self.to(neighbours)),
            Links::Sentinel(sentinel) => Links::Sentinel(self.to(sentinel)),
        }
    }
}

impl ToVariantsQuery for Qry<'_, Neighbours<Node>> {
    type Variants = Node<Self::Query<Neighbours<Tile>>, Self::Query<Neighbours<Surface>>>;

    fn to_variants(self) -> Self::Variants {
        match self.to(self.0).to_variants() {
            Node::Tile(caret) => Node::Tile(caret.to_neighbours()),
            Node::Surface(caret) => Node::Surface(caret.to_neighbours()),
        }
    }
}

impl<K> QueryResolver<Neighbours<K>> for Graph
where
    Self: QueryResolver<K, OutKey: NodeKey>,
    K: NodeKey + 'static,
{
    type OutKey = Neighbours<<Self as QueryResolver<K>>::OutKey>;
    type ErrorDetail = QueryError<K, <Self as QueryResolver<K>>::ErrorDetail, WrongKindError>;

    fn resolve(
        &self,
        key: Neighbours<K>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Neighbours<K>, Self::ErrorDetail>> {
        (|| {
            let caret: Caret<K> = key.0;
            Ok(self.to(Neighbours::new(*self.resolve(caret.node)?, caret.side)))
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}
