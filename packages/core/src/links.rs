use crate::caret::Caret;
use crate::context::QueryContext;
use crate::error::{KeyedError, KeyedSnafu, QueryError, WrongKindError};
use crate::geometry::Cardinal;
use crate::graph::Graph;
use crate::iter::{IterExt, MapWith};
use crate::key::{QueryKey, query_impl};
use crate::node::{CanonNode, Node};
use crate::query::{ElementInformation, ElementKind, Qry, ToQuery};
use crate::surface::Surface;
use crate::tile::Tile;
use geotm_macros::{Encode, QueryKey};
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::fmt::{Debug, Display, Formatter};
use uuid::Uuid;

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, QueryKey)]
pub enum Links {
    Tile(Neighbours<Tile>),
    Surface(Neighbours<Surface>),
    Sentinel(SentinelLinks),
}

impl Display for Links {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Debug::fmt(self, f)
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, QueryKey, Encode)]
#[encode("[{}]")]
#[repr(transparent)]
pub struct Neighbours<K>(#[serde(bound(deserialize = "K: QueryKey"))] pub Caret<K>)
where
    K: QueryKey;

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, QueryKey, Encode)]
#[encode("|{}|")]
#[repr(transparent)]
pub struct SentinelLinks<K = Uuid>(
    #[serde(bound(deserialize = "K: QueryKey"))] pub Caret<Surface<K>>,
)
where
    K: QueryKey;

pub trait LinkQuery<'a> {
    fn items(&self) -> &'a [Uuid];
}

impl<K> Neighbours<K>
where
    K: QueryKey,
{
    pub fn new(node: K, side: Cardinal) -> Self {
        Self(Caret { node, side })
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

impl From<Caret<Surface>> for SentinelLinks {
    fn from(value: Caret<Surface>) -> Self {
        Self(value)
    }
}

impl From<Neighbours<Tile>> for Links {
    fn from(value: Neighbours<Tile>) -> Self {
        Self::Tile(value)
    }
}

impl From<Neighbours<Surface>> for Links {
    fn from(value: Neighbours<Surface>) -> Self {
        Self::Surface(value)
    }
}

impl From<SentinelLinks> for Links {
    fn from(value: SentinelLinks) -> Self {
        Self::Sentinel(value)
    }
}

query_impl! { From<Caret<Tile>> for Neighbours<Tile> }
query_impl! { From<Caret<Surface>> for Neighbours<Surface> }
query_impl! { From<Caret<Surface>> for SentinelLinks }

query_impl! { From<Neighbours<Tile> | Neighbours<Surface> | SentinelLinks> for Links }

impl<N> ElementInformation for Qry<'_, Neighbours<N>>
where
    N: CanonNode,
    Self: ToQuery<Query<Caret<N>>: ElementInformation>,
{
    fn kind(&self) -> ElementKind {
        self.to(self.0).kind()
    }
}

impl<'a> LinkQuery<'a> for Qry<'a, Neighbours<Tile>> {
    fn items(&self) -> &'a [Uuid] {
        self.context
            .tile_neighbourhoods
            .get(self.0.node.as_ref())
            .map(|group| group[self.0.side].as_slice())
            .unwrap_or_default()
    }
}

impl<'a> LinkQuery<'a> for Qry<'a, Neighbours<Surface>> {
    fn items(&self) -> &'a [Uuid] {
        self.context
            .surface_neighbourhoods
            .get(self.0.node.as_ref())
            .map(|group| group[self.0.side].as_slice())
            .unwrap_or_default()
    }
}

impl<'a> LinkQuery<'a> for Qry<'a, SentinelLinks> {
    fn items(&self) -> &'a [Uuid] {
        self.context
            .sentinel_neighbourhoods
            .get(self.0.node.as_ref())
            .map(|group| group[self.0.side].as_slice())
            .unwrap_or_default()
    }
}

impl<'a, N> IntoIterator for Qry<'a, Neighbours<N>>
where
    Qry<'a, Neighbours<N>>: LinkQuery<'a>,
    N: CanonNode,
{
    type Item = Qry<'a, N>;
    type IntoIter =
        MapWith<std::slice::Iter<'a, Uuid>, &'a Graph, fn(&'a Graph, &Uuid) -> Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.items()
            .iter()
            .map_with(self.context, |graph, id| graph.to((*id).into()))
    }
}

impl<'a> LinkQuery<'a> for Qry<'a, Links> {
    fn items(&self) -> &'a [Uuid] {
        match **self {
            Links::Tile(tiles) => self.to(tiles).items(),
            Links::Surface(surfaces) => self.to(surfaces).items(),
            Links::Sentinel(sentinel) => self.to(sentinel).items(),
        }
    }
}

impl<'a> IntoIterator for Qry<'a, SentinelLinks> {
    type Item = Qry<'a, Tile>;
    type IntoIter =
        MapWith<std::slice::Iter<'a, Uuid>, &'a Graph, fn(&'a Graph, &Uuid) -> Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.items()
            .iter()
            .map_with(self.context, |graph, id| graph.to((*id).into()))
    }
}

impl<'a> IntoIterator for Qry<'a, Links> {
    type Item = Qry<'a, Node>;
    type IntoIter =
        MapWith<std::slice::Iter<'a, Uuid>, &'a Graph, fn(&'a Graph, &Uuid) -> Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.items()
            .iter()
            .map_with(self.context, |graph, id| graph.to((*id).into()))
    }
}

impl<K> QueryContext<Neighbours<K>> for Graph
where
    Self: QueryContext<K, OutKey: CanonNode>,
    K: CanonNode + 'static,
{
    type OutKey = Neighbours<<Self as QueryContext<K>>::OutKey>;
    type ErrorDetail = QueryError<K, <Self as QueryContext<K>>::ErrorDetail, WrongKindError>;

    fn resolve(
        &self,
        key: Neighbours<K>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Neighbours<K>, Self::ErrorDetail>> {
        (|| {
            let caret: Caret<K> = key.into();
            Ok(self.to(Neighbours::new(*self.resolve(caret.node)?, caret.side)))
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}
