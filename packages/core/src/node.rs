use crate::caret::Caret;
use crate::error::{
    KeyedError, KeyedSnafu, LeftSnafu, EitherError, RightSnafu, WrongKindError,
    WrongKindSnafu,
};
use crate::geometry::AreaBounds;
use crate::geometry::Cardinal;
use crate::graph::Graph;
use crate::query::KeyResolver;
use crate::query::{BoundedQuery, Qry, Query, SidedQuery, QueryFactory};
use crate::surface::{InteriorQuery, Surface};
use crate::tile::Tile;
use crate::wrap::ToEnumQuery;
use crate::{CaretQuery, StandardizableQuery, ToVariantsQuery};
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, Snafu};
use std::any::TypeId;
use std::error::Error;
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

impl<N> BoundedQuery<AreaBounds> for Qry<'_, N>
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

    fn to_side(
        self,
        side: Cardinal,
    ) -> <Self::Context as QueryFactory>::Query<Self::Side> {
        self.to(Caret::new(*self, side))
    }
}

impl InteriorQuery for Qry<'_, Node> {
    fn to_surface(self) -> <<Self as Query>::Context as QueryFactory>::Query<Surface> {
        match *self {
            Node::Tile(tile) => self.to(tile).to_surface(),
            Node::Surface(surface) => self.to(surface),
        }
    }
}

impl InteriorQuery for Qry<'_, Caret<Node>> {
    fn to_surface(self) -> <<Self as Query>::Context as QueryFactory>::Query<Surface> {
        self.to_node().to_surface()
    }
}

impl<T, U> ToVariantsQuery for Qry<'_, Node<T, U>>
where
    T: Copy,
    U: Copy,
{
    type Variants = Node<
        <Self::Context as QueryFactory>::Query<T>,
        <Self::Context as QueryFactory>::Query<U>,
    >;

    fn variants(self) -> Self::Variants {
        match *self {
            Node::Tile(tile) => Node::Tile(self.to(tile)),
            Node::Surface(surface) => Node::Surface(self.to(surface)),
        }
    }
}

impl<'a, K> From<Qry<'a, K>> for Qry<'a, Node>
where Qry<'a, K>: ToEnumQuery<Enum=Node, Context=&'a Graph>
{
    fn from(value: Qry<'a, K>) -> Qry<'a, Node> {
        value.wrap()
    }
}

impl ToVariantsQuery for Qry<'_, Caret<Node>> {
    type Variants = Node<
        <Self::Context as QueryFactory>::Query<Caret<Tile>>,
        <Self::Context as QueryFactory>::Query<Caret<Surface>>,
    >;

    fn variants(self) -> Self::Variants {
        match self.node {
            Node::Tile(tile) => Node::Tile(self.to(Caret::new(tile, self.side))),

            Node::Surface(surface) => Node::Surface(self.to(Caret::new(surface, self.side))),
        }
    }
}

impl<'a, K> From<Qry<'a, K>> for Qry<'a, Caret<Node>>
where Qry<'a, K>: ToEnumQuery<Enum=Caret<Node>, Context=&'a Graph>
{
    fn from(value: Qry<'a, K>) -> Qry<'a, Caret<Node>> {
        value.wrap()
    }
}

#[derive(Debug, Snafu)]
#[snafu(visibility(pub))]
#[snafu(display("No matching node could be found"))]
pub struct NodeNotFound;

impl ToEnumQuery for Qry<'_, Uuid> {
    type Enum = Node;
    fn wrap(self) -> <Self::Context as QueryFactory>::Query<Self::Enum> {
        match self.variants() {
            Node::Tile(tile) => self.to((*tile).into()),
            Node::Surface(surface) => self.to((*surface).into()),
        }
    }
}

impl<'a> ToVariantsQuery for Qry<'a, Uuid> {
    type Variants = Node<Qry<'a, Tile>, Qry<'a, Surface>>;
    fn variants(self) -> Self::Variants {
        if self.graph.containing_surfaces.contains_key(self.deref()) {
            Node::Tile(self.to(Tile(*self)))
        } else {
            Node::Surface(self.to(Surface(*self)))
        }
    }
}

impl StandardizableQuery for Qry<'_, Uuid> {
    type Error = KeyedError<Uuid, NodeNotFound>;

    fn to_validated(self) -> Result<Self, Self::Error> {
        if !self.graph().bounds.contains_key(&self) {
            Err(NodeNotFound).with_context(|_| KeyedSnafu { key: *self })?
        } else {
            Ok(self)
        }
    }
}

impl KeyResolver<Uuid> for Graph {
    type Resolved = Node;
    type Error = <Qry<'static, Uuid> as StandardizableQuery>::Error;

    fn resolve(&self, key: Uuid) -> Result<Self::Resolved, Self::Error> {
        Ok(*self.to(key).to_validated()?.wrap())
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
        EitherError<<Self as KeyResolver<K>>::Error, <Self as KeyResolver<Q>>::Error>,
    >;

    fn resolve(&self, key: Node<K, Q>) -> Result<Self::Resolved, Self::Error> {
        match key {
            Node::Tile(tile) => self.resolve(tile).map(Node::Tile).context(LeftSnafu),
            Node::Surface(surface) => self
                .resolve(surface)
                .map(Node::Surface)
                .context(RightSnafu),
        }
        .with_context(|_| KeyedSnafu { key })
    }
}