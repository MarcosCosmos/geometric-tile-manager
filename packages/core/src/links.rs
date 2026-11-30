use crate::caret::{Caret, CaretQuery};
use crate::context::QueryContext;
use crate::error::{KeyedError, KeyedSnafu, QueryError, WrongKindError, WrongKindSnafu};
use crate::geometry::Cardinal;
use crate::graph::Graph;
use crate::iter::QueryIter;
use crate::key::{QueryKey, query_impl};
use crate::node::{CanonNode, Node, NodeQuery};
use crate::query::{ElementInformation, ElementInformation2D, ElementKind, GraphQuery, Query,
    Standardisation,
};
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
    Sentinel(SentinelLinks)
}

impl Display for Links {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Debug::fmt(self, f)
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, QueryKey, Encode)]
#[encode("[{}]")]
pub struct Neighbours<K>(pub Caret<K>)
where
    K: QueryKey;

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, QueryKey, Encode)]
#[encode("|{}|")]
pub struct SentinelLinks<K=Uuid>(#[serde(bound(deserialize = "K: QueryKey"))]pub Caret<Surface<K>>) where K: QueryKey;

pub trait LinkQuery<'a>
{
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

impl From<Caret<Tile>> for Neighbours<Tile>
{
    fn from(value: Caret<Tile>) -> Self {
        Self(value.into())
    }
}

impl From<Caret<Surface>> for Neighbours<Surface>
{
    fn from(value: Caret<Surface>) -> Self {
        Self(value.into())
    }
}

impl From<Caret<Surface>> for SentinelLinks
{
    fn from(value: Caret<Surface>) -> Self {
        Self(value.into())
    }
}

impl From<Neighbours<Tile>> for Links
{
    fn from(value: Neighbours<Tile>) -> Self {
        Self::Tile(value)
    }
}

impl From<Neighbours<Surface>> for Links
{
    fn from(value: Neighbours<Surface>) -> Self {
        Self::Surface(value)
    }
}

impl From<SentinelLinks> for Links
{
    fn from(value: SentinelLinks) -> Self {
        Self::Sentinel(value)
    }
}

query_impl! { From<Caret<Tile>> for Neighbours<Tile> }
query_impl! { From<Caret<Surface>> for Neighbours<Surface> }
query_impl! { From<Caret<Surface>> for SentinelLinks }

query_impl! { From<Neighbours<Tile> | Neighbours<Surface> | SentinelLinks> for Links }

impl<'a, N> ElementInformation for Query<'a, Neighbours<N>>
where
    N: CanonNode,
    Query<'a, Caret<N>>: ElementInformation,
{
    fn kind(&self) -> ElementKind {
        self.to(self.0).kind()
    }
}

impl<'a> LinkQuery<'a> for Query<'a, Neighbours<Tile>> {
    fn items(&self) -> &'a [Uuid] {
        &self
            .context
            .tile_neighbourhoods
            .get(self.0.node.as_ref())
            .map(|group| group[self.0.side].as_slice())
            .unwrap_or_default()
    }
}

impl<'a> LinkQuery<'a> for Query<'a, Neighbours<Surface>> {
    fn items(&self) -> &'a [Uuid] {
        self.context
            .surface_neighbourhoods
            .get(self.0.node.as_ref())
            .map(|group| group[self.0.side].as_slice())
            .unwrap_or_default()
    }
}

impl<'a> LinkQuery<'a> for Query<'a, SentinelLinks> {
    fn items(&self) -> &'a [Uuid] {
        &self
            .context
            .sentinel_neighbourhoods
            .get(self.0.node.as_ref())
            .map(|group| group[self.0.side].as_slice())
            .unwrap_or_default()
    }
}

impl<'a, N> IntoIterator for Query<'a, Neighbours<N>>
where
    Query<'a, Neighbours<N>>: LinkQuery<'a>,
    N: CanonNode
{
    type Item = Query<'a, N>;
    type IntoIter = QueryIter<'a, N, Uuid, std::slice::Iter<'a, Uuid>>;

    fn into_iter(self) -> Self::IntoIter {
        QueryIter::new(self.context, self.items().iter())
    }
}

impl<'a> LinkQuery<'a> for Query<'a, Links> {
    fn items(&self) -> &'a [Uuid] {
        match **self {
            Links::Tile(tiles) => self.to(tiles).items(),
            Links::Surface(surfaces) => self.to(surfaces).items(),
            Links::Sentinel(sentinel) => self.to(sentinel).items(),
        }
    }
}

impl<'a> IntoIterator for Query<'a, SentinelLinks> {
    type Item = Query<'a, Tile>;
    type IntoIter = QueryIter<'a, Tile, Uuid, std::slice::Iter<'a, Uuid>>;

    fn into_iter(self) -> Self::IntoIter {
        QueryIter::new(self.context, self.items().iter())
    }
}

impl<'a> IntoIterator for Query<'a, Links> {
    type Item = Query<'a, Node>;
    type IntoIter = QueryIter<'a, Node, Uuid, std::slice::Iter<'a, Uuid>>;

    fn into_iter(self) -> Self::IntoIter {
        QueryIter::new(self.context, self.items().iter())
    }
}


impl<K> QueryContext<Neighbours<K>> for Graph
where
    Self: QueryContext<K, OutKey: CanonNode>,
    K: CanonNode,
{
    type OutKey = Neighbours<<Self as QueryContext<K>>::OutKey>;
    type ErrorDetail = QueryError<K, <Self as QueryContext<K>>::ErrorDetail, WrongKindError>;

    fn resolve(
        &self,
        key: Neighbours<K>,
    ) -> Result<Query<'_, Self::OutKey>, KeyedError<Neighbours<K>, Self::ErrorDetail>> {
        (|| {
            let caret: Caret<K> = key.into();
            Ok(Query::new(
                self,
                Neighbours::new(*self.resolve(caret.node)?, caret.side),
            ))
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}
