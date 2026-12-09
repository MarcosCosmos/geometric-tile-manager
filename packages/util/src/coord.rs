use crate::manager::TileManager;
use geotm_core::error::{KeyedError, KeyedSnafu};
use geotm_core::geometry::Axis::{Horizontal, Vertical};
use geotm_core::geometry::{AreaBounds, Axis, EAST, NORTH, SOUTH, WEST};
use geotm_core::node::{Node, NodeNotFound};
use geotm_core::query::{BoundedQuery, Qry, Query, SidedQuery, TryToQuery};
use geotm_core::{Graph, InteriorQuery, LineBounds, Surface, Tile, ToQuery, ToVariantsQuery};
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::cmp::Ordering;
use std::fmt::{Display, Formatter};
use std::ops::{Index, IndexMut};

#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct Coord {
    pub x: i32,
    pub y: i32,
}

impl Display for Coord {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "<{},{}>", self.x, self.y)
    }
}

impl Index<Axis> for Coord {
    type Output = i32;

    fn index(&self, index: Axis) -> &Self::Output {
        match index {
            Horizontal => &self.x,
            Vertical => &self.y,
        }
    }
}

impl IndexMut<Axis> for Coord {
    fn index_mut(&mut self, index: Axis) -> &mut Self::Output {
        match index {
            Horizontal => &mut self.x,
            Vertical => &mut self.y,
        }
    }
}

pub fn distance(coord: Coord, bounds: AreaBounds) -> f32 {
    let x = bounds[Horizontal].distance_to(coord[Horizontal]);
    let y = bounds[Vertical].distance_to(coord[Vertical]);
    f32::sqrt(((x * x) + (y * y)) as f32)
}

pub trait CoordQuery: Query {
    fn to_node(self) -> Option<<Self::Graph as ToQuery>::Query<Node>>;
}

pub trait ClosestSideExt: SidedQuery {
    fn to_closest_side(self, target: Coord) -> <Self::Graph as ToQuery>::Query<Self::Side>;
}

impl TryToQuery<Coord> for TileManager {
    type OutKey = Node;
    type ErrorDetail = NodeNotFound;

    /// This method finds the node nearest to the given point, if any nodes (at all) exist.
    /// For points inside surfaces, it will prefer any tiles inside the surface over the surface itself,
    /// but it otherwise targets the nearest node in general.
    fn try_to(
        &self,
        key: Coord,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Coord, Self::ErrorDetail>> {
        self.iter()
            .map(|node| (node, distance(key, node.bounds())))
            .min_by(|(a, dist_a), (b, dist_b)| {
                match ((a.variants(), dist_a), (b.variants(), dist_b)) {
                    ((Node::Surface(a), 0f32), (Node::Tile(b), _))
                        if b.to_surface().as_ref() == a.as_ref() =>
                    {
                        Ordering::Greater
                    }
                    ((Node::Tile(a), _), (Node::Surface(b), 0f32))
                        if a.to_surface().as_ref() == b.as_ref() =>
                    {
                        Ordering::Less
                    }
                    _ => dist_a.total_cmp(dist_b),
                }
            })
            .map(|(node, _)| node)
            .ok_or(NodeNotFound)
            .with_context(|_| KeyedSnafu { key })
    }
}

impl TryToQuery<Surface<Coord>> for TileManager {
    type OutKey = Surface;
    type ErrorDetail = KeyedError<Coord, NodeNotFound>;

    /// This method finds the node nearest to the given point, if any nodes (at all) exist.
    /// For points inside surfaces, it will prefer any tiles inside the surface over the surface itself,
    /// but it otherwise targets the nearest node in general.
    fn try_to(
        &self,
        key: Surface<Coord>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Surface<Coord>, Self::ErrorDetail>> {
        (|| Ok(self.try_to(key.0)?.to_surface()))().with_context(|_| KeyedSnafu { key })
    }
}

impl<K> ClosestSideExt for Qry<'_, K>
where
    Self: SidedQuery + Copy,
    <Self::Graph as ToQuery>::Query<Self::Side>: BoundedQuery<LineBounds>,
{
    fn to_closest_side(self, target: Coord) -> <Self::Graph as ToQuery>::Query<Self::Side> {
        let (caret, _) = [NORTH, SOUTH, EAST, WEST]
            .iter()
            .map(|&dir| {
                let caret = self.to_side(dir);
                (caret, distance(target, caret.bounds().into()))
            })
            .min_by(|(_, dist_a), (_, dist_b)| dist_a.total_cmp(dist_b))
            .unwrap();
        caret
    }
}
