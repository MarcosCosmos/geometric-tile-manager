use crate::area::Area;
use crate::caret::Caret;
use crate::error::{
    KeyedError, KeyedSnafu, LookupSnafu, QueryError, ValidationSnafu, WrongKindError,
    WrongKindSnafu,
};
use crate::graph::Graph;
use crate::line::Line;
use crate::node::{Node, NodeKey, NodeNotFound};
use crate::prelude::GroupableQuery;
use crate::query::KeyResolver;
use crate::query::{Qry, Query, StandardizableQuery, UncheckedQueryFactory};
use crate::surface::{InteriorQuery, Surface};
use crate::wrap::ToEnumQuery;
use crate::{BoundedQuery, CaretQuery};
use geotm_macros::Shorthand;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, ensure};
use std::any::TypeId;
use std::cmp::Ordering;
use uuid::Uuid;

#[derive(Copy, Clone, Default, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("#{:?}")]
#[repr(transparent)]
pub struct Tile<K = Uuid>(#[serde(bound = "K: Serialize + DeserializeOwned")] pub K);

impl NodeKey for Tile {}

impl AsRef<Uuid> for Tile {
    fn as_ref(&self) -> &Uuid {
        &self.0
    }
}

impl From<Tile> for Uuid {
    fn from(value: Tile) -> Self {
        value.0
    }
}

impl From<Tile> for Node {
    fn from(value: Tile) -> Self {
        Self::Tile(value)
    }
}

impl From<Caret<Tile>> for Caret<Node> {
    fn from(value: Caret<Tile>) -> Self {
        Self::new(Node::Tile(value.node), value.side)
    }
}

impl ToEnumQuery for Qry<'_, Surface> {
    type Enum = Node;

    fn wrap(self) -> <Self::Context as UncheckedQueryFactory>::Query<Node> {
        self.to((*self).into())
    }
}

impl ToEnumQuery for Qry<'_, Caret<Tile>> {
    type Enum = Caret<Node>;

    fn wrap(self) -> <Self::Context as UncheckedQueryFactory>::Query<Caret<Node>> {
        self.to(Caret::new(self.node.into(), self.side))
    }
}

impl InteriorQuery for Qry<'_, Tile> {
    fn to_surface(self) -> <Self::Context as UncheckedQueryFactory>::Query<Surface> {
        self.to(Surface(self.0)).to_normalized()
    }
}

impl InteriorQuery for Qry<'_, Caret<Tile>> {
    fn to_surface(self) -> <Self::Context as UncheckedQueryFactory>::Query<Surface> {
        self.to_node().to_surface()
    }
}

impl GroupableQuery for Qry<'_, Tile> {
    type Group = Area;
    fn to_group(
        self,
    ) -> <Self::Context as UncheckedQueryFactory>::Query<<Self as GroupableQuery>::Group> {
        self.to(Area::new(*self, *self, *self, *self))
    }
}

impl GroupableQuery for Qry<'_, Caret<Tile>> {
    type Group = Line;
    fn to_group(self) -> <Self::Context as UncheckedQueryFactory>::Query<Self::Group> {
        self.to(Line::new(self.node, self.node, self.side))
    }
}

impl StandardizableQuery for Qry<'_, Tile> {
    type Error = KeyedError<Tile, WrongKindError>;

    fn to_validated(self) -> Result<Self, Self::Error> {
        (|| {
            ensure!(
                self.graph.containing_surfaces.contains_key(self.as_ref()),
                WrongKindSnafu {
                    expected: TypeId::of::<Tile>(),
                    found: TypeId::of::<Surface>(),
                }
            );
            Ok(self)
        })()
        .with_context(|_| KeyedSnafu { key: *self })
    }
}

impl Ord for Qry<'_, Caret<Tile>> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.bounds().axis_bounds.cmp(&other.bounds().axis_bounds)
    }
}

impl KeyResolver<Tile> for Graph {
    type Resolved = Tile;
    type Error = QueryError<
        KeyedError<Tile, NodeNotFound>,
        <Qry<'static, Tile> as StandardizableQuery>::Error,
    >;

    fn resolve(&self, key: Tile) -> Result<Self::Resolved, Self::Error> {
        if !self.bounds.contains_key(key.as_ref()) {
            Err(NodeNotFound)
                .with_context(|_| KeyedSnafu { key })
                .context(LookupSnafu)
        } else {
            Ok(*self.to(key).to_validated().context(ValidationSnafu)?)
        }
    }
}
