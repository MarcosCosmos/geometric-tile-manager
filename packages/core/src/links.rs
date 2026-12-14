use crate::caret::Caret;
use crate::error::{KeyedError, KeyedSnafu};
use crate::geometry::Cardinal;
use crate::graph::Graph;
use crate::navigation::{IterExt, MapWith};
use crate::node::{Node, NodeKey};
use crate::query::KeyResolver;
use crate::query::{Qry, Query, UncheckedQueryFactory};
use crate::surface::Surface;
use crate::tile::Tile;
use crate::wrap::ToEnumQuery;
use crate::{CaretQuery, SidedQuery, ToVariantsQuery};
use geotm_macros::Shorthand;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::fmt::{Debug, Display};
use uuid::Uuid;

mod private {
    use crate::query::Qry;
    use crate::{Cardinal, Caret};
    use uuid::Uuid;

    pub trait LinksImpl {
        type Neighbour;
        type Items;
        fn items(&self) -> Self::Items;

        fn to_item<'a>(context: Qry<'a, Cardinal>, id: &Uuid) -> Qry<'a, Caret<Self::Neighbour>>;
    }
}

use private::LinksImpl;

/// todo: note: this ends up nesting poorly making it hard to look up e.g. Neighbours<Current> via a single command, although for now there aren't really good single-command use cases for neighbours anyway.
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("[{:?}]")]
pub struct Neighbours<K>(#[serde(bound = "K: Serialize + DeserializeOwned")] pub Caret<K>);

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("|{:?}|")]
#[repr(transparent)]
pub struct SentinelLinks<K = Uuid>(
    #[serde(bound = "K: Serialize + DeserializeOwned")] pub Caret<Surface<K>>,
);

pub trait LinksQuery: Query {
    type Owner: Copy;
    type Neighbour: Copy;
    type ToIter: DoubleEndedIterator
        + Iterator<Item = <Self::Context as UncheckedQueryFactory>::Query<Caret<Self::Neighbour>>>;
    fn is_empty(&self) -> bool;
    fn len(&self) -> usize;
    fn to_owner(self) -> <Self::Context as UncheckedQueryFactory>::Query<Caret<Self::Owner>>;
    fn to_iter(self) -> Self::ToIter;
}

impl<K> Neighbours<K> {
    pub fn new(node: K, side: Cardinal) -> Self {
        Self(Caret { node, side })
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("{:?}")]
pub enum Links<N = Neighbours<Node>, S = SentinelLinks>
where
    N: Display + Debug,
    S: Display + Debug,
{
    Neighbours(N),
    Sentinel(S),
}

impl<N, S> Links<N, S>
where
    N: Display + Debug,
    S: Display + Debug,
{
    pub fn is_neighbours(&self) -> bool {
        matches!(self, Self::Neighbours(_))
    }

    pub fn is_sentinel(&self) -> bool {
        matches!(self, Self::Sentinel(_))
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

impl<'a> LinksImpl for Qry<'a, Neighbours<Tile>> {
    type Neighbour = Tile;
    type Items = &'a [Uuid];
    fn items(&self) -> &'a [Uuid] {
        self.graph
            .tile_neighbourhoods
            .get(self.0.node.as_ref())
            .map(|group| group[self.0.side].as_slice())
            .unwrap_or_default()
    }

    fn to_item<'b>(context: Qry<'b, Cardinal>, id: &Uuid) -> Qry<'b, Caret<Tile>> {
        context.to(Tile(*id)).to_side(!*context)
    }
}

impl<'a> LinksImpl for Qry<'a, Neighbours<Surface>> {
    type Neighbour = Surface;
    type Items = &'a [Uuid];
    fn items(&self) -> &'a [Uuid] {
        self.graph
            .surface_neighbourhoods
            .get(self.0.node.as_ref())
            .map(|group| group[self.0.side].as_slice())
            .unwrap_or_default()
    }

    fn to_item<'b>(context: Qry<'b, Cardinal>, id: &Uuid) -> Qry<'b, Caret<Surface>> {
        context.to(Surface(*id)).to_side(!*context)
    }
}

impl<'a> LinksImpl for Qry<'a, SentinelLinks> {
    type Neighbour = Tile;
    type Items = &'a [Uuid];
    fn items(&self) -> &'a [Uuid] {
        self.graph
            .sentinel_neighbourhoods
            .get(self.0.node.as_ref())
            .map(|group| group[self.0.side].as_slice())
            .unwrap_or_default()
    }

    fn to_item<'b>(context: Qry<'b, Cardinal>, id: &Uuid) -> Qry<'b, Caret<Tile>> {
        context.to(Tile(*id)).to_side(*context)
    }
}

impl<'a, N> LinksQuery for Qry<'a, Neighbours<N>>
where
    N: NodeKey,
    Self: LinksImpl<Items = &'a [Uuid], Neighbour = N>,
{
    type Owner = N;
    type Neighbour = N;
    type ToIter = MapWith<
        std::slice::Iter<'a, Uuid>,
        Qry<'a, Cardinal>,
        fn(Qry<'a, Cardinal>, &Uuid) -> <Self::Context as UncheckedQueryFactory>::Query<Caret<N>>,
    >;

    fn is_empty(&self) -> bool {
        self.items().is_empty()
    }

    fn len(&self) -> usize {
        self.items().len()
    }

    fn to_owner(self) -> Qry<'a, Caret<N>> {
        self.to(self.0)
    }

    fn to_iter(self) -> Self::ToIter {
        self.items()
            .iter()
            .map_with(self.to(self.to_owner().side), Self::to_item)
    }
}

impl<'a> LinksQuery for Qry<'a, Neighbours<Node>> {
    type Owner = Node;
    type Neighbour = Node;
    type ToIter = MapWith<
        std::slice::Iter<'a, Uuid>,
        Qry<'a, Cardinal>,
        fn(
            Qry<'a, Cardinal>,
            &Uuid,
        ) -> <Self::Context as UncheckedQueryFactory>::Query<Caret<Node>>,
    >;

    fn is_empty(&self) -> bool {
        match self.variants() {
            Node::Tile(neighbours) => neighbours.is_empty(),
            Node::Surface(neighbours) => neighbours.is_empty(),
        }
    }

    fn len(&self) -> usize {
        match self.variants() {
            Node::Tile(neighbours) => neighbours.len(),
            Node::Surface(neighbours) => neighbours.len(),
        }
    }

    fn to_owner(self) -> Qry<'a, Caret<Node>> {
        self.to(self.0)
    }

    fn to_iter(self) -> Self::ToIter {
        let context = self.to(self.to_owner().side);
        match self.variants() {
            Node::Tile(neighbours) => neighbours.items().iter().map_with(context, |ctx, id| {
                Qry::<'a, Neighbours<Tile>>::to_item(ctx, id).wrap()
            }),
            Node::Surface(neighbours) => neighbours.items().iter().map_with(context, |ctx, id| {
                Qry::<'a, Neighbours<Surface>>::to_item(ctx, id).wrap()
            }),
        }
    }
}

impl<'a> LinksQuery for Qry<'a, SentinelLinks> {
    type Owner = Surface;
    type Neighbour = Tile;
    type ToIter = MapWith<
        std::slice::Iter<'a, Uuid>,
        Qry<'a, Cardinal>,
        fn(
            Qry<'a, Cardinal>,
            &Uuid,
        ) -> <Self::Context as UncheckedQueryFactory>::Query<Caret<Tile>>,
    >;

    fn is_empty(&self) -> bool {
        self.items().is_empty()
    }

    fn len(&self) -> usize {
        self.items().len()
    }

    fn to_owner(self) -> Qry<'a, Caret<Surface>> {
        self.to(self.0)
    }

    fn to_iter(self) -> Self::ToIter {
        self.items()
            .iter()
            .map_with(self.to(self.to_owner().side), Self::to_item)
    }
}

impl<'a> LinksQuery for Qry<'a, Links> {
    type Owner = Node;
    type Neighbour = Node;
    type ToIter = MapWith<
        std::slice::Iter<'a, Uuid>,
        Qry<'a, Cardinal>,
        fn(
            Qry<'a, Cardinal>,
            &Uuid,
        ) -> <Self::Context as UncheckedQueryFactory>::Query<Caret<Node>>,
    >;

    fn is_empty(&self) -> bool {
        match self.variants() {
            Links::Neighbours(neighbours) => neighbours.is_empty(),
            Links::Sentinel(sentinel) => sentinel.is_empty(),
        }
    }

    fn len(&self) -> usize {
        match self.variants() {
            Links::Neighbours(neighbours) => neighbours.len(),
            Links::Sentinel(sentinel) => sentinel.len(),
        }
    }

    fn to_owner(self) -> Qry<'a, Caret<Node>> {
        match self.variants() {
            Links::Neighbours(neighbours) => neighbours.to_owner(),
            Links::Sentinel(sentinel) => sentinel.to_owner().wrap(),
        }
    }

    fn to_iter(self) -> Self::ToIter {
        match self.variants() {
            Links::Neighbours(neighbours) => neighbours.into_iter(),
            Links::Sentinel(sentinel) => sentinel
                .items()
                .iter()
                .map_with(self.to(self.to_owner().side), |ctx, id| {
                    Qry::<'a, SentinelLinks>::to_item(ctx, id).wrap()
                }),
        }
    }
}

impl<'a, L> IntoIterator for Qry<'a, L>
where
    Self: LinksQuery,
{
    type Item = <<Self as LinksQuery>::ToIter as Iterator>::Item;
    type IntoIter = <Self as LinksQuery>::ToIter;

    fn into_iter(self) -> Self::IntoIter {
        self.to_iter()
    }
}

impl ToEnumQuery for Qry<'_, Neighbours<Tile>> {
    type Enum = Neighbours<Node>;

    fn wrap(self) -> <Self::Context as UncheckedQueryFactory>::Query<Self::Enum> {
        self.to((*self).into())
    }
}

impl ToEnumQuery for Qry<'_, Neighbours<Surface>> {
    type Enum = Neighbours<Node>;

    fn wrap(self) -> <Self::Context as UncheckedQueryFactory>::Query<Self::Enum> {
        self.to((*self).into())
    }
}

impl ToEnumQuery for Qry<'_, Neighbours<Node>> {
    type Enum = Links;

    fn wrap(self) -> <Self::Context as UncheckedQueryFactory>::Query<Self::Enum> {
        self.to((*self).into())
    }
}

impl ToEnumQuery for Qry<'_, SentinelLinks> {
    type Enum = Links;

    fn wrap(self) -> <Self::Context as UncheckedQueryFactory>::Query<Self::Enum> {
        self.to((*self).into())
    }
}

impl ToVariantsQuery for Qry<'_, Links> {
    type Variants = Links<
        <Self::Context as UncheckedQueryFactory>::Query<Neighbours<Node>>,
        <Self::Context as UncheckedQueryFactory>::Query<SentinelLinks>,
    >;

    fn variants(self) -> Self::Variants {
        match *self {
            Links::Neighbours(neighbours) => Links::Neighbours(self.to(neighbours)),
            Links::Sentinel(sentinel) => Links::Sentinel(self.to(sentinel)),
        }
    }
}

impl ToVariantsQuery for Qry<'_, Neighbours<Node>> {
    type Variants = Node<
        <Self::Context as UncheckedQueryFactory>::Query<Neighbours<Tile>>,
        <Self::Context as UncheckedQueryFactory>::Query<Neighbours<Surface>>,
    >;

    fn variants(self) -> Self::Variants {
        match self.to(self.0).variants() {
            Node::Tile(caret) => Node::Tile(caret.to_neighbours()),
            Node::Surface(caret) => Node::Surface(caret.to_neighbours()),
        }
    }
}

impl<K> KeyResolver<Neighbours<K>> for Graph
where
    K: NodeKey + 'static,
    Self: KeyResolver<K, Resolved = K>,
{
    type Resolved = Neighbours<K>;
    type Error = KeyedError<Neighbours<K>, <Self as KeyResolver<K>>::Error>;

    fn resolve(&self, key: Neighbours<K>) -> Result<Self::Resolved, Self::Error> {
        Ok(Neighbours::new(
            self.resolve(key.0.node)
                .with_context(|_| KeyedSnafu { key })?,
            key.0.side,
        ))
    }
}

impl KeyResolver<Neighbours<Uuid>> for Graph {
    type Resolved = Neighbours<<Self as KeyResolver<Uuid>>::Resolved>;
    type Error = KeyedError<Neighbours<Uuid>, <Self as KeyResolver<Uuid>>::Error>;

    fn resolve(&self, key: Neighbours<Uuid>) -> Result<Self::Resolved, Self::Error> {
        Ok(Neighbours::new(
            self.resolve(key.0.node)
                .with_context(|_| KeyedSnafu { key })?,
            key.0.side,
        ))
    }
}

impl KeyResolver<SentinelLinks> for Graph {
    type Resolved = SentinelLinks;
    type Error = KeyedError<SentinelLinks, <Self as KeyResolver<Caret<Surface>>>::Error>;

    fn resolve(&self, key: SentinelLinks) -> Result<Self::Resolved, Self::Error> {
        Ok(SentinelLinks(
            self.resolve(key.0).with_context(|_| KeyedSnafu { key })?,
        ))
    }
}
