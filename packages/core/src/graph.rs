use crate::area::AreaQuery;
use crate::caret::Caret;
use crate::command::transform::SegmentedArea;
use crate::geometry::{
    AreaBounds, Axis, Axis::*, AxisBounds, BoundsAlignment, Cardinal, Sign, Sign::*,
};
use crate::navigation::{IterExt, MapWith};

use crate::line::{Line, LineQuery};
use crate::links::{LinksQuery, Neighbours, SentinelLinks};
use crate::node::{Node, NodeKey};
use crate::query::{BoundedQuery, GroupInformation, Qry, SidedQuery, ToQuery, TryToQuery};
use crate::surface::{Surface, SurfaceQuery};
use crate::tile::Tile;
use crate::{CaretQuery, GapBoundedQuery, GroupQuery, InteriorQuery, ToVariantsQuery};
use itertools::Itertools;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::Keys;
use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::ops::{Index, IndexMut};
use uuid::Uuid;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct NeighbourhoodGroup {
    north: Vec<Uuid>,
    south: Vec<Uuid>,
    east: Vec<Uuid>,
    west: Vec<Uuid>,
}

/// Notes:
/// - There are inter-surface and intra-surface neighbourhoods which have different meanings.
/// - Gaps may be present either on the inside of a surface or between tiles; in htis sense gaps would potentially alter poorly written algorithms
/// - Storing tiles seperately from neighboy
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Graph {
    pub(crate) bounds: HashMap<Uuid, AreaBounds>,
    pub(crate) containing_surfaces: HashMap<Uuid, Uuid>,
    pub(crate) tile_neighbourhoods: HashMap<Uuid, NeighbourhoodGroup>,
    pub(crate) surface_neighbourhoods: HashMap<Uuid, NeighbourhoodGroup>,
    pub(crate) gaps: HashMap<Uuid, i32>,
    /// these are the connections from a surface to its interior tiles. Unlike other neighbourhoods these links are strictly one way: from the surface to the outermost tiles.
    /// this provides type differentiation to help mitigate bugs/confusion between normal tile connections and the outer edge. In general, e.g. due to gaps, we can't rely on the reachabilty through e.g. normal caret peek so on the whole it causes more harm than good to mingle them.
    pub(crate) sentinel_neighbourhoods: HashMap<Uuid, NeighbourhoodGroup>,
}

#[cfg(debug_assertions)]
static mut ID_COUNTER: u8 = 1;

impl Index<Cardinal> for NeighbourhoodGroup {
    type Output = Vec<Uuid>;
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

impl IndexMut<Cardinal> for NeighbourhoodGroup {
    fn index_mut(&mut self, index: Cardinal) -> &mut Vec<Uuid> {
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

impl NeighbourhoodGroup {
    pub fn new() -> Self {
        Self::default()
    }
}

impl<'a> ToQuery for &'a Graph {
    type Graph = Self;
    type Query<K>
        = Qry<'a, K>
    where
        K: Copy;

    fn to<Q>(self, key: Q) -> Qry<'a, Q>
    where
        Q: Copy,
    {
        Qry::new(self, key)
    }

    fn graph(&self) -> Self::Graph {
        self
    }
}

impl Graph {
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(debug_assertions)]
    pub(crate) fn new_id() -> Uuid {
        let mut data: [u8; 16] = Default::default();
        unsafe {
            data[0] = ID_COUNTER;
            ID_COUNTER += 1;
        }

        Uuid::new_v8(data)
    }

    #[cfg(not(debug_assertions))]
    pub(crate) fn new_id() -> Uuid {
        Uuid::new_v4()
    }

    /// low-level resizing is always done with one side fixed in place (only the non-anchored side actually moves)
    pub(crate) fn transform_node(
        &mut self,
        node_id: Uuid,
        axis: Axis,
        new_bounds: AxisBounds,
        new_gap: i32,
        packing_tiebreaker: Sign,
    ) {
        self.bounds.get_mut(&node_id).unwrap()[axis] = new_bounds;
        if let Some(surface) = self.to(node_id).variants().surface()
            && let Some(interior) = surface.to_interior()
        {
            let segments = interior.to_segmented(axis);
            println!(
                "interior: {:#?}, {:#?}, {:#?}",
                interior,
                segments,
                interior.to_lines(axis).collect::<Vec<_>>()
            );
            self.transform_area(&segments, new_bounds, new_gap, packing_tiebreaker);
        }
    }

    pub(crate) fn compute_new_bounds(
        &self,
        container: &SegmentedArea,
        new_bounds: AxisBounds,
        new_gap: i32,
        packing_tiebreaker: Sign,
    ) -> Vec<AxisBounds> {
        // todo: move this into a query maybe?
        if container.segments.len() == 1 {
            return vec![new_bounds];
        }
        let old_gap = self.gaps[self.to(container.segments[0]).to_surface().as_ref()];
        let old_container_bounds = self.to(container.area()).bounds()[container.axis];
        let old_gap_tax = old_gap * (container.segments.len() as i32 - 1);
        let new_gap_tax = new_gap * (container.segments.len() as i32 - 1);
        let old_container_size = i32::max(0, old_container_bounds.extent() - old_gap_tax);
        let new_container_size = i32::max(0, new_bounds.extent() - new_gap_tax);
        let (mut result, repairs): (Vec<AxisBounds>, Vec<AxisBounds>) = container
            .segments
            .iter()
            .map(|&segment| {
                let original = self.to(segment).bounds()[container.axis];
                let clamped = original.clamp(&old_container_bounds);
                let repair = AxisBounds::new(
                    original[Negative] - clamped[Negative],
                    original[Positive] - clamped[Positive],
                );
                (clamped, repair)
            })
            .unzip();

        if old_container_size > 0 {
            let scale = new_container_size as f64 / old_container_size as f64;
            for segment_bounds in result.iter_mut() {
                segment_bounds[Positive] = segment_bounds[Negative]
                    + f64::floor(segment_bounds.extent() as f64 * scale) as i32;
            }
        } else {
            let portion =
                f64::floor(new_container_size as f64 / container.segments.len() as f64) as i32;
            for segment_bounds in result.iter_mut() {
                segment_bounds[Positive] = segment_bounds[Negative] + portion;
            }
        };

        let estimated_total: i32 = result.iter().map(|bounds| bounds.extent()).sum();
        let mut remainder = new_container_size - estimated_total;
        let signum = remainder.signum();
        if remainder as usize >= container.segments.len() {
            let excess_remainder = remainder / container.segments.len() as i32;
            for bounds in result.iter_mut() {
                bounds[Positive] += excess_remainder;
            }
            remainder = remainder.abs() + container.segments.len() as i32;
        }
        if remainder != 0 {
            match packing_tiebreaker {
                Negative => {
                    for bounds in result.iter_mut().take(remainder as usize) {
                        bounds[Positive] += signum
                    }
                }
                Positive => {
                    for bounds in result.iter_mut().rev().take(remainder as usize) {
                        bounds[Positive] += signum;
                    }
                }
            }
        }

        let mut next_origin = new_bounds[Negative];

        for segment_bounds in result.iter_mut() {
            let size = segment_bounds.extent();
            segment_bounds[Negative] = next_origin;
            segment_bounds[Positive] = next_origin + size;
            next_origin = i32::min(new_bounds[Positive], next_origin + size + new_gap);
        }

        for (segment_bounds, repair) in result.iter_mut().zip(repairs.iter()) {
            segment_bounds[Negative] += repair[Negative];
            segment_bounds[Positive] += repair[Positive];
        }
        println!(
            "{new_gap}, {new_gap_tax}, {}, {old_container_bounds}, {new_container_size}, {:#?}",
            container.segments.len(),
            result
        );

        debug_assert_eq!(
            result.iter().last().unwrap()[Positive],
            new_bounds[Positive]
        );
        result
    }

    pub(crate) fn transform_area(
        &mut self,
        container: &SegmentedArea,
        intended_bounds: AxisBounds,
        old_gap: i32,
        packing_tiebreaker: Sign,
    ) {
        if let Some(tile) = self.to(container.area()).to_singular() {
            self.transform_node(
                tile.0,
                container.axis,
                intended_bounds,
                old_gap,
                packing_tiebreaker,
            );
            return;
        }

        let new_segment_bounds =
            self.compute_new_bounds(container, intended_bounds, old_gap, packing_tiebreaker);

        for (segment, segment_bounds) in container.segments.iter().zip(new_segment_bounds) {
            for cross_segment in self
                .to(*segment)
                .to_segments(!container.axis)
                .map(|qry| *qry)
                .collect::<Vec<_>>()
            {
                let subcontainer = self.to(cross_segment).to_segmented(container.axis);
                self.transform_area(&subcontainer, segment_bounds, old_gap, packing_tiebreaker);
            }
        }
    }

    fn find_insertion_index<N, L>(&self, destination: L, target: Caret<N>) -> Option<usize>
    where
        L: Copy,
        N: NodeKey,
        for<'a> Qry<'a, L>: LinksQuery<'a> + IntoIterator<Item = Qry<'a, N>>,
        for<'a> Qry<'a, Caret<N>>: Ord,
    {
        let destination = self.to(destination);
        let target = self.to(target);
        if !destination.items().contains(target.node.as_ref()) {
            Some(
                destination
                    .into_iter()
                    .map(|node| node.to_side(target.side))
                    .position(|sib| sib > target)
                    .unwrap_or(destination.items().len()),
            )
        } else {
            None
        }
    }

    pub(crate) fn connect<N>(&mut self, a: Caret<N>, b: Caret<N>)
    where
        N: NodeKey,
        Self: NeighbourIndexMut<Neighbours<N>>,
        for<'a> Qry<'a, Neighbours<N>>: LinksQuery<'a> + IntoIterator<Item = Qry<'a, N>>,
        for<'a> Qry<'a, Caret<N>>: Ord,
    {
        debug_assert_ne!(a.node, b.node);

        if let Some(index) = self.find_insertion_index(Neighbours(a), b) {
            self.neighbours_mut(Neighbours(a))
                .insert(index, b.node.into());
        }

        if let Some(index) = self.find_insertion_index(Neighbours(b), a) {
            self.neighbours_mut(Neighbours(b))
                .insert(index, a.node.into());
        }
    }

    pub(crate) fn disconnect<N>(&mut self, a: Caret<N>, b: Caret<N>)
    where
        N: NodeKey,
        Self: NeighbourIndexMut<Neighbours<N>>,
    {
        debug_assert_ne!(a.node.as_ref(), b.node.as_ref());
        self.neighbours_mut(Neighbours(a))
            .retain(|id| id != b.node.as_ref());
        self.neighbours_mut(Neighbours(b))
            .retain(|id| id != a.node.as_ref());
    }

    pub(crate) fn change_connections(
        &mut self,
        target: Line,
        remove: Option<Line>,
        replacement: Option<Line>,
    ) {
        debug_assert!(self.to(target).is_connected());
        let target = self.to(target);

        let targets: Vec<_> = target.into_iter().map(|c| *c).collect();

        let removes: Vec<Caret<Tile>> = remove
            .iter()
            .flat_map(|&remove| self.to(remove).into_iter().map(|qry| *qry))
            .collect();

        let replacements = replacement
            .iter()
            .flat_map(|&replacement| self.to(replacement).into_iter().map(|c| *c))
            .collect::<Vec<_>>();

        for &target_caret in &targets {
            let target_bounds = self.to(target_caret).gapped_bounds();
            for &remove_caret in &removes {
                self.disconnect(target_caret, remove_caret);
            }
            for &replacement_caret in &replacements {
                let replacement_bounds = self.to(replacement_caret).gapped_bounds();
                match replacement_bounds.alignment(&target_bounds) {
                    BoundsAlignment::Before | BoundsAlignment::After => {}
                    _ => {
                        self.connect(target_caret, replacement_caret);
                    }
                }
            }
        }
    }

    /// note: this method is not as simple as re-ordering links; it revolves the situation where two lines are internally connected but the connections between the lines are arbitrarily broken (generally during a transform).
    pub(crate) fn refresh_tile_connections(&mut self, target: Line)
    {
        let target = self.to(target);
        let targets: Vec<_> = target.into_iter().map(|c| *c).collect();

        let opposites: Vec<_> = targets
            .iter()
            .flat_map(|&caret| self.to(Neighbours(caret)).into_iter().map(|query| *query))
            .collect();

        if !opposites.is_empty() {
            // sentinels are special and connect on the same side as where they are located.
            let opposing_side = !target.side;

            for target_caret in targets {
                let target_bounds = self.to(target_caret).gapped_bounds();
                for &opposing in &opposites {
                    self.disconnect(target_caret, Caret::new(opposing, opposing_side));
                }

                for &opposing in &opposites {
                    let opposing_caret = Caret::new(opposing, opposing_side);
                    let opposing_bounds = self.to(opposing_caret).bounds().axis_bounds;
                    match target_bounds.alignment(&opposing_bounds) {
                        BoundsAlignment::Before | BoundsAlignment::After => {}
                        _ => {
                            self.connect(target_caret, opposing_caret);
                        }
                    }
                }
            }
        } else if let Some(sentinel) = target.to_sentinel() {
            let sentinel = *sentinel;

            for target_caret in &targets {
                self.disconnect_sentinel(sentinel, target_caret.node);
            }
            for target_caret in targets {
                self.link_sentinel(sentinel, target_caret.node);
            }
        }
    }

    pub(crate) fn refresh_surface_connections(&mut self, target: Caret<Surface>)
    {
        let target = self.to(target);
        let target_bounds = target.bounds().axis_bounds;

        let opposites: Vec<_> = self.to(target).to_neighbours().into_iter().map(|query| *query)
            .collect();

        let target = *target;

        if !opposites.is_empty() {
            // sentinels are special and connect on the same side as where they are located.
            let opposing_side = !target.side;
            for &opposing in &opposites {
                let opposing_caret = Caret::new(opposing, opposing_side);
                self.disconnect(target, opposing_caret);
                self.connect(target, opposing_caret);
            }
        }
    }

    pub(crate) fn link_sentinel(&mut self, sentinel: Caret<Surface>, target: Tile) {
        let key = SentinelLinks(sentinel);
        let target = Caret::new(target, sentinel.side);
        if let Some(index) = self.find_insertion_index(key, target) {
            self.neighbours_mut(key).insert(index, target.node.into());
        }
    }

    pub(crate) fn disconnect_sentinel(&mut self, sentinel: Caret<Surface>, target: Tile) {
        self.neighbours_mut(SentinelLinks(sentinel))
            .retain(|id| id != target.as_ref());
    }

    pub(crate) fn replace_sentinels(
        &mut self,
        sentinel: Caret<Surface>,
        remove: Line,
        replacement: Line,
    ) {
        let originals: HashSet<_> = self.to(remove).into_iter().map(|c| c.node.0).collect();
        let replacements: Vec<_> = self
            .to(replacement)
            .into_iter()
            .map(|caret| *caret)
            .collect();
        let key = SentinelLinks(sentinel);
        self.neighbours_mut(key)
            .retain(|id| !originals.contains(id));
        for caret in replacements {
            if let Some(index) = self.find_insertion_index(key, caret) {
                self.neighbours_mut(key).insert(index, caret.node.into());
            }
        }
    }

    pub fn iter<'a>(
        &'a self,
    ) -> MapWith<Keys<'a, Uuid, AreaBounds>, &'a Self, fn(&'a Self, &Uuid) -> Qry<'a, Node>> {
        self.bounds
            .keys()
            .map_with(self, |graph, id| graph.try_to(*id).unwrap())
    }
}

impl<'a> IntoIterator for &'a Graph {
    type Item = Qry<'a, Node>;
    /// Note: The type of the inner iter should not be considered stable information
    type IntoIter = MapWith<Keys<'a, Uuid, AreaBounds>, Self, fn(Self, &Uuid) -> Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// a mirror of the index trait specifically to facilitate neighbourhood queries.
/// Don't want to make it public because I don't want to expose the implementation details of the graph other than through queries.
trait NeighbourIndexMut<Idx> {
    fn neighbours_mut(&mut self, index: Idx) -> &mut Vec<Uuid>;
}

impl NeighbourIndexMut<Neighbours<Tile>> for Graph {
    fn neighbours_mut(&mut self, index: Neighbours<Tile>) -> &mut Vec<Uuid> {
        &mut self
            .tile_neighbourhoods
            .get_mut(index.0.node.as_ref())
            .unwrap()[index.0.side]
    }
}

impl NeighbourIndexMut<Neighbours<Surface>> for Graph {
    fn neighbours_mut(&mut self, index: Neighbours<Surface>) -> &mut Vec<Uuid> {
        &mut self
            .surface_neighbourhoods
            .get_mut(index.0.node.as_ref())
            .unwrap()[index.0.side]
    }
}

impl NeighbourIndexMut<SentinelLinks> for Graph {
    fn neighbours_mut(&mut self, index: SentinelLinks) -> &mut Vec<Uuid> {
        &mut self
            .sentinel_neighbourhoods
            .get_mut(index.0.node.as_ref())
            .unwrap()[index.0.side]
    }
}
