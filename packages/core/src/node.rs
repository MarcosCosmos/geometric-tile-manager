use crate::caret::Caret;
use crate::error::{EithErr, KeyedError, KeyedSnafu, LeftSnafu, RightSnafu};
use crate::geometry::AreaBounds;
use crate::geometry::Cardinal;
use crate::graph::Graph;
use crate::integrity::Validate;
use crate::query::{BoundedInformation, Qry, Qryz, Query, QueryKinds, SidedQuery};
use crate::query::KeyResolver;
use crate::surface::{InteriorQuery, Surface};
use crate::tile::Tile;
use crate::wrap::ToEnumQuery;
use crate::ToVariantsQuery;
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, Snafu};
use std::fmt::{Debug, Display};
use std::ops::Deref;
use uuid::Uuid;

pub trait NodeKey: Copy + AsRef<Uuid> + Into<Uuid> + Eq + Display + Debug + 'static {}

#[derive(Copy, Clone, Eq, PartialEq, Hash, Serialize, Deserialize, Shorthand)]
#[fmt("{:?}")]
pub enum Node<T = Tile, S = Surface> {
    Tile(T),
    Surface(S),
}

impl NodeKey for Node {}

impl<T, S> Node<T, S>
where
    T: Display + Debug,
    S: Display + Debug,
{
    pub fn is_tile(&self) -> bool {
        matches!(self, Self::Tile(_))
    }

    pub fn is_surface(&self) -> bool {
        matches!(self, Self::Tile(_))
    }

    pub fn tile(self) -> Option<T> {
        match self {
            Self::Tile(tile) => Some(tile),
            Self::Surface(_) => None,
        }
    }

    pub fn surface(self) -> Option<S> {
        match self {
            Self::Surface(surface) => Some(surface),
            Self::Tile(_) => None,
        }
    }

    pub fn unwrap_tile(self) -> T {
        match self {
            Self::Tile(tile) => tile,
            Self::Surface(surface) => panic!(
                "Called `AnyKind::unwrap_tile() on a `Surface` value: {:#?}",
                surface
            ),
        }
    }

    pub fn unwrap_surface(self) -> S {
        match self {
            Self::Surface(surface) => surface,
            Self::Tile(tile) => panic!(
                "Called `AnyKind::unwrap_surface() on a `Tile` value: {:#?}",
                tile
            ),
        }
    }
}

impl AsRef<Uuid> for Node {
    fn as_ref(&self) -> &Uuid {
        match self {
            Node::Tile(tile) => tile.as_ref(),
            Node::Surface(surface) => surface.as_ref(),
        }
    }
}

impl From<Node> for Uuid {
    fn from(value: Node) -> Self {
        match value {
            Node::Tile(tile) => tile.0,
            Node::Surface(surface) => surface.0,
        }
    }
}

impl<N> BoundedInformation<AreaBounds> for Qry<'_, N>
where
    N: NodeKey,
{
    fn bounds(&self) -> AreaBounds {
        self.graph.bounds[self.as_ref()]
    }
}

impl<N> SidedQuery for Qry<'_, N>
where
    N: NodeKey,
{
    type Side = Caret<N>;

    fn to_side(self, direction: Cardinal) -> <Self::Kinds as QueryKinds>::Query<Self::Side> {
        self.to(Caret::new(*self, direction))
    }
}

impl InteriorQuery for Qry<'_, Node> {
    fn to_surface(self) -> <<Self as Query>::Kinds as QueryKinds>::Query<Surface> {
        match *self {
            Node::Tile(tile) => self.to(tile).to_surface(),
            Node::Surface(surface) => self.to(surface),
        }
    }
}

impl<T, U> ToVariantsQuery for Qry<'_, Node<T, U>>
where
    T: Copy,
    U: Copy,
{
    type Variants =
        Node<<Self::Kinds as QueryKinds>::Query<T>, <Self::Kinds as QueryKinds>::Query<U>>;

    fn variants(self) -> Self::Variants {
        match *self {
            Node::Tile(tile) => Node::Tile(self.to(tile)),
            Node::Surface(surface) => Node::Surface(self.to(surface)),
        }
    }
}

impl<'a, K> From<Qry<'a, K>> for Qry<'a, Node>
where
    Qry<'a, K>: ToEnumQuery<Enum = Node, Kinds=Qryz<'a>>,
{
    fn from(value: Qry<'a, K>) -> Qry<'a, Node> {
        value.wrap()
    }
}

impl ToVariantsQuery for Qry<'_, Caret<Node>> {
    type Variants = Node<
        <Self::Kinds as QueryKinds>::Query<Caret<Tile>>,
        <Self::Kinds as QueryKinds>::Query<Caret<Surface>>,
    >;

    fn variants(self) -> Self::Variants {
        match self.node {
            Node::Tile(tile) => Node::Tile(self.to(Caret::new(tile, self.side))),

            Node::Surface(surface) => Node::Surface(self.to(Caret::new(surface, self.side))),
        }
    }
}

impl<'a, K> From<Qry<'a, K>> for Qry<'a, Caret<Node>>
where
    Qry<'a, K>: ToEnumQuery<Enum = Caret<Node>, Kinds=Qryz<'a>>,
{
    fn from(value: Qry<'a, K>) -> Qry<'a, Caret<Node>> {
        value.wrap()
    }
}

#[derive(Debug, Snafu)]
#[snafu(visibility(pub))]
#[snafu(display("No matching node could be found"))]
pub struct NodeNotFound;

impl KeyResolver<Uuid> for Graph
{
    type Resolved = Node;
    type Error = KeyedError<Uuid, NodeNotFound>;

    fn resolve(&self, key: Uuid) -> Result<Self::Resolved, Self::Error> {
        if !self.bounds.contains_key(&key) {
            Err(NodeNotFound).with_context(|_| KeyedSnafu { key })?
        } else {
            Ok(*self.resolve_unchecked(key))
        }
    }
}

impl<C, K, Q> KeyResolver<Node<K, Q>> for C
where
    K: Copy + Display + Debug + 'static,
    Q: Copy + Display + Debug + 'static,
    C: KeyResolver<K> + KeyResolver<Q>,
{
    type Resolved = Node<<Self as KeyResolver<K>>::Resolved, <Self as KeyResolver<Q>>::Resolved>;
    type Error = KeyedError<
        Node<K, Q>,
        EithErr<<Self as KeyResolver<K>>::Error, <Self as KeyResolver<Q>>::Error>,
    >;

    fn resolve(&self, key: Node<K, Q>) -> Result<Self::Resolved, Self::Error> {
        match key {
            Node::Tile(tile) => self.resolve(tile).map(Node::Tile).context(LeftSnafu),
            Node::Surface(surface) => self.resolve(surface).map(Node::Surface).context(RightSnafu),
        }
        .with_context(|_| KeyedSnafu { key })
    }
}
