use crate::area::Area;
use crate::context::QueryContext;
use crate::error::{KeyedError, KeyedSnafu, QueryError, WrongKindError, WrongKindSnafu};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{NORTH_EAST, NORTH_WEST, SOUTH_EAST, SOUTH_WEST};
use crate::graph::Graph;
use crate::key::QueryKey;
use crate::line::Line;
use crate::node::{CanonNode, Node, TooManyNodesError, TooManyNodesSnafu};
use crate::query::{ElementInformation, ElementKind, Qry, Standardisation, ToQuery};
use geotm_macros::{Encode, QueryKey};
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, ensure};
use std::fmt::Debug;
use std::fmt::Display;
use std::fmt::Formatter;
use uuid::Uuid;

#[derive(Copy, Clone, Default, Eq, PartialEq, Serialize, Deserialize, QueryKey, Encode)]
#[encode("#{}")]
#[repr(transparent)]
pub struct Tile<Id = Uuid>(#[serde(bound(deserialize = "Id: QueryKey"))] pub Id)
where
    Id: QueryKey;

impl CanonNode for Tile {}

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

impl From<Uuid> for Tile {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl<'a> TryFrom<Qry<'a, Node>> for Qry<'a, Tile> {
    type Error = WrongKindError;
    fn try_from(value: Qry<'a, Node>) -> Result<Self, Self::Error> {
        value.to(Tile(*value.as_ref())).to_validated()
    }
}

impl TryFrom<Line> for Tile {
    type Error = TooManyNodesError<Line>;

    fn try_from(value: Line) -> Result<Self, Self::Error> {
        ensure!(
            value[Negative] == value[Positive],
            TooManyNodesSnafu { key: value }
        );
        Ok(Self(*value[Negative].as_ref()))
    }
}

impl TryFrom<Area> for Tile {
    type Error = TooManyNodesError<Area>;

    fn try_from(value: Area) -> Result<Self, Self::Error> {
        ensure!(
            value[NORTH_WEST] == value[NORTH_EAST]
                && value[NORTH_WEST] == value[SOUTH_EAST]
                && value[NORTH_WEST] == value[SOUTH_WEST],
            TooManyNodesSnafu { key: value }
        );
        Ok(Self(*value[NORTH_WEST].as_ref()))
    }
}

impl Standardisation for Qry<'_, Tile> {
    type Error = WrongKindError;

    fn to_validated(self) -> Result<Self, Self::Error> {
        let found = self.kind();
        ensure!(
            found == ElementKind::Tile,
            WrongKindSnafu {
                expected: ElementKind::Tile,
                found
            }
        );
        Ok(self)
    }
}

impl QueryContext<Tile> for Graph {
    type OutKey = Tile;
    type ErrorDetail = QueryError<
        <Self as QueryContext<Node>>::OutKey,
        <Self as QueryContext<Node>>::ErrorDetail,
        WrongKindError,
    >;

    fn resolve(
        &self,
        key: Tile,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Tile, Self::ErrorDetail>> {
        (|| {
            Ok(self
                .to(Tile(self.resolve(Node::from(key))?.0))
                .to_normalized()
                .to_validated()?)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}
