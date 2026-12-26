use crate::Axis::{Horizontal, Vertical};
use crate::Cardinal;
use crate::Sign::{Negative, Positive};
use serde::{Deserialize, Serialize};
use std::ops::{Index, IndexMut};

impl <T> CardinalData<T> {
    pub fn new() -> Self where T: Default {
        Self::default()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CardinalData<T> {
    north: T,
    south: T,
    east: T,
    west: T,
}

impl <T> Index<Cardinal> for CardinalData<T> {
    type Output = T;
    fn index(&self, index: Cardinal) -> &Self::Output {
        match index {
            Cardinal {
                axis: Vertical,
                sign: Negative,
            } => &self.north,
            Cardinal {
                axis: Vertical,
                sign: Positive,
            } => &self.south,
            Cardinal {
                axis: Horizontal,
                sign: Negative,
            } => &self.west,
            Cardinal {
                axis: Horizontal,
                sign: Positive,
            } => &self.east,
        }
    }
}

impl <T> IndexMut<Cardinal> for CardinalData<T> {
    fn index_mut(&mut self, index: Cardinal) -> &mut Self::Output {
        match index {
            Cardinal {
                axis: Vertical,
                sign: Negative,
            } => &mut self.north,
            Cardinal {
                axis: Vertical,
                sign: Positive,
            } => &mut self.south,
            Cardinal {
                axis: Horizontal,
                sign: Negative,
            } => &mut self.west,
            Cardinal {
                axis: Horizontal,
                sign: Positive,
            } => &mut self.east,
        }
    }
}