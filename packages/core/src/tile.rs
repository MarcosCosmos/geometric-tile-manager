use crate::area::Area;
use crate::caret::Caret;
use crate::error::{
    KeyedError, KeyedSnafu, LeftSnafu, EitherError, RightSnafu, WrongKindError,
    WrongKindSnafu,
};
use crate::line::Line;
use crate::node::{Node, NodeKey};
use crate::prelude::GroupableQuery;
use crate::query::KeyResolver;
use crate::query::{Qry, Query, QueryFactory, StandardizableQuery};
use crate::surface::{InteriorQuery, Surface};
use crate::wrap::ToEnumQuery;
use crate::{BoundedQuery, CaretQuery, ToVariantsQuery};
use geotm_macros::Shorthand;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, ensure};
use std::any::TypeId;
use std::cmp::Ordering;
use std::error::Error;
use std::fmt::{Debug, Display};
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

    fn wrap(self) -> <Self::Context as QueryFactory>::Query<Node> {
        self.to((*self).into())
    }
}

impl ToEnumQuery for Qry<'_, Caret<Tile>> {
    type Enum = Caret<Node>;

    fn wrap(self) -> <Self::Context as QueryFactory>::Query<Caret<Node>> {
        self.to(Caret::new(self.node.into(), self.side))
    }
}

impl InteriorQuery for Qry<'_, Tile> {
    fn to_surface(self) -> <<Self as Query>::Context as QueryFactory>::Query<Surface> {
        self.to(Surface(self.graph.containing_surfaces[&self.0]))
    }
}

impl InteriorQuery for Qry<'_, Caret<Tile>> {
    fn to_surface(self) -> <<Self as Query>::Context as QueryFactory>::Query<Surface> {
        self.to_node().to_surface()
    }
}

impl GroupableQuery for Qry<'_, Tile> {
    type Group = Area;
    fn to_group(self) -> <Self::Context as QueryFactory>::Query<<Self as GroupableQuery>::Group> {
        self.to(Area::new(*self, *self, *self, *self))
    }
}

impl GroupableQuery for Qry<'_, Caret<Tile>> {
    type Group = Line;
    fn to_group(self) -> <Self::Context as QueryFactory>::Query<Self::Group> {
        self.to(Line::new(self.node, self.node, self.side))
    }
}

impl StandardizableQuery for Qry<'_, Tile> {
    type Error = KeyedError<Tile, WrongKindError<Surface>>;

    fn to_validated(self) -> Result<Self, Self::Error> {
        (|| {
            ensure!(
                self.graph.containing_surfaces.contains_key(self.as_ref()),
                WrongKindSnafu {
                    expected: TypeId::of::<Tile>(),
                    found: Surface(self.0),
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

impl<'a, K, Z> TryFrom<Qry<'a, K>> for Qry<'a, Tile>
where
    Z: Copy + Display + Debug + 'static,
    Qry<'a, K>: ToVariantsQuery<Variants = Node<Qry<'a, Tile>, Qry<'a, Z>>>,
{
    type Error = WrongKindError<Z>;

    fn try_from(value: Qry<'a, K>) -> Result<Qry<'a, Tile>, Self::Error> {
        match value.variants() {
            Node::Tile(tile) => Ok(tile),
            Node::Surface(other) => WrongKindSnafu {
                expected: TypeId::of::<Tile>(),
                found: *other,
            }
            .fail(),
        }
    }
}

impl<C, K, E, F> KeyResolver<Tile<K>> for C
where
    K: Copy + Display + Debug + 'static,
    E: Error + 'static,
    F: Error + 'static,
    Self: KeyResolver<K,Error=E>,
    for<'a> &'a Self: QueryFactory<
        Query<<Self as KeyResolver<K>>::Resolved>: TryInto<
            <&'a Self as QueryFactory>::Query<Tile>,
            Error = F,
        >,
        Query<Tile>:StandardizableQuery
    >,
{
    type Resolved = Tile;
    type Error = KeyedError<Tile<K>, EitherError<E, F>>;

    fn resolve(&self, key: Tile<K>) -> Result<Self::Resolved, Self::Error> {
        let qry = (|| {
            self.try_to(key.0)
                .context(LeftSnafu)?
                .try_into()
                .context(RightSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })?;
        Ok(*qry)
    }
}
