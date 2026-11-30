use crate::area::Area;
use crate::context::QueryContext;
use crate::error::{KeyedError, KeyedSnafu, QueryError, WrongKindError, WrongKindSnafu};
use crate::geometry::{EAST, WEST};
use crate::graph::Graph;
use crate::key::QueryKey;
use crate::links::SentinelLinks;
use crate::node::{CanonNode, Node, NodeQuery};
use crate::query::{ElementInformation, ElementKind, GraphQuery, Query, Standardisation};
use crate::tile::Tile;
use geotm_macros::{Encode, QueryKey};
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, ensure};
use std::fmt::Debug;
use std::fmt::Display;
use std::fmt::Formatter;
use std::ops::Deref;
use uuid::Uuid;
use crate::caret::{Caret, CaretQuery};
use crate::line::Line;

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, QueryKey, Encode)]
#[encode("%{}")]
pub struct Surface<K = Uuid>(#[serde(bound(deserialize = "K: QueryKey"))] pub K)
where
    K: QueryKey;

impl CanonNode for Surface {}

impl AsRef<Uuid> for Surface {
    fn as_ref(&self) -> &Uuid {
        &self.0
    }
}

impl From<Surface> for Uuid {
    fn from(value: Surface) -> Self {
        Self::from(value.0)
    }
}

impl From<Uuid> for Surface {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl<'a> From<Query<'a, Node>> for Query<'a, Surface> {
    fn from(value: Query<'a, Node>) -> Self {
        value.to(Surface(value.0)).to_normalized()
    }
}

impl<'a> From<Query<'a, Tile>> for Query<'a, Surface> {
    fn from(value: Query<'a, Tile>) -> Self {
        value.to(Surface(value.0)).to_normalized()
    }
}

impl<'a, N> From<Query<'a, Caret<N>>> for Query<'a, Surface> where N: CanonNode  {
    fn from(value: Query<'a, Caret<N>>) -> Self {
        value.to(Surface(value.node.into())).to_normalized()
    }
}

pub trait SentinelQuery<'a>: CaretQuery<'a, Surface> + Deref<Target = Caret<Surface>> {
    /// If and only if this is a non-empty surface return the area,
    /// made up of tile corners, that encloses all of the interior tiles
    fn to_interior(self) -> Option<Query<'a, Line>>;
}

pub trait SurfaceQuery<'a>: NodeQuery<'a, Surface> + Deref<Target = Surface> {
    /// If and only if this is a non-empty surface return the area,
    /// made up of tile corners, that encloses all of the interior tiles
    fn to_interior(self) -> Option<Query<'a, Area>>;
}

impl <'a> SentinelQuery<'a> for Query<'a, Caret<Surface>> {
    fn to_interior(self) -> Option<Query<'a, Line>> {
        let mut tiles = Query::<SentinelLinks>::from(self).into_iter();
        let neg = *tiles.next()?;
        Some(self.to(Line::new(neg, tiles.next_back().map(|n| *n).unwrap_or(neg), self.side)))
    }
}

impl <'a> SurfaceQuery<'a> for Query<'a, Surface> {
    fn to_interior(self) -> Option<Query<'a, Area>> {
        let mut west = Query::<SentinelLinks>::from(self.to_side(WEST)).into_iter();
        let north_west = *west.next()?;
        let south_west = west.next_back().map(|n| *n).unwrap_or(north_west);
        let mut east = Query::<SentinelLinks>::from(self.to_side(EAST)).into_iter();
        let north_east = *east.next()?;
        let south_east = east.next_back().map(|n| *n).unwrap_or(north_east);
        Some(self.to(Area {
            north_west,
            north_east,
            south_west,
            south_east,
        }))
    }
}



impl Standardisation for Query<'_, Surface> {
    type Error = WrongKindError;

    fn to_normalized(mut self) -> Self {
        self.0 = self
                .context
                .containing_surfaces
                .get(&self.0)
                .copied()
                .unwrap_or(self.0);
        self
    }

    fn to_validated(self) -> Result<Self, Self::Error> {
        let found = self.kind();
        ensure!(
            found == ElementKind::Surface,
            WrongKindSnafu {
                expected: ElementKind::Tile,
                found
            }
        );
        Ok(self)
    }
}

impl QueryContext<Surface> for Graph
{
    type OutKey = Surface;
    type ErrorDetail = QueryError<<Self as QueryContext<Node>>::OutKey, <Self as QueryContext<Node>>::ErrorDetail, WrongKindError>;

    fn resolve(&self, key: Surface) -> Result<Query<'_, Self::OutKey>, KeyedError<Surface, Self::ErrorDetail>> {
        (|| {
            Ok(Query::<Surface>::from(self.resolve(Node::from(key))?).to_validated()?)
        })()
            .with_context(|_| KeyedSnafu { key })
    }
}
