use crate::error::{KeyedError, KeyedSnafu};
use crate::geometry::Axis::{Horizontal, Vertical};
use crate::geometry::{AreaBounds, Axis, EAST, NORTH, SOUTH, WEST};
use crate::node::{Node, NodeNotFound};
use crate::prelude::*;
use crate::query::{BoundedQuery, Qry, SidedQuery};
use crate::{Cardinal, Graph, InteriorQuery, LineBounds, Surface, ToVariantsQuery};
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::cmp::Ordering;
use std::fmt::{Display, Formatter};
use std::ops::{Index, IndexMut};

#[derive(Copy, Clone, Default, Eq, PartialEq, Hash, Serialize, Deserialize, Shorthand)]
#[fmt("({x},{y})")]
pub struct Coord {
    pub x: i32,
    pub y: i32,
}

impl Coord {
    pub fn new(x: i32, y: i32) -> Self {
        Self { x, y }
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
    fn to_node(self) -> Option<<Self::Context as UncheckedQueryFactory>::Query<Node>>;
}

pub trait ClosestSideExt: SidedQuery {
    fn to_closest_side(
        self,
        target: Coord,
    ) -> <Self::Context as UncheckedQueryFactory>::Query<Self::Side>;
}

impl KeyResolver<Coord> for Graph {
    type Resolved = Node;
    type Error = KeyedError<Coord, NodeNotFound>;

    /// This method finds the node nearest to the given point, if any nodes (at all) exist.
    /// For points inside surfaces, it will prefer any tiles inside the surface over the surface itself,
    /// but it otherwise targets the nearest node in general.
    fn resolve(&self, key: Coord) -> Result<Self::Resolved, Self::Error> {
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
            .map(|(node, _)| *node)
            .ok_or(NodeNotFound)
            .with_context(|_| KeyedSnafu { key })
    }
}

impl KeyResolver<Surface<Coord>> for Graph {
    type Resolved = Surface;
    type Error = KeyedError<Surface<Coord>, <Self as KeyResolver<Coord>>::Error>;

    /// This method finds the node nearest to the given point, if any nodes (at all) exist.
    /// For points inside surfaces, it will prefer any tiles inside the surface over the surface itself,
    /// but it otherwise targets the nearest node in general.
    fn resolve(&self, key: Surface<Coord>) -> Result<Self::Resolved, Self::Error> {
        Ok(*self
            .to(self.resolve(key.0).with_context(|_| KeyedSnafu { key })?)
            .to_surface())
    }
}

impl<K> ClosestSideExt for Qry<'_, K>
where
    Self: SidedQuery + Copy,
    <Self::Context as UncheckedQueryFactory>::Query<Self::Side>: BoundedQuery<LineBounds>,
{
    fn to_closest_side(
        self,
        target: Coord,
    ) -> <Self::Context as UncheckedQueryFactory>::Query<Self::Side> {
        let (caret, _) = Cardinal::ALL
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
