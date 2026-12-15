use crate::area::Area;
use crate::caret::Caret;
use crate::error::{
    KeyedError, KeyedSnafu, LeftSnafu, EitherError, RightSnafu, WrongKindError,
    WrongKindSnafu,
};
use crate::geometry::{EAST, WEST};
use crate::graph::Graph;
use crate::line::Line;
use crate::links::SentinelLinks;
use crate::node::{Node, NodeKey, NodeNotFound};
use crate::query::KeyResolver;
use crate::query::{Qry, Query, SidedQuery, StandardizableQuery, QueryFactory};
use crate::tile::Tile;
use geotm_macros::Shorthand;
use itertools::Itertools;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, ensure};
use std::any::TypeId;
use std::cmp::Ordering;
use std::fmt::{Debug, Display};
use uuid::Uuid;
use crate::{BoundedQuery, ToEnumQuery, ToVariantsQuery};

#[derive(Copy, Clone, Default, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("%{:?}")]
#[repr(transparent)]
pub struct Surface<K = Uuid>(#[serde(bound = "K: Serialize + DeserializeOwned")] pub K);

impl NodeKey for Surface {}

impl AsRef<Uuid> for Surface {
    fn as_ref(&self) -> &Uuid {
        &self.0
    }
}

impl From<Surface> for Uuid {
    fn from(value: Surface) -> Self {
        value.0
    }
}

impl From<Surface> for Node {
    fn from(value: Surface) -> Self {
        Self::Surface(value)
    }
}

impl From<Caret<Surface>> for Caret<Node> {
    fn from(value: Caret<Surface>) -> Self {
        Self::new(Node::Surface(value.node), value.side)
    }
}

impl ToEnumQuery for Qry<'_, Tile> {
    type Enum = Node;

    fn wrap(self) -> <Self::Context as QueryFactory>::Query<Self::Enum> {
        self.to((*self).into())
    }
}

impl ToEnumQuery for Qry<'_, Caret<Surface>> {
    type Enum = Caret<Node>;

    fn wrap(self) -> <Self::Context as QueryFactory>::Query<Self::Enum> {
        self.to(Caret::new(self.node.into(), self.side))
    }
}

pub trait SentinelQuery: Query {
    /// If and only if this is a non-empty surface return the area,
    /// made up of tile corners, that encloses all of the interior tiles
    fn to_interior(self) -> Option<<Self::Context as QueryFactory>::Query<Line>>;
    fn to_sentinel_links(self) -> <Self::Context as QueryFactory>::Query<SentinelLinks>;
}

pub trait SurfaceQuery: Query {
    /// If and only if this is a non-empty surface return the area,
    /// made up of tile corners, that encloses all of the interior tiles
    fn to_interior(self) -> Option<<Self::Context as QueryFactory>::Query<Area>>;
}

pub trait InteriorQuery: Query {
    fn to_surface(self) -> <Self::Context as QueryFactory>::Query<Surface>;
}

impl SentinelQuery for Qry<'_, Caret<Surface>> {
    fn to_interior(self) -> Option<<Self::Context as QueryFactory>::Query<Line>> {
        let mut tiles = self.to_sentinel_links().into_iter();
        let neg = tiles.next().map(|c| c.node)?;
        Some(self.to(Line::new(
            neg,
            tiles.next_back().map(|c| c.node).unwrap_or(neg),
            self.side,
        )))
    }

    fn to_sentinel_links(self) -> <Self::Context as QueryFactory>::Query<SentinelLinks> {
        self.to(SentinelLinks(*self))
    }
}

impl SurfaceQuery for Qry<'_, Surface> {
    fn to_interior(self) -> Option<<Self::Context as QueryFactory>::Query<Area>> {
        println!(
            "west: {:#?}",
            self.to_side(WEST)
                .to_sentinel_links()
                .into_iter()
                .collect_vec()
        );
        let mut west = self.to_side(WEST).to_sentinel_links().into_iter();
        let north_west = west.next()?.node;
        let south_west = west.next_back().map(|n| n.node).unwrap_or(north_west);
        let mut east = self.to_side(EAST).to_sentinel_links().into_iter();
        println!(
            "east: {:#?}",
            self.to_side(EAST)
                .to_sentinel_links()
                .into_iter()
                .collect_vec()
        );
        let north_east = east.next()?.node;
        let south_east = east.next_back().map(|n| n.node).unwrap_or(north_east);
        Some(self.to(Area {
            north_west,
            north_east,
            south_west,
            south_east,
        }))
    }
}

impl StandardizableQuery for Qry<'_, Surface> {
    type Error = KeyedError<Surface, WrongKindError<Tile>>;
    fn to_validated(self) -> Result<Self, Self::Error> {
        (|| {
            ensure!(
                !self.graph.containing_surfaces.contains_key(self.as_ref()),
                WrongKindSnafu {
                    expected: TypeId::of::<Surface>(),
                    found: Tile(self.0),
                }
            );
            Ok(self)
        })()
        .with_context(|_| KeyedSnafu { key: *self })
    }
}

impl Ord for Qry<'_, Caret<Surface>> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.bounds().axis_bounds.cmp(&other.bounds().axis_bounds)
    }
}

impl<'a, K> From<Qry<'a, K>> for Qry<'a, Surface>
    where Qry<'a, K>: InteriorQuery<Context=&'a Graph>
{
    fn from(value: Qry<'a, K>) -> Qry<'a, Surface> {
       value.to_surface()
    }
}

impl<C, K> KeyResolver<Surface<K>> for C
where
    K: Copy + Display + Debug + 'static,
    Self: KeyResolver<K>,
    for<'a> &'a Self: QueryFactory<Query<<Self as KeyResolver<K>>::Resolved>:InteriorQuery,Query<Surface>:SurfaceQuery>
{
    type Resolved = Surface;
    type Error = KeyedError<Surface<K>, <Self as KeyResolver<K>>::Error>;

    fn resolve(&self, key: Surface<K>) -> Result<Self::Resolved, Self::Error> {
        Ok(*self.try_to(key.0)
            .with_context(|_| KeyedSnafu { key })?
            .to_surface())
    }
}
