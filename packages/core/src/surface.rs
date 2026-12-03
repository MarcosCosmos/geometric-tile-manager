use crate::area::Area;
use crate::caret::{Caret, CaretQuery};
use crate::context::QueryContext;
use crate::error::{KeyedError, KeyedSnafu, QueryError, WrongKindError, WrongKindSnafu};
use crate::geometry::{AreaBounds, EAST, NORTH_WEST, WEST};
use crate::graph::Graph;
use crate::key::QueryKey;
use crate::line::Line;
use crate::links::SentinelLinks;
use crate::node::{CanonNode, Node, NodeQuery};
use crate::query::{ElementInformation, ElementKind, Qry, Standardisation, ToQuery};
use crate::tile::Tile;
use geotm_macros::{Encode, QueryKey};
use itertools::Itertools;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, ensure};
use std::fmt::Debug;
use std::fmt::Display;
use std::fmt::Formatter;
use std::ops::Deref;
use uuid::Uuid;

#[derive(Copy, Clone, Default, Eq, PartialEq, Serialize, Deserialize, QueryKey, Encode)]
#[encode("%{}")]
#[repr(transparent)]
pub struct Surface<K = Uuid>(#[serde(bound(deserialize = "K: QueryKey"))] pub K)
where
    K: QueryKey;

#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, QueryKey)]
pub struct SurfaceGeometry {
    pub gap: i32,
    pub bounds: AreaBounds,
}

impl SurfaceGeometry {
    pub fn new(gap: i32, bounds: AreaBounds) -> Self {
        Self { gap, bounds }
    }
}

impl Display for SurfaceGeometry {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Debug::fmt(self, f)
    }
}

impl CanonNode for Surface {}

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

impl From<Uuid> for Surface {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl<'a> From<Qry<'a, Node>> for Qry<'a, Surface> {
    fn from(value: Qry<'a, Node>) -> Self {
        value.to(Surface(value.0)).to_normalized()
    }
}

impl<'a> From<Qry<'a, Tile>> for Qry<'a, Surface> {
    fn from(value: Qry<'a, Tile>) -> Self {
        value.to(Surface(value.0)).to_normalized()
    }
}

impl<'a, N> From<Qry<'a, Caret<N>>> for Qry<'a, Surface>
where
    N: CanonNode,
{
    fn from(value: Qry<'a, Caret<N>>) -> Self {
        value.to(Surface(value.node.into())).to_normalized()
    }
}

impl<'a> From<Qry<'a, Area>> for Qry<'a, Surface> {
    fn from(value: Qry<'a, Area>) -> Self {
        value.to(Surface(value[NORTH_WEST].0)).to_normalized()
    }
}

pub trait SentinelQuery: CaretQuery<Surface> + Deref<Target = Caret<Surface>> {
    /// If and only if this is a non-empty surface return the area,
    /// made up of tile corners, that encloses all of the interior tiles
    fn to_interior(self) -> Option<Self::Query<Line>>;
}

pub trait SurfaceQuery: NodeQuery<Surface> + Deref<Target = Surface> {
    /// If and only if this is a non-empty surface return the area,
    /// made up of tile corners, that encloses all of the interior tiles
    fn to_interior(self) -> Option<Self::Query<Area>>;
}

impl SentinelQuery for Qry<'_, Caret<Surface>> {
    fn to_interior(self) -> Option<Self::Query<Line>> {
        let mut tiles = Qry::<SentinelLinks>::from(self).into_iter();
        let neg = *tiles.next()?;
        Some(self.to(Line::new(
            neg,
            tiles.next_back().map(|n| *n).unwrap_or(neg),
            self.side,
        )))
    }
}

impl SurfaceQuery for Qry<'_, Surface> {
    fn to_interior(self) -> Option<Self::Query<Area>> {
        println!(
            "west: {:#?}",
            Qry::<SentinelLinks>::from(self.to_side(WEST))
                .into_iter()
                .collect_vec()
        );
        let mut west = Qry::<SentinelLinks>::from(self.to_side(WEST)).into_iter();
        let north_west = *west.next()?;
        let south_west = west.next_back().map(|n| *n).unwrap_or(north_west);
        let mut east = Qry::<SentinelLinks>::from(self.to_side(EAST)).into_iter();
        println!(
            "east: {:#?}",
            Qry::<SentinelLinks>::from(self.to_side(EAST))
                .into_iter()
                .collect_vec()
        );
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

impl Standardisation for Qry<'_, Surface> {
    type Error = WrongKindError;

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

impl QueryContext<Surface> for Graph {
    type OutKey = Surface;
    type ErrorDetail = QueryError<
        <Self as QueryContext<Node>>::OutKey,
        <Self as QueryContext<Node>>::ErrorDetail,
        WrongKindError,
    >;

    fn resolve(
        &self,
        key: Surface,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Surface, Self::ErrorDetail>> {
        (|| Ok(Qry::<Surface>::from(self.resolve(Node::from(key))?).to_validated()?))()
            .with_context(|_| KeyedSnafu { key })
    }
}
