use crate::area::AreaQuery;
use crate::caret::Caret;
use crate::command::transform::SegmentedArea;
use crate::geometry::{AreaBounds, Axis, Axis::*, AxisBounds, Cardinal, Sign, Sign::*};
use crate::iter::QueryIterExt;
use std::cmp::Ordering;

use crate::caret::CaretQuery;
use crate::line::Line;
use crate::links::{LinksQuery, Neighbours, SentinelLinks};
use crate::node::{Node, NodeKey};
use crate::prelude::GroupableQuery;
use crate::query::{
    BoundedInformation, GroupInformation, GroupQuery, Qry, Qryz, QueryFactory, SidedQuery,
};
use crate::surface::{InteriorQuery, Surface, SurfaceInformation, SurfaceQuery};
use crate::tile::Tile;
use crate::variants::ToVariantsQuery;
use crate::{Area, WEST, line};
use itertools::Itertools;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::Debug;
use std::iter::{Map, Peekable};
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
    pub(crate) gaps: HashMap<Uuid, u16>,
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
    pub(crate) fn resize_node(
        &mut self,
        node_id: Uuid,
        axis: Axis,
        affected_bounds: Option<AxisBounds>,
        desired_bounds: AxisBounds,
        old_gap: Option<u16>,
        packing_sign: Sign,
    ) {
        let node_bounds = &mut self.bounds.get_mut(&node_id).unwrap()[axis];
        if let Some(affected_bounds) = affected_bounds {
            let clamped = (*node_bounds).clamp(&affected_bounds);
            let repair = AxisBounds::new(
                node_bounds[Negative] - clamped[Negative],
                node_bounds[Positive] - clamped[Positive],
            );

            node_bounds[Negative] = desired_bounds[Negative] + repair[Negative];
            node_bounds[Positive] = desired_bounds[Positive] + repair[Positive];
        } else {
            *node_bounds = desired_bounds;
        }

        if let Some(surface) = self.resolve_unchecked(node_id).variants().surface()
            && let Some(interior) = surface.to_interior()
        {
            self.resize_area(*interior, axis, None, desired_bounds, old_gap, packing_sign);
        }
    }
    
    pub(crate) fn resize_area(
        &mut self,
        target: Area,
        axis: Axis,
        affected_bounds: Option<AxisBounds>,
        desired_bounds: AxisBounds,
        old_gap: Option<u16>,
        packing_direction: Sign,
    ) {
        let target = self.to(target);
        debug_assert!({
            target.has_valid_bounds()
                && Sign::ALL.into_iter().all(|sign| {
                target.to_side(Cardinal::new(!axis, sign))
                    .is_connected()
            })
        });

        // default to the inner bounds
        let affected_bounds = target.outer_bounds()[axis].clamp(&affected_bounds.unwrap_or_else(|| target.bounds()[axis]));
        
        // this implementation combines a backtracking dfs with a forward tracking dfs to provide a scaling algorithm that works for both grid and non-grid areas 
        // the first dfs determines the number of gaps and the second computes the new geometry, preserving the already-adjusted geometry of any nodes that have already been updated.
        // it can be recombined into a single backtracking DFS but that should go in the opposite direction,
        // so that the end corresponding to the packing direction consistently covers any slack/imprecision in the new geometry
        let new_gap = target.to_surface().gap();
        let old_gap = old_gap.unwrap_or(new_gap);
        let old_target_size = affected_bounds.extent();
        let new_target_size = desired_bounds.extent();

        let start_side = Cardinal::new(axis, !packing_direction);
        let end_side = !start_side;
        let global_limit = desired_bounds[packing_direction];

        let starts: Vec<_> = target.to_side(start_side)
            .into_iter()
            .map(|caret| caret.node)
            .collect();

        let ends = target.to_side(end_side)
            .into_iter()
            .map(|caret| caret.node)
            .collect::<HashSet<_>>();


        let mut gap_counts = HashMap::new();

        //dfs to determine height
        let mut visited = HashSet::new();
        let mut dfs_stack = starts.iter().map(|&tile| (tile, Some(0))).collect::<Vec<_>>();

        while let Some((top, gap_count)) = dfs_stack.pop() {
            if let Some(mut gap_count) = gap_count {
                gap_count += 1;
                if ends.contains(&top) {
                    gap_counts.insert(top, gap_count);
                } else {
                    dfs_stack.push((top, None));
                    for neighbour in self
                        .to(top)
                        .to_side(end_side)
                        .to_neighbours().into_iter()
                        .map(|caret| caret.node)
                    {
                        if !visited.contains(&neighbour) {
                            visited.insert(neighbour);
                            dfs_stack.push((neighbour, Some(gap_count)));
                        }
                    }
                }
            } else {
                let gap_count = self
                    .to(top)
                    .to_side(end_side)
                    .to_neighbours().into_iter().map(|caret| gap_counts[&caret.node])
                    .max()
                    .unwrap();
                gap_counts.insert(top, gap_count);
            }
        }

        // todo: I think this might need to be a priority queue, prioritising by planned start location and then by current end.
        //  We can probably use AxisBounds as a key object, but we'll need to potentially shift the end location when inserting.
        // <Tile, fixed_start_location>
        let mut expanded: HashMap<Tile, i32> = starts.into_iter()
            .map(|tile| (tile, desired_bounds[!packing_direction]))
            .collect();
        let mut queue: VecDeque<Tile> = expanded.keys().copied().collect();



        while let Some(tile) = queue.pop_front() {
            let original = self.to(tile).bounds()[axis];
            let clamped = original.clamp(&affected_bounds);
            let repair = AxisBounds::new(
                original[Negative] - clamped[Negative],
                original[Positive] - clamped[Positive],
            );
            let start_location = expanded[&tile];
            let end_location = if ends.contains(&tile) {
                println!("gap: {new_gap}, tile: {tile} (is end), start_location: {start_location}, end_location: {global_limit}");
                global_limit
            } else {
                let neighbours = self
                    .to(tile)
                    .to_side(end_side)
                    .to_neighbours();

                let mut neighbour_start = neighbours.into_iter().filter_map(|caret| expanded.get(&caret.node).copied())
                    .min_by_key(|&fixed_start| packing_direction * fixed_start);

                debug_assert_eq!((!packing_direction).select(start_location, neighbour_start.unwrap_or(global_limit)), start_location); // todo: the priority queue will make this more sound
                debug_assert!(neighbours.into_iter().filter_map(|caret| expanded.get(&caret.node).copied()).at_most_one().is_ok());

                let mut end_location = if let Some(neighbour_start) = neighbour_start {
                    neighbour_start - (packing_direction * new_gap as i32)
                } else {
                    let old_extent = clamped.extent() as f64;
                    let gap_count = gap_counts[&tile];
                    let old_tax = gap_count * old_gap;
                    let new_tax = gap_count * new_gap;
                    let old_space = if old_tax as u32 >= old_target_size { 0 } else { old_target_size - old_tax as u32 };
                    let new_space = if new_tax as u32 >= new_target_size { 0 } else { new_target_size - new_tax as u32 };
                    let scale = new_space as f64 / old_space as f64;
                    let new_extent = (old_extent * scale).round() as i32;
                    start_location + new_extent
                };

                end_location = packing_direction.select(
                    start_location,
                    (!packing_direction).select(global_limit, end_location)
                );

                // todo: notably gap taxing is not nearly as fair in this crude version

                let neighbour_start = neighbour_start.unwrap_or_else(|| (!packing_direction).select(global_limit, end_location + (packing_direction * new_gap as i32)));

                println!("gap: {new_gap}, tile: {tile}, start_location: {start_location}, end_location: {end_location}, neighbour_start: {neighbour_start}");

                for neighbour in neighbours.into_iter() {
                    expanded.entry(neighbour.node).or_insert_with(|| {
                        queue.push_back(neighbour.node);
                        neighbour_start
                    });
                }

                end_location
            };

            let bounds_mut = &mut self.bounds.get_mut(tile.as_ref()).unwrap()[axis];
            bounds_mut[!packing_direction] = start_location + repair[!packing_direction];
            bounds_mut[packing_direction] = end_location + repair[packing_direction];
        }
    }

    #[expect(private_bounds, reason = "it's a Self bound for self-use only")]
    pub(crate) fn add_connection<N, M, L>(&mut self, destination: L, target: Caret<M>)
    where
        L: Copy,
        N: NodeKey,
        M: NodeKey,
        Self: NeighbourIndexMut<L>,
        for<'a> Qry<'a, L>: LinksQuery<Owner = N, Neighbour = M, Kinds = Qryz<'a>>,
        for<'a> Qry<'a, Caret<M>>: Ord,
    {
        let destination = self.to(destination);
        let target = self.to(target);
        if !destination.into_iter().any(|qry| qry.node == target.node) {
            let position = destination
                .into_iter()
                .position(|sib| sib > target)
                .unwrap_or(destination.len());
            let id = target.node.into();
            let destination = *destination;
            self.neighbours_mut(destination).insert(position, id);
        }
    }

    #[expect(private_bounds, reason = "it's a Self bound for self-use only")]
    pub(crate) fn remove_connection<N, L>(&mut self, destination: L, target: Caret<N>)
    where
        L: Copy,
        N: NodeKey,
        Self: NeighbourIndexMut<L>,
    {
        self.neighbours_mut(destination)
            .retain(|id| id != target.node.as_ref());
    }

    #[expect(private_bounds, reason = "it's a Self bound for self-use only")]
    pub(crate) fn connect<N>(&mut self, a: Caret<N>, b: Caret<N>)
    where
        N: NodeKey,
        Self: NeighbourIndexMut<Neighbours<N>>,
        for<'a> Qry<'a, Neighbours<N>>: LinksQuery<Owner = N, Neighbour = N, Kinds = Qryz<'a>>,
        for<'a> Qry<'a, Caret<N>>: Ord,
    {
        debug_assert_ne!(a.node, b.node);

        self.add_connection(Neighbours(a), b);
        self.add_connection(Neighbours(b), a);
    }

    #[expect(private_bounds, reason = "it's a Self bound for self-use only")]
    pub(crate) fn disconnect<N>(&mut self, a: Caret<N>, b: Caret<N>)
    where
        N: NodeKey,
        Self: NeighbourIndexMut<Neighbours<N>>,
    {
        debug_assert_ne!(a.node, b.node);
        self.remove_connection(Neighbours(a), b);
        self.remove_connection(Neighbours(b), a);
    }

    pub(crate) fn change_neighbours(
        &mut self,
        target: Line,
        remove: Option<Line>,
        add: Option<Line>,
    ) {
        debug_assert!(self.to(target).has_valid_bounds());
        debug_assert!(self.to(target).has_valid_bounds());
        let target = self.to(target);
        let gap = target.to_surface().gap();

        let targets: Vec<_> = target.into_iter().map(|c| *c).collect();

        let removals: Vec<Caret<Tile>> = remove
            .iter()
            .flat_map(|&remove| self.to(remove).into_iter().keys())
            .collect();

        let replacements = add
            .iter()
            .flat_map(|&replacement| self.to(replacement).into_iter().map(|c| *c))
            .collect::<Vec<_>>();

        for &target_caret in &targets {
            let target_bounds = self.to(target_caret).bounds().axis_bounds;
            for &remove_caret in &removals {
                debug_assert_ne!(target_caret.direction, remove_caret.direction);
                self.disconnect(target_caret, remove_caret);
            }
            for &replacement_caret in &replacements {
                debug_assert_ne!(target_caret.direction, replacement_caret.direction);
                let replacement_bounds = self.to(replacement_caret).bounds().axis_bounds;
                if target_bounds.abs_diff(&replacement_bounds) < gap as u32 {
                    self.connect(target_caret, replacement_caret);
                }
            }
        }
    }

    /// note: this method is not as simple as re-ordering links; it revolves the situation where two lines are internally connected but the connections between the lines are arbitrarily broken (generally during a transform).
    /// For this to work, at most one of the two lines must be change (always the target, if any)
    pub(crate) fn refresh_tile_connections(&mut self, target: Line, opposite: Line) {
        debug_assert!(self.to(target).has_valid_bounds());
        debug_assert!(self.to(opposite).has_valid_bounds());
        let target = self.to(target);
        let gap = target.to_surface().gap();
        let targets: Vec<_> = target.into_iter().map(|c| *c).collect();

        let opposite = self.to(opposite);
        let opposites: Vec<_> = opposite.into_iter().map(|c| *c).collect();

        for target_caret in targets {
            let target_bounds = self.to(target_caret).bounds().axis_bounds;

            for &opposing_caret in &opposites {
                debug_assert_ne!(target_caret.direction, opposing_caret.direction);
                let opposing_bounds = self.to(opposing_caret).bounds().axis_bounds;
                if target_bounds.abs_diff(&opposing_bounds) < gap as u32 {
                    self.connect(target_caret, opposing_caret);
                } else {
                    self.disconnect(target_caret, opposing_caret);
                }
            }
        }
    }

    pub(crate) fn refresh_surface_connections(&mut self, target: Caret<Surface>) {
        let target = self.to(target);

        let opposites: Vec<_> = self
            .to(target)
            .to_neighbours()
            .into_iter()
            .map(|query| *query)
            .collect();

        let target = *target;

        if !opposites.is_empty() {
            for &opposing in &opposites {
                debug_assert_ne!(target.direction, opposing.direction);
                self.disconnect(target, opposing);
                self.connect(target, opposing);
            }
        }
    }

    pub(crate) fn change_sentinel_links(
        &mut self,
        sentinel: SentinelLinks,
        remove: Option<Line>,
        add: Option<Line>,
    ) {
        let removals: HashSet<_> = remove
            .into_iter()
            .flat_map(|line| self.to(line).into_iter().map(|c| c.node.0))
            .collect();
        let replacements: Vec<_> = add
            .into_iter()
            .flat_map(|line| self.to(line).into_iter().map(|c| *c))
            .collect();
        self.neighbours_mut(sentinel)
            .retain(|id| !removals.contains(id));
        for replacement_caret in replacements {
            self.add_connection(sentinel, replacement_caret);
        }
    }

    /// panics if there no node for the Uuid
    pub(crate) fn resolve_unchecked(&self, id: Uuid) -> Qry<'_, Node> {
        self.to(if self.containing_surfaces.contains_key(&id) {
            Node::Tile(Tile(id))
        } else {
            Node::Surface(Surface(id))
        })
    }

    pub fn nodes(&self) -> impl Iterator<Item = Qry<'_, Node>> {
        self.bounds.keys().map(|&id| self.resolve_unchecked(id))
    }

    pub fn tiles(&self) -> impl Iterator<Item = Qry<'_, Tile>> {
        self.containing_surfaces.keys().map(|&id| self.to(Tile(id)))
    }

    pub fn surfaces(&self) -> impl Iterator<Item = Qry<'_, Surface>> {
        self.gaps.keys().map(|&id| self.to(Surface(id)))
    }
}

impl QueryFactory for Graph {
    fn to<Q>(&self, key: Q) -> Qry<'_, Q> {
        Qry::new(self, key)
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
            .unwrap()[index.0.direction]
    }
}

impl NeighbourIndexMut<Neighbours<Surface>> for Graph {
    fn neighbours_mut(&mut self, index: Neighbours<Surface>) -> &mut Vec<Uuid> {
        &mut self
            .surface_neighbourhoods
            .get_mut(index.0.node.as_ref())
            .unwrap()[index.0.direction]
    }
}

impl NeighbourIndexMut<SentinelLinks> for Graph {
    fn neighbours_mut(&mut self, index: SentinelLinks) -> &mut Vec<Uuid> {
        &mut self
            .sentinel_neighbourhoods
            .get_mut(index.0.node.as_ref())
            .unwrap()[index.0.direction]
    }
}
