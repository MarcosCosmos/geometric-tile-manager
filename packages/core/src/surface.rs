use crate::area::Area;
use crate::caret::Caret;
use crate::error::{
    KeyedError, KeyedSnafu, WrongKindError,
    WrongKindSnafu,
};
use crate::geometry::{EAST, WEST};
use crate::graph::Graph;
use crate::integrity::Validate;
use crate::line::Line;
use crate::links::SentinelLinks;
use crate::node::{Node, NodeKey};
use crate::query::{KeyResolver, Qryz};
use crate::query::{Qry, Query, QueryKinds, SidedQuery};
use crate::tile::Tile;
use crate::{Cardinal, QueryFactory, ToEnumQuery};
use geotm_macros::Shorthand;
use itertools::Itertools;
use serde::de::{DeserializeOwned};
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, ensure};
use std::any::TypeId;
use std::error::Error;
use std::fmt::{Debug, Display};
use uuid::Uuid;

#[derive(Copy, Clone, Default, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("%{:?}")]
#[repr(transparent)]
pub struct Surface<K = Uuid>(#[serde(bound = "K: Serialize + DeserializeOwned")] pub K);


impl<K> Surface<K> {
    pub fn side(&self, direction: Cardinal) -> Caret<Self> where K: Copy {
        Caret::new(*self, direction)
    }
}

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

impl ToEnumQuery for Qry<'_, Caret<Surface>> {
    type Enum = Caret<Node>;

    fn wrap(self) -> <Self::Kinds as QueryKinds>::Query<Self::Enum> {
        self.to(Caret::new(self.node.into(), self.side))
    }
}

pub trait SurfaceInformation {
    fn gap(&self) -> i32;
}

pub trait SentinelQuery: Query {
    /// If and only if this is a non-empty surface return the area,
    /// made up of tile corners, that encloses all of the interior tiles
    fn to_interior(self) -> Option<<Self::Kinds as QueryKinds>::Query<Line>>;
    fn to_sentinel_links(self) -> <Self::Kinds as QueryKinds>::Query<SentinelLinks>;
}

pub trait SurfaceQuery: Query {
    /// If and only if this is a non-empty surface return the area,
    /// made up of tile corners, that encloses all of the interior tiles
    fn to_interior(self) -> Option<<Self::Kinds as QueryKinds>::Query<Area>>;
}

pub trait InteriorQuery: Query {
    fn to_surface(self) -> <Self::Kinds as QueryKinds>::Query<Surface>;
}

pub trait DirectedInteriorQuery: InteriorQuery {
    
    /// Conditionally returns to the surface caret if and only if there is no are no neighbour tiles in that direction (i.e. we are at the edge of the surface) 
    fn to_sentinel(self) -> Option<<Self::Kinds as QueryKinds>::Query<Caret<Surface>>>;
}

impl SentinelQuery for Qry<'_, Caret<Surface>> {
    fn to_interior(self) -> Option<<Self::Kinds as QueryKinds>::Query<Line>> {
        let mut tiles = self.to_sentinel_links().into_iter();
        let neg = tiles.next().map(|c| c.node)?;
        Some(self.to(Line::new(
            neg,
            tiles.next_back().map(|c| c.node).unwrap_or(neg),
            self.side,
        )))
    }

    fn to_sentinel_links(self) -> <Self::Kinds as QueryKinds>::Query<SentinelLinks> {
        self.to(SentinelLinks(*self))
    }
}

impl SurfaceQuery for Qry<'_, Surface> {
    fn to_interior(self) -> Option<<Self::Kinds as QueryKinds>::Query<Area>> {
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

impl SurfaceInformation for Qry<'_, Surface> {
    fn gap(&self) -> i32 {
        self.graph.gaps[self.as_ref()]
    }
}

fn resolve(qry: Qry<Surface>) -> Result<Surface, KeyedError<Surface, WrongKindError<Tile>>>{
    (|| {
        ensure!(
                !qry.graph.containing_surfaces.contains_key(qry.as_ref()),
                WrongKindSnafu {
                    expected: TypeId::of::<Surface>(),
                    found: Tile(qry.0),
                }
            );
        Ok(*qry)
    })()
        .with_context(|_| KeyedSnafu { key: *qry })
}

impl<'a, K> From<Qry<'a, K>> for Qry<'a, Surface>
    where Qry<'a, K>: InteriorQuery<Kinds=Qryz<'a>>
{
    fn from(value: Qry<'a, K>) -> Qry<'a, Surface> {
       value.to_surface()
    }
}

impl<C, K,Q, E> KeyResolver<Surface<K>> for C
where
    K: Copy + Display + Debug + 'static,
    E: Error + 'static,
    Self: QueryFactory + KeyResolver<K,Resolved=Q,Error=E>,
    for<'a> Qry<'a, Q>: InteriorQuery,
{
    type Resolved = Surface;
    type Error = KeyedError<Surface<K>, E>;

    fn resolve(&self, key: Surface<K>) -> Result<Self::Resolved, Self::Error> {
        Ok(*self.try_to(key.0)
            .with_context(|_| KeyedSnafu { key })?
            .to_surface())
    }
}
