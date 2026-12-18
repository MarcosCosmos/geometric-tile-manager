use crate::area::Area;
use crate::caret::Caret;
use crate::error::{
    EithErr,
    KeyedError, KeyedSnafu, LeftSnafu, RightSnafu, WrongKindError,
    WrongKindSnafu,
};
use crate::integrity::Validate;
use crate::line::Line;
use crate::node::{Node, NodeKey};
use crate::prelude::GroupableQuery;
use crate::query::KeyResolver;
use crate::query::{Qry, Query, QueryKinds};
use crate::surface::{InteriorQuery, Surface};
use crate::wrap::ToEnumQuery;
use crate::{Cardinal, QueryFactory, ToVariantsQuery};
use geotm_macros::Shorthand;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, ensure};
use std::any::TypeId;
use std::error::Error;
use std::fmt::{Debug, Display};
use uuid::Uuid;

#[derive(Copy, Clone, Default, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("#{:?}")]
#[repr(transparent)]
pub struct Tile<K = Uuid>(#[serde(bound = "K: Serialize + DeserializeOwned")] pub K);

impl<K> Tile<K> {
    pub fn side(&self, direction: Cardinal) -> Caret<Self> where K: Copy {
        Caret::new(*self, direction)
    }
}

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

    fn wrap(self) -> <Self::Kinds as QueryKinds>::Query<Node> {
        self.to((*self).into())
    }
}

impl ToEnumQuery for Qry<'_, Caret<Tile>> {
    type Enum = Caret<Node>;

    fn wrap(self) -> <Self::Kinds as QueryKinds>::Query<Caret<Node>> {
        self.to(Caret::new(self.node.into(), self.side))
    }
}

impl InteriorQuery for Qry<'_, Tile> {
    fn to_surface(self) -> <<Self as Query>::Kinds as QueryKinds>::Query<Surface> {
        self.to(Surface(self.graph.containing_surfaces[&self.0]))
    }
}

impl GroupableQuery for Qry<'_, Tile> {
    type Group = Area;
    fn to_group(self) -> <Self::Kinds as QueryKinds>::Query<<Self as GroupableQuery>::Group> {
        self.to(Area::new(*self, *self, *self, *self))
    }
}

impl GroupableQuery for Qry<'_, Caret<Tile>> {
    type Group = Line;
    fn to_group(self) -> <Self::Kinds as QueryKinds>::Query<Self::Group> {
        self.to(Line::new(self.node, self.node, self.side))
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

impl ToEnumQuery for Qry<'_, Tile> {
    type Enum = Node;

    fn wrap(self) -> <Self::Kinds as QueryKinds>::Query<Self::Enum> {
        self.to((*self).into())
    }
}

fn resolve(qry: Qry<Tile>) -> Result<Tile, KeyedError<Tile, WrongKindError<Surface>>> {
    (|| {
        ensure!(
                qry.graph.containing_surfaces.contains_key(qry.as_ref()),
                WrongKindSnafu {
                    expected: TypeId::of::<Tile>(),
                    found: Surface(qry.0),
                }
            );
        Ok(*qry)
    })()
        .with_context(|_| KeyedSnafu { key: *qry })
}

impl<C, K, Q, E, F> KeyResolver<Tile<K>> for C
where
    K: Copy + Display + Debug + 'static,
    Q: Copy,
    E: Error + 'static,
    F: Error + 'static,
    Self: KeyResolver<K,Resolved=Q,Error=E> + QueryFactory,
    for<'a> Qry<'a, Q>: TryInto<Qry<'a, Tile>, Error = F>,
{
    type Resolved = Tile;
    type Error = KeyedError<Tile<K>, EithErr<E, F>>;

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