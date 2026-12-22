use crate::geometry::Axis::{Horizontal, Vertical};
use crate::geometry::Sign::{Negative, Positive};
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt::Debug;
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;
use std::ops::{Index, IndexMut, Mul, Neg, Not};

#[derive(Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Shorthand)]
pub enum Axis {
    #[fmt("X")]
    Horizontal,
    #[fmt("Y")]
    Vertical,
}

impl Axis {
    pub const ALL: [Axis; 2] = [Horizontal, Vertical];
    pub const fn to_cardinals(self) -> [Cardinal; 2] {
        [Cardinal::new(self, Negative), Cardinal::new(self, Positive)]
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Shorthand)]
pub enum Sign {
    #[fmt("-")]
    Negative,
    #[fmt("+")]
    Positive,
}

impl Sign {
    pub const ALL: [Sign; 2] = [Negative, Positive];

    pub fn select<T>(&self, a: T, b: T) -> T
    where
        T: Ord,
    {
        match (self, a.cmp(&b)) {
            (_, Ordering::Equal) | (Negative, Ordering::Less) | (Positive, Ordering::Greater) => a,
            (Negative, Ordering::Greater) | (Positive, Ordering::Less) => b,
        }
    }
}

impl<T> Mul<T> for Sign
where
    T: Neg<Output = T>,
{
    type Output = T;

    fn mul(self, rhs: T) -> Self::Output {
        match self {
            Negative => -rhs,
            Positive => rhs,
        }
    }
}

#[derive(Copy, Clone, Default, Eq, PartialEq, Hash, Serialize, Deserialize, Shorthand)]
#[fmt("{negative}..{positive}")]
pub struct AxisBounds {
    pub negative: i32,
    pub positive: i32,
}

#[derive(Copy, Clone, Debug, Ord, PartialOrd, Eq, PartialEq, Serialize, Deserialize)]
pub enum BoundsAlignment {
    Before,
    PartiallyBefore,
    Contains,
    Parallel,
    ContainedBy,
    PartiallyAfter,
    After,
}

impl AxisBounds {
    pub const fn new(negative: i32, positive: i32) -> Self {
        Self { negative, positive }
    }
    pub fn extent(&self) -> u32 {
        debug_assert!(self.positive >= self.negative);
        (self.positive - self.negative) as u32
    }

    pub fn center(&self) -> i32 {
        self.negative + (self.extent() / 2) as i32
    }

    pub fn alignment(&self, other: &AxisBounds) -> BoundsAlignment {
        if self.negative < other.negative {
            if self.positive < other.negative {
                BoundsAlignment::Before
            } else if self.negative < other.positive {
                BoundsAlignment::PartiallyBefore
            } else {
                BoundsAlignment::Contains
            }
        } else if self.negative > other.negative {
            if self.negative > other.positive {
                BoundsAlignment::After
            } else if self.positive > other.positive {
                BoundsAlignment::PartiallyAfter
            } else {
                BoundsAlignment::ContainedBy
            }
        } else {
            if self.positive < other.positive {
                BoundsAlignment::ContainedBy
            } else if self.positive > other.positive {
                BoundsAlignment::Contains
            } else {
                BoundsAlignment::Parallel
            }
        }
    }

    /// splits the target bounds into two portions:
    /// - the first is the portion of the bounds that lie inside these bounds, and the second is a delta that when added first results in the original.
    pub fn clamp(self, other: &AxisBounds) -> AxisBounds {
        AxisBounds::new(
            AxisClampExt::clamp_to(self[Negative], other),
            AxisClampExt::clamp_to(self[Positive], other),
        )
    }
    /// creates a new axis bounds that strictly contains both the target bounds
    pub fn span(&self, other: &AxisBounds) -> AxisBounds {
        AxisBounds {
            negative: self.negative.min(other.negative),
            positive: self.positive.max(other.positive),
        }
    }

    pub fn distance_to(&self, other: i32) -> i32 {
        if other < self[Negative] {
            self[Negative] - other
        } else if other > self[Positive] {
            other - self[Positive]
        } else {
            0i32
        }
    }
    
    pub fn contains(&self, other: i32) -> bool {
        self.distance_to(other) == 0
    }
    
    pub fn abs_diff(&self, other: &AxisBounds) -> u32 {
        if self[Positive] < other[Negative] {
            (other[Negative] - self[Positive]) as u32
        } else if self[Negative] > other[Positive] {
            (self[Negative] - other[Positive]) as u32
        } else {
            0u32
        }
    }
}

pub trait AxisClampExt {
    fn clamp_to(self, other: &AxisBounds) -> Self;
}

impl AxisClampExt for i32 {
    fn clamp_to(self, other: &AxisBounds) -> Self {
        self.clamp(other[Negative], other[Positive])
    }
}

impl Index<Sign> for AxisBounds {
    type Output = i32;

    fn index(&self, index: Sign) -> &Self::Output {
        match index {
            Negative => &self.negative,
            Positive => &self.positive,
        }
    }
}

impl IndexMut<Sign> for AxisBounds {
    fn index_mut(&mut self, index: Sign) -> &mut Self::Output {
        match index {
            Negative => &mut self.negative,
            Positive => &mut self.positive,
        }
    }
}

impl PartialOrd<Self> for AxisBounds {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for AxisBounds {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.alignment(other) {
            BoundsAlignment::Before | BoundsAlignment::PartiallyBefore => Ordering::Less,
            BoundsAlignment::After | BoundsAlignment::PartiallyAfter => Ordering::Greater,
            // todo: potentially split out contains into left and right cases
            BoundsAlignment::Contains if self[Negative] < other[Negative] => Ordering::Less,
            BoundsAlignment::Contains if self[Positive] > other[Positive] => Ordering::Greater,
            BoundsAlignment::ContainedBy if self[Negative] > other[Negative] => Ordering::Greater,
            BoundsAlignment::ContainedBy if self[Positive] < other[Positive] => Ordering::Less,
            BoundsAlignment::Parallel => Ordering::Equal,
            _ => panic!(
                "Logic error: all possible alignment cases should have already been covered."
            ),
        }
    }
}

impl From<RangeInclusive<i32>> for AxisBounds {
    fn from(value: RangeInclusive<i32>) -> Self {
        Self::new(*value.start(), *value.end())
    }
}

impl From<AxisBounds> for RangeInclusive<i32> {
    fn from(value: AxisBounds) -> Self {
        value.negative..=value.positive
    }
}

#[derive(Copy, Clone, Default, Eq, PartialEq, Hash, Serialize, Deserialize, Shorthand)]
#[fmt("{horizontal}/{vertical}")]
pub struct AreaBounds {
    horizontal: AxisBounds,
    vertical: AxisBounds,
}

impl AreaBounds {
    pub const fn new(horizontal: AxisBounds, vertical: AxisBounds) -> Self {
        Self {
            horizontal,
            vertical,
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Hash, Serialize, Deserialize, Shorthand)]
#[fmt("({side_location}/{axis_bounds}).{side}")]
pub struct LineBounds {
    pub side: Cardinal,
    pub side_location: i32,
    pub axis_bounds: AxisBounds,
}

impl From<LineBounds> for AreaBounds {
    fn from(value: LineBounds) -> Self {
        let narrow_bounds = AxisBounds::new(value.side_location, value.side_location);
        match value.side.axis {
            Horizontal => AreaBounds::new(narrow_bounds, value.axis_bounds),
            Vertical => AreaBounds::new(value.axis_bounds, narrow_bounds),
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
/// Usually associated with a side of a box
pub struct Cardinal {
    pub axis: Axis,
    pub sign: Sign,
}

pub const NORTH: Cardinal = Cardinal {
    axis: Vertical,
    sign: Negative,
};
pub const EAST: Cardinal = Cardinal {
    axis: Horizontal,
    sign: Positive,
};
pub const SOUTH: Cardinal = Cardinal {
    axis: Vertical,
    sign: Positive,
};
pub const WEST: Cardinal = Cardinal {
    axis: Horizontal,
    sign: Negative,
};

impl Cardinal {
    pub const ALL: [Cardinal; 4] = [NORTH, EAST, SOUTH, WEST];
    pub const fn new(axis: Axis, sign: Sign) -> Self {
        Self { axis, sign }
    }

    pub fn to_perpendiculars(self) -> [Cardinal; 2] {
        (!self.axis).to_cardinals()
    }

    pub fn to_diagonals(self) -> [Diagonal; 2] {
        Sign::ALL.map(|sign| {
            let mut diag = Diagonal::new(sign, sign);
            diag[self.axis] = self.sign;
            diag
        })
    }
}

impl Display for Cardinal {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            match self {
                Cardinal {
                    axis: Horizontal,
                    sign: Negative,
                } => "W",
                Cardinal {
                    axis: Horizontal,
                    sign: Positive,
                } => "E",
                Cardinal {
                    axis: Vertical,
                    sign: Negative,
                } => "N",
                Cardinal {
                    axis: Vertical,
                    sign: Positive,
                } => "S",
            }
        )
    }
}

impl Debug for Cardinal {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Display::fmt(self, f)
    }
}

impl Index<Axis> for AreaBounds {
    type Output = AxisBounds;

    fn index(&self, index: Axis) -> &Self::Output {
        match index {
            Horizontal => &self.horizontal,
            Vertical => &self.vertical,
        }
    }
}

impl IndexMut<Axis> for AreaBounds {
    fn index_mut(&mut self, index: Axis) -> &mut Self::Output {
        match index {
            Horizontal => &mut self.horizontal,
            Vertical => &mut self.vertical,
        }
    }
}

impl Index<Cardinal> for AreaBounds {
    type Output = i32;

    fn index(&self, index: Cardinal) -> &Self::Output {
        &self[index.axis][index.sign]
    }
}

impl IndexMut<Cardinal> for AreaBounds {
    fn index_mut(&mut self, index: Cardinal) -> &mut Self::Output {
        &mut self[index.axis][index.sign]
    }
}

impl Not for Axis {
    type Output = Self;
    fn not(self) -> Self::Output {
        match self {
            Horizontal => Vertical,
            Vertical => Horizontal,
        }
    }
}

impl Not for Sign {
    type Output = Self;
    fn not(self) -> Self::Output {
        match self {
            Negative => Positive,
            Positive => Negative,
        }
    }
}

impl Not for Cardinal {
    type Output = Self;
    fn not(self) -> Self::Output {
        Self {
            axis: self.axis,
            sign: !self.sign,
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// Usually associated with a corner of a box
pub struct Diagonal {
    pub horizontal: Sign,
    pub vertical: Sign,
}

pub const NORTH_WEST: Diagonal = Diagonal {
    horizontal: Negative,
    vertical: Negative,
};
pub const NORTH_EAST: Diagonal = Diagonal {
    horizontal: Positive,
    vertical: Negative,
};
pub const SOUTH_EAST: Diagonal = Diagonal {
    horizontal: Positive,
    vertical: Positive,
};
pub const SOUTH_WEST: Diagonal = Diagonal {
    horizontal: Negative,
    vertical: Positive,
};

impl Diagonal {
    pub const ALL: [Diagonal; 4] = [NORTH_WEST, NORTH_EAST, SOUTH_EAST, SOUTH_WEST];

    pub const fn new(horizontal: Sign, vertical: Sign) -> Self {
        Self {
            horizontal,
            vertical,
        }
    }
}

impl Not for Diagonal {
    type Output = Self;
    fn not(self) -> Self::Output {
        Self {
            horizontal: !self.horizontal,
            vertical: !self.vertical,
        }
    }
}

impl Index<Axis> for Diagonal {
    type Output = Sign;

    fn index(&self, index: Axis) -> &Self::Output {
        match index {
            Horizontal => &self.horizontal,
            Vertical => &self.vertical,
        }
    }
}

impl IndexMut<Axis> for Diagonal {
    fn index_mut(&mut self, index: Axis) -> &mut Self::Output {
        match index {
            Horizontal => &mut self.horizontal,
            Vertical => &mut self.vertical,
        }
    }
}

impl Display for Diagonal {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}{}",
            Cardinal::new(Vertical, self[Vertical]),
            Cardinal::new(Horizontal, self[Horizontal])
        )
    }
}

impl Debug for Diagonal {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Display::fmt(self, f)
    }
}
