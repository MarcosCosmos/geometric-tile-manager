use crate::area::Area;
use crate::caret::Caret;
use crate::error::{
    KeyedError, KeyedSnafu, LookupSnafu, QueryError, ValidationSnafu, WrongKindError,
    WrongKindSnafu,
};
use crate::geometry::{EAST, WEST};
use crate::graph::Graph;
use crate::line::Line;
use crate::links::SentinelLinks;
use crate::node::{Node, NodeKey, NodeNotFound};
use crate::query::KeyResolver;
use crate::query::{Qry, Query, SidedQuery, StandardizableQuery, UncheckedQueryFactory};
use crate::tile::Tile;
use crate::{BoundedQuery, ToEnumQuery};
use geotm_macros::Shorthand;
use itertools::Itertools;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, ensure};
use std::any::TypeId;
use std::cmp::Ordering;
use uuid::Uuid;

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

    fn wrap(self) -> <Self::Context as UncheckedQueryFactory>::Query<Self::Enum> {
        self.to((*self).into())
    }
}

impl ToEnumQuery for Qry<'_, Caret<Surface>> {
    type Enum = Caret<Node>;

    fn wrap(self) -> <Self::Context as UncheckedQueryFactory>::Query<Self::Enum> {
        self.to(Caret::new(self.node.into(), self.side))
    }
}

pub trait SentinelQuery: Query {
    /// If and only if this is a non-empty surface return the area,
    /// made up of tile corners, that encloses all of the interior tiles
    fn to_interior(self) -> Option<<Self::Context as UncheckedQueryFactory>::Query<Line>>;
    fn to_sentinel_links(self) -> <Self::Context as UncheckedQueryFactory>::Query<SentinelLinks>;
}

pub trait SurfaceQuery: Query {
    /// If and only if this is a non-empty surface return the area,
    /// made up of tile corners, that encloses all of the interior tiles
    fn to_interior(self) -> Option<<Self::Context as UncheckedQueryFactory>::Query<Area>>;
}

pub trait InteriorQuery: Query {
    fn to_surface(self) -> <Self::Context as UncheckedQueryFactory>::Query<Surface>;
}

impl SentinelQuery for Qry<'_, Caret<Surface>> {
    fn to_interior(self) -> Option<<Self::Context as UncheckedQueryFactory>::Query<Line>> {
        let mut tiles = self.to_sentinel_links().into_iter();
        let neg = tiles.next().map(|c| c.node)?;
        Some(self.to(Line::new(
            neg,
            tiles.next_back().map(|c| c.node).unwrap_or(neg),
            self.side,
        )))
    }

    fn to_sentinel_links(self) -> <Self::Context as UncheckedQueryFactory>::Query<SentinelLinks> {
        self.to(SentinelLinks(*self))
    }
}

impl SurfaceQuery for Qry<'_, Surface> {
    fn to_interior(self) -> Option<<Self::Context as UncheckedQueryFactory>::Query<Area>> {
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
    type Error = KeyedError<Surface, WrongKindError>;

    fn to_normalized(mut self) -> Self {
        self.0 = self
            .graph
            .containing_surfaces
            .get(&self.0)
            .copied()
            .unwrap_or(self.0);
        self
    }

    fn to_validated(self) -> Result<Self, Self::Error> {
        (|| {
            ensure!(
                !self.graph.containing_surfaces.contains_key(self.as_ref()),
                WrongKindSnafu {
                    expected: TypeId::of::<Surface>(),
                    found: TypeId::of::<Tile>(),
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

impl KeyResolver<Surface> for Graph {
    type Resolved = Surface;
    type Error = KeyedError<
        Surface,
        QueryError<NodeNotFound, <Qry<'static, Surface> as StandardizableQuery>::Error>,
    >;

    fn resolve(&self, key: Surface) -> Result<Self::Resolved, Self::Error> {
        (|| {
            if !self.bounds.contains_key(key.as_ref()) {
                Err(NodeNotFound).context(LookupSnafu)
            } else {
                Ok(*self
                    .to(key)
                    .to_normalized()
                    .to_validated()
                    .context(ValidationSnafu)?)
            }
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}
