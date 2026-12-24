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
        old_gap_tax: Option<u16>,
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
            let segments = interior.to_segmented(axis);
            self.resize_segmented_area(&segments, None, desired_bounds, old_gap_tax, packing_sign);
        }
    }

    pub(crate) fn compute_segment_bounds(
        &self,
        container: &SegmentedArea,
        mut affected_bounds: AxisBounds,
        desired_bounds: AxisBounds,
        old_gap_tax: Option<u16>,
        packing_sign: Sign,
    ) -> Vec<AxisBounds> {
        debug_assert!(desired_bounds[Negative] <= desired_bounds[Positive]);

        // todo: move this into a query maybe?
        if container.segments.len() == 1 {
            return vec![desired_bounds];
        }
        debug_assert!(container.segments.len() > 1);

        affected_bounds =
            self.to(container.area()).outer_bounds()[container.axis].clamp(&affected_bounds);

        let new_gap = self.to(container.segments[0]).to_surface().gap() as i32;
        let new_gap_tax = new_gap * (container.segments.len() - 1) as i32;
        let old_gap_tax = old_gap_tax.map(|old| old.into()).unwrap_or(new_gap_tax);
        let old_container_size = i32::max(0, affected_bounds.extent() as i32 - old_gap_tax);
        let new_container_size = i32::max(0, desired_bounds.extent() as i32 - new_gap_tax);
        let (mut extents, repairs): (Vec<i32>, Vec<AxisBounds>) = container
            .segments
            .iter()
            .map(|&segment| {
                let original = self.to(segment).bounds()[container.axis];
                let clamped = original.clamp(&affected_bounds);
                let repair = AxisBounds::new(
                    original[Negative] - clamped[Negative],
                    original[Positive] - clamped[Positive],
                );
                (clamped.extent() as i32, repair)
            })
            .unzip();

        if old_container_size > 0 {
            let scale = new_container_size as f64 / old_container_size as f64;
            for extent in extents.iter_mut() {
                *extent = ((*extent as f64) * scale) as i32;
                debug_assert!(*extent >= 0);
            }
        } else {
            let portion =
                f64::floor(new_container_size as f64 / container.segments.len() as f64) as i32;
            for extent in extents.iter_mut() {
                *extent = portion;
                debug_assert!(*extent >= 0);
            }
        };

        let estimated_total: i32 = extents.iter().sum();
        let mut remainder = new_container_size - estimated_total;
        let signum = remainder.signum();
        while remainder > 0 {
            match packing_sign {
                Negative => {
                    for extent in extents.iter_mut() {
                        if *extent + signum > 0 {
                            *extent += signum;
                            remainder -= signum;
                        }
                        if remainder == 0 {
                            break;
                        }
                    }
                }
                Positive => {
                    for extent in extents.iter_mut().rev() {
                        if *extent + signum > 0 {
                            *extent += signum;
                            remainder -= signum;
                        }
                        if remainder == 0 {
                            break;
                        }
                    }
                }
            }
        }

        let mut next_origin = desired_bounds[!packing_sign];
        let construct_bound = |(extent, repair): (i32, AxisBounds)| {
            let mut result = AxisBounds::default();
            result[!packing_sign] = next_origin;
            result[packing_sign] = (!packing_sign).select(
                desired_bounds[packing_sign],
                next_origin + (packing_sign * extent),
            );
            debug_assert!(result[Negative] <= result[Positive]);
            next_origin = (!packing_sign).select(
                desired_bounds[packing_sign],
                result[packing_sign] + (packing_sign * new_gap),
            );
            result[Negative] += repair[Negative];
            result[Positive] += repair[Positive];
            result
        };
        // notice that the order is different to the remainder match:
        // we construct from the opposite end to the packing sign, such that with a positive sign we construct left-to-right
        match packing_sign {
            Positive => extents
                .into_iter()
                .zip(repairs)
                .map(construct_bound)
                .collect_vec(),
            Negative => {
                let mut result = extents
                    .into_iter()
                    .zip(repairs)
                    .rev()
                    .map(construct_bound)
                    .collect_vec();
                result.reverse();
                result
            }
        }
    }

    pub(crate) fn resize_area(
        &mut self,
        target: Area,
        axis: Axis,
        affected_bounds: Option<AxisBounds>,
        desired_bounds: AxisBounds,
        old_gap_tax: Option<u16>,
        packing_tiebreaker: Sign,
    ) {
        self.resize_segmented_area(
            &self.to(target).to_segmented(axis),
            affected_bounds,
            desired_bounds,
            old_gap_tax,
            packing_tiebreaker,
        );
    }

    // fn segment_spliced<'a>(&'a mut self, target: Area, axis: Axis) -> SegmentedArea {
    //     let target = self.to(target);
    //     let mut segments = Vec::new();
    //
    //     let [parallel_neg, parallel_pos] = axis.to_cardinals();
    //     let [cross_neg, cross_pos] = (!axis).to_cardinals();
    //
    //     let mapper = |mut caret: Qry<'a, Caret<Tile>>| {
    //         caret.direction = parallel_pos;
    //         (caret, caret.bounds().side_location)
    //     };
    //
    //     let mut neg_iter = target.to_side(cross_neg).into_iter().map(mapper).peekable();
    //     let mut pos_iter = target.to_side(cross_pos).into_iter().map(mapper).peekable();
    //
    //     let mut cur_neg = Line::new(Tile(Uuid::nil()), Tile(Uuid::nil()), WEST);
    //     let mut cur_pos = cur_neg;
    //
    //     let mut cur_neg_location = i32::MIN;
    //     let mut cur_pos_location = i32::MIN;
    //
    //     fn scan_side<'a, F>(
    //         cur: &mut Line,
    //         own_iter: &mut Peekable<Map<line::Iter<'a>, F>>,
    //         own_location: &mut i32,
    //         other_location: i32,
    //         other_finished: bool,
    //         line_dir: Cardinal,
    //     ) where
    //         F: Fn(Qry<'a, Caret<Tile>>) -> (Qry<'a, Caret<Tile>>, i32),
    //     {
    //         if (*own_location <= other_location || other_finished)
    //             && let Some(first) = own_iter.next()
    //         {
    //             let start = first.0;
    //             let end;
    //             (end, *own_location) = own_iter
    //                 .peeking_take_while(|(_, location)| location <= &other_location)
    //                 .last()
    //                 .unwrap_or(first);
    //             *cur = Line::new(start.node, end.node, line_dir);
    //         }
    //     };
    //     while neg_iter.peek().is_some() || pos_iter.peek().is_some() {
    //         let neg_finished = neg_iter.peek().is_none();
    //         let pos_finished = pos_iter.peek().is_none();
    //         let old_neg_location = cur_neg_location;
    //         let old_pos_location = cur_pos_location;
    //         scan_side(
    //             &mut cur_neg,
    //             &mut neg_iter,
    //             &mut cur_neg_location,
    //             old_pos_location,
    //             pos_finished,
    //             cross_neg,
    //         );
    //         scan_side(
    //             &mut cur_pos,
    //             &mut pos_iter,
    //             &mut cur_pos_location,
    //             old_neg_location,
    //             neg_finished,
    //             cross_pos,
    //         );
    //
    //         segments.push(Area::from_lines(cur_neg, cur_pos));
    //     }
    //
    //     SegmentedArea::new(segments, axis)
    // }

    pub(crate) fn resize_segmented_area(
        &mut self,
        target: &SegmentedArea,
        mut affected_bounds: Option<AxisBounds>,
        desired_bounds: AxisBounds,
        old_gap_tax: Option<u16>,
        packing_direction: Sign,
    ) {
        // todo: this should really return a vec of affected nodes; unpacking the submethods to facilitate that probably isn't worthwhile though - stack overflow isn't a concern.
        if let Some(tile) = self.to(target.area()).to_singular() {
            self.resize_node(
                tile.0,
                target.axis,
                affected_bounds,
                desired_bounds,
                old_gap_tax,
                packing_direction,
            );
            return;
        }

        // debug_assert!({
        //     let area = self.to(target.area());
        //     area.has_valid_bounds()
        //         && Sign::ALL.into_iter().all(|sign| {
        //             area.to_side(Cardinal::new(!target.axis, sign))
        //                 .is_connected()
        //         })
        // });

        // default to the inner bounds
        let affected_bounds =
            affected_bounds.unwrap_or_else(|| self.to(target.area()).bounds()[target.axis]);
        let new_segment_bounds = self.compute_segment_bounds(
            target,
            affected_bounds,
            desired_bounds,
            old_gap_tax,
            packing_direction,
        );

        if target.segments.len() > 1 {
            // normal behaviour for cleanly divisible regions

            for (segment, segment_bounds) in target.segments.iter().zip(new_segment_bounds) {
                for cross_segment in self
                    .to(*segment)
                    .to_segments(!target.axis)
                    .keys()
                    .collect::<Vec<_>>()
                {
                    let subcontainer = self.to(cross_segment).to_segmented(target.axis);
                    self.resize_segmented_area(
                        &subcontainer,
                        Some(affected_bounds), // todo: decide if this should be recursively passed.
                        segment_bounds,
                        old_gap_tax,
                        packing_direction,
                    );
                }
            }
        } else {
            // we might still be in normal mode if the cross-axis is neatly segmentable
            let cross_segments = self
                .to(target.segments[0])
                .to_segments(!target.axis)
                .keys()
                .collect::<Vec<_>>();
            if cross_segments.len() > 1 {
                for cross_segment in cross_segments {
                    let subcontainer = self.to(cross_segment).to_segmented(target.axis);
                    self.resize_segmented_area(
                        &subcontainer,
                        Some(affected_bounds),
                        new_segment_bounds[0],
                        old_gap_tax,
                        packing_direction,
                    );
                }
            } else {
                // uh oh, not naturally segmentable.

                // todo: a backtracking dfs graph traversal would allow computation of actual lengths including gaps followed by accurate computation.
                //  it would also potentially alleviate the queue.
                //  this would make it a more general solution than the segmentation algorithm.
                //  I think there is a rust lib somewhere that provides nice tree traversal helpers, too.

                // todo: how does repair factor into this?
                let area = self.to(target.segments[0]);
                let new_gap = area.to_surface().gap() as i32;
                let affected_bounds = area.outer_bounds()[target.axis].clamp(&affected_bounds);
                let old_target_size = affected_bounds.extent();
                let new_target_size = desired_bounds.extent();


                let scale = new_target_size as f64 / old_target_size as f64;

                let start_side = Cardinal::new(target.axis, !packing_direction);
                let end_side = !start_side;
                let global_limit = desired_bounds[packing_direction];
                // todo: I think this might need to be a priority queue, prioritising by planned start location and then by current end.
                //  We can probably use AxisBounds as a key object, but we'll need to potentially shift the end location when inserting.
                // <Tile, fixed_start_location>
                let mut expanded: HashMap<Tile, i32> = self
                    .to(target.segments[0].side(start_side))
                    .into_iter()
                    .map(|caret| (caret.node, desired_bounds[!packing_direction]))
                    .collect();
                let mut queue: VecDeque<Tile> = expanded.keys().copied().collect();

                let end = self
                    .to(target.segments[0].side(Cardinal::new(target.axis, packing_direction)))
                    .into_iter()
                    .map(|caret| caret.node)
                    .collect::<HashSet<_>>();

                while let Some(tile) = queue.pop_front() {
                    let start_location = expanded[&tile];
                    if end.contains(&tile) {
                        let bounds_mut = &mut self.bounds.get_mut(tile.as_ref()).unwrap()[target.axis];
                        bounds_mut[!packing_direction] = start_location;
                        bounds_mut[packing_direction] = global_limit;
                    } else {
                        let neighbours = self
                            .to(tile)
                            .to_side(end_side)
                            .to_neighbours();

                        let neighbour_start = neighbours.into_iter().filter_map(|caret| expanded.get(&caret.node).copied())
                            .min_by_key(|&fixed_start| packing_direction * fixed_start);
                        let limit = neighbour_start
                            .unwrap_or(global_limit);

                        debug_assert_eq!((!packing_direction).select(start_location, limit), start_location); // todo: the priority queue will make this more sound

                        let original = self.to(tile).bounds()[target.axis];
                        let clamped = original.clamp(&affected_bounds);
                        let repair = AxisBounds::new(
                            original[Negative] - clamped[Negative],
                            original[Positive] - clamped[Positive],
                        );

                        let extent = clamped.extent() as f64;
                        // todo: notably gap taxing is not nearly as fair in this crude version
                        let end_location = packing_direction.select(
                            start_location,
                            neighbour_start.map(|neighbour_start| neighbour_start - (packing_direction * new_gap))
                                .unwrap_or_else(|| (!packing_direction).select(limit, start_location + (extent * scale) as i32))
                        );

                        let neighbour_start = neighbour_start.unwrap_or_else(|| (!packing_direction).select(limit, end_location + (packing_direction * new_gap)));

                        for neighbour in neighbours.into_iter() {
                            if !expanded.contains_key(&neighbour.node) {
                                queue.push_back(neighbour.node);
                                expanded.insert(neighbour.node, neighbour_start);
                            }
                        }

                        let bounds_mut = &mut self.bounds.get_mut(tile.as_ref()).unwrap()[target.axis];
                        bounds_mut[!packing_direction] = start_location + repair[!packing_direction];
                        bounds_mut[packing_direction] = end_location + repair[packing_direction];
                    }
                }
            }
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
