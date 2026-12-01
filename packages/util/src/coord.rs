use geotm_core::caret::Caret;
use geotm_core::context::QueryContext;
use geotm_core::error::{KeyedError, KeyedSnafu};
use geotm_core::geometry::Axis::{Horizontal, Vertical};
use geotm_core::geometry::{AreaBounds, Axis, EAST, NORTH, SOUTH, WEST};
use geotm_core::graph::Graph;
use geotm_core::key::QueryKey;
use geotm_core::node::{Node, NodeNotFound, NodeQuery};
use geotm_core::query::{
    ElementInformation, ElementInformation1D, ElementInformation2D, ElementKind, Qry,
};
use geotm_core::surface::Surface;
use geotm_macros::QueryKey;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::cmp::Ordering;
use std::fmt::{Display, Formatter};
use std::ops::{Index, IndexMut};

#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize, QueryKey)]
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

impl QueryContext<Coord> for Graph {
    type OutKey = Caret<Node>;
    type ErrorDetail = NodeNotFound;

    /// This method finds the node nearest to the given point, if any nodes (at all) exist.
    /// For points inside surfaces, it will prefer any tiles inside the surface over the surface itself,
    /// but it otherwise targets the nearest node in general.
    fn resolve(
        &self,
        key: Coord,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Coord, Self::ErrorDetail>> {
        fn dist(coord: Coord, bounds: AreaBounds) -> f32 {
            let x = bounds[Horizontal].distance_to(coord[Horizontal]);
            let y = bounds[Vertical].distance_to(coord[Vertical]);
            f32::sqrt(((x * x) + (y * y)) as f32)
        }
        self.iter()
            .map(|node| (node, dist(key, node.bounds()), node.kind()))
            .min_by(|(a, dist_a, kind_a), (b, dist_b, kind_b)| {
                match ((dist_a, kind_a), (dist_b, kind_b)) {
                    ((0f32, ElementKind::Surface), (_, ElementKind::Tile))
                        if Qry::<Surface>::from(*b).as_ref() == a.as_ref() =>
                    {
                        Ordering::Greater
                    }
                    ((_, ElementKind::Tile), (0f32, ElementKind::Surface))
                        if Qry::<Surface>::from(*a).as_ref() == b.as_ref() =>
                    {
                        Ordering::Less
                    }
                    _ => dist_a.total_cmp(dist_b),
                }
            })
            .and_then(|(node, ..)| {
                let (caret, _) = [NORTH, SOUTH, EAST, WEST]
                    .iter()
                    .map(|&dir| {
                        let caret = node.to_side(dir);
                        (caret, dist(key, caret.bounds().into()))
                    })
                    .min_by(|(_, dist_a), (_, dist_b)| dist_a.total_cmp(dist_b))?;
                Some(caret)
            })
            .ok_or(NodeNotFound)
            .with_context(|_| KeyedSnafu { key })
    }
}
