use crate::geometry::Axis::{Horizontal, Vertical};
use crate::geometry::{AreaBounds, Axis};
use crate::query::{BoundedInformation, Qry, QueryKinds, SidedQuery};
use crate::{Cardinal, LineBounds};
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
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

pub trait ClosestSideExt: SidedQuery {
    fn to_closest_side(self, target: Coord) -> <Self::Kinds as QueryKinds>::Query<Self::Side>;
}

pub trait ClosestToCoordExt: Iterator {
    fn closest_to(self, target: Coord) -> Option<Self::Item>;
}

impl<T> ClosestToCoordExt for T
where
    Self: Iterator<Item: BoundedInformation<Bounds: Into<AreaBounds>>>,
{
    fn closest_to(self, target: Coord) -> Option<Self::Item> {
        self.map(|item| (distance(target, item.bounds().into()), item))
            .min_by(|(dist_a, ..), (dist_b, ..)| dist_a.total_cmp(dist_b))
            .map(|(_, item)| item)
    }
}

impl<K> ClosestSideExt for Qry<'_, K>
where
    Self: SidedQuery,
    <Self::Kinds as QueryKinds>::Query<Self::Side>: BoundedInformation<Bounds = LineBounds>,
{
    fn to_closest_side(self, target: Coord) -> <Self::Kinds as QueryKinds>::Query<Self::Side> {
        Cardinal::ALL
            .into_iter()
            .map(|dir| self.to_side(dir))
            .closest_to(target)
            .unwrap()
    }
}
