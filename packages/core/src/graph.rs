use crate::area::AreaQuery;
use crate::caret::{Caret, CaretQuery};
use crate::command::transform::SegmentedArea;
use crate::geometry::{
    AreaBounds, Axis, Axis::*, AxisBounds, BoundsAlignment, Cardinal, Sign, Sign::*,
};
use crate::iter::QueryIter;
use crate::key::QueryKey;
use crate::line::Line;
use crate::links::{LinkQuery, Neighbours, SentinelLinks};
use crate::node::{CanonNode, Node, NodeQuery};
use crate::query::{ElementInformation, ElementInformation1D, ElementInformation2D, ElementKind, GraphQuery, GroupInformation, Query};
use crate::surface::{Surface, SurfaceQuery};
use crate::tile::Tile;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::collections::hash_map::Keys;
use std::fmt::Debug;
use std::ops::{Deref, Index, IndexMut};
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
    /// inter_surface_neighbours are the neighbourhoods between surfaces, and therefore face outwards.
    pub(crate) surface_neighbourhoods: HashMap<Uuid, NeighbourhoodGroup>,

    /// these are the connections from a surface to its interior tiles. Unlike other neighbourhoods these links are strictly one way: from the surface to the outermost tiles.
    /// this provides type differentiation to help mitigate bugs/confusion between normal tile connections and the outer edge. In general, e.g. due to gaps, we can't rely on the reachabilty through e.g. normal caret peek so on the whole it causes more harm than good to mingle them.
    pub(crate) sentinel_neighbourhoods: HashMap<Uuid, NeighbourhoodGroup>,
}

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

    /// low-level resizing is always done with one side fixed in place (only the non-anchored side actually moves)
    pub(crate) fn transform_node(
        &mut self,
        node_id: Uuid,
        axis: Axis,
        new_bounds: AxisBounds,
        packing_tiebreaker: Sign,
    ) {
        self.bounds.get_mut(&node_id).unwrap()[axis] = new_bounds;
        let node = Query::new(self, Node(node_id));
        if node.kind() == ElementKind::Surface && let Some(interior) = Query::<Surface>::from(node).to_interior() {
            self.transform_area(
                &interior.to_segmented(axis),
                new_bounds,
                packing_tiebreaker,
            );
        }
    }

    pub(crate) fn transform_area(
        &mut self,
        container: &SegmentedArea,
        new_bounds: AxisBounds,
        packing_tiebreaker: Sign,
    ) {
        if let Ok(node) = Node::try_from(container.area()) {
            self.transform_node(node.0, container.axis, new_bounds, packing_tiebreaker);
            return;
        }

        // todo: move this into a query maybe?
        let new_segment_bounds = if container.segments.len() == 1 {
            vec![new_bounds]
        } else {
            let old_container_bounds = Query::new(self, container.area()).bounds()[container.axis];
            let old_container_size = old_container_bounds.extent();
            let new_container_size = new_bounds.extent();
            let (mut result, repairs): (Vec<AxisBounds>, Vec<AxisBounds>) = container
                .segments
                .iter()
                .map(|&segment| {
                    let original = Query::new(self, segment).bounds()[container.axis];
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

            let next_origin = new_bounds[Negative];

            for segment_bounds in result.iter_mut() {
                let size = segment_bounds.extent();
                segment_bounds[Negative] = next_origin;
                segment_bounds[Positive] = next_origin + size;
            }

            for (segment_bounds, repair) in result.iter_mut().zip(repairs) {
                segment_bounds[Negative] += repair[Negative];
                segment_bounds[Positive] += repair[Positive];
            }

            result
        };

        for (segment, segment_bounds) in container.segments.iter().zip(new_segment_bounds) {
            for cross_segment in Query::new(self, *segment)
                .to_segments(!container.axis)
                .collect::<Vec<_>>()
            {
                let subcontainer = Query::new(self, cross_segment).to_segmented(container.axis);
                self.transform_area(&subcontainer, segment_bounds, packing_tiebreaker);
            }
        }
    }

    fn find_insertion_index<'a, N>(&'a self, destination: &'a [Uuid], target: Caret<N>) -> Option<usize>
    where
        N: CanonNode + AsRef<Uuid> + From<Uuid>,
        Query<'a, Caret<N>>: CaretQuery<'a, N> + Deref<Target=Caret<N>>
    {
        if !destination.into_iter().any(|id| id == target.node.as_ref()) {
            let target = Query::new(self, target);
            Some(
                destination
                    .into_iter()
                    .position(|sib| Query::new(self, Caret::new(N::from(*sib), target.side)) < target)
                    .unwrap_or(destination.len()),
            )
        } else {
            None
        }
    }

    fn link<N>(&mut self, a: Caret<N>, b: Caret<N>)
    where
        N: CanonNode,
        for<'a> Query<'a, Neighbours<N>>: LinkQuery<'a>,
        Self: NeighbourIndexMut<Neighbours<N>>,
    {
        debug_assert_ne!(a.node, b.node);

        if let Some(index) = self.find_insertion_index(Query::new(self, Neighbours(a)).items(), b) {
            self.neighbours_mut(Neighbours(a)).insert(index, b.node.into());
        }

        if let Some(index) = self.find_insertion_index(Query::new(self, Neighbours(b)).items(), a) {
            self.neighbours_mut(Neighbours(b)).insert(index, a.node.into());
        }
    }

    fn unlink<N>(&mut self, a:Caret<N>, b: Caret<N>)
    where
        N: CanonNode,
        Self: NeighbourIndexMut<Neighbours<N>>,
    {
        debug_assert_ne!(a.node.as_ref(), b.node.as_ref());
        self.neighbours_mut(Neighbours(a)).retain(|id| id != b.node.as_ref());
        self.neighbours_mut(Neighbours(b)).retain(|id| id != a.node.as_ref());
    }

    pub(crate) fn replace_sentinels(&mut self, sentinel: Caret<Surface>, replacement: Line) {
        let mut replacements: Vec<Uuid> = Query::new(self, replacement).into_iter().map(|caret| caret.node.0).collect();
        let links = self.neighbours_mut(SentinelLinks(sentinel));
        std::mem::swap(links, &mut replacements);
    }

    pub(crate) fn link_sentinel(&mut self, sentinel: Caret<Surface>, target: Tile) {
        let key = SentinelLinks(sentinel);
        let mut target = Caret::new(target, sentinel.side);
        if let Some(index) = self.find_insertion_index(Query::new(self, key).items(), target) {
            self.neighbours_mut(key).insert(index, target.node.into());
        }
    }

    pub(crate) fn unlink_sentinel(&mut self, sentinel: Caret<Surface>, target: Tile) {
        self.neighbours_mut(SentinelLinks(sentinel)).retain(|id| id != target.as_ref());
    }

    pub(crate) fn replace_neighbours(&mut self, target: Line, replacement: Line) {
        debug_assert!(Query::new(self, target).is_connected());
        debug_assert!(Query::new(self, replacement).is_connected());
        let target = Query::new(self, target);

        let targets: Vec<_> = target.into_iter().map(|c| *c).collect();

        let opposites: Vec<_> = targets
            .iter()
            .flat_map(|&caret| {
                Query::new(self, Neighbours(caret))
                    .into_iter()
                    .map(|query| *query)
            })
            .collect();

        let (full_replacement_bounds, replacements) = {
            let replacement = Query::new(self, replacement);
            (
                replacement.bounds().axis_bounds,
                replacement.into_iter().map(|c| *c).collect::<Vec<_>>(),
            )
        };

        // sentinels are special and connect on the same side as where they are located.
        let opposing_side = !target.side;

        let target = *target;

        // println!("targ: {:?}", targets);
        // println!("op: {:?}", opposites);
        // println!("rep: {:?}", replacements);

        for &target_caret in &targets {
            for &opposing_id in &opposites {
                let opposing_caret = Caret::new(opposing_id, opposing_side);
                let opposing_bounds = Query::new(self, opposing_caret).bounds().axis_bounds;
                match full_replacement_bounds.alignment(&opposing_bounds) {
                    BoundsAlignment::Before | BoundsAlignment::After => {}
                    _ => {
                        self.unlink(target_caret, opposing_caret);
                    }
                }
            }
        }

        // sentinels are also special in that they don't connect to each other
        if target != replacement {
            for original_caret in targets {
                let original_bounds = Query::new(self, original_caret).bounds().axis_bounds;

                for &replacement_caret in &replacements {
                    let replacement_bounds =
                        Query::new(self, replacement_caret).bounds().axis_bounds;
                    match replacement_bounds.alignment(&original_bounds) {
                        BoundsAlignment::Before | BoundsAlignment::After => {}
                        _ => {
                            self.link(
                                original_caret,
                                replacement_caret,
                            );
                        }
                    }
                }
            }
        }
    }

    /// note: the replacements are attached to the scope, since it's possible that at this stage the scope has no opposites yet
    pub(crate) fn update_connections(&mut self, target: Line) {
        let target = Query::new(self, target);
        let targets: Vec<_> = target.into_iter().map(|c| *c).collect();

        let opposites: Vec<_> = targets
            .iter()
            .flat_map(|&caret| {
                Query::new(self, Neighbours(caret))
                    .into_iter()
                    .map(|query| *query)
            })
            .collect();

        println!("source: {:?}", *target);

        println!("targ: {:?}", targets);
        println!("op: {:?}", opposites);

        // sentinels are special and connect on the same side as where they are located.
        let opposing_side = !target.side;

        for target_caret in targets {
            let target_bounds = Query::new(self, target_caret).bounds().axis_bounds;
            for &opposing_id in &opposites {
                let opposing_caret = Caret::new(opposing_id, opposing_side);
                let opposing_bounds = Query::new(self, opposing_caret).bounds().axis_bounds;
                self.unlink(target_caret, opposing_caret);
                if !matches!(target_bounds.alignment(&opposing_bounds), BoundsAlignment::Before | BoundsAlignment::After)
                {
                    self.link(target_caret, opposing_caret);
                }
            }
        }
    }

    pub fn iter(&self) -> QueryIter<Node, Uuid, Keys<Uuid, AreaBounds>> {
        QueryIter::new(self, self.bounds.keys())
    }
}

impl<'a> IntoIterator for &'a Graph {
    type Item = Query<'a, Node>;
    /// Note: The type of the inner iter should not be considered stable information
    type IntoIter = QueryIter<'a, Node, Uuid, Keys<'a, Uuid, AreaBounds>>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// a mirror of the index trait specifically to facilitate neighbourhood queries.
/// Don't want to make it public because I don't want to expose the implementation details of the graph other than through queries.
trait NeighbourIndexMut<Idx>
where
    Idx: QueryKey
{
    fn neighbours_mut(&mut self, index: Idx) -> &mut Vec<Uuid>;
}

impl NeighbourIndexMut<Neighbours<Tile>> for Graph {
    fn neighbours_mut(&mut self, index: Neighbours<Tile>) -> &mut Vec<Uuid> {
        &mut self.tile_neighbourhoods.get_mut(index.0.node.as_ref()).unwrap()[index.0.side]
    }
}

impl NeighbourIndexMut<Neighbours<Surface>> for Graph {
    fn neighbours_mut(&mut self, index: Neighbours<Surface>) -> &mut Vec<Uuid> {
        &mut self.surface_neighbourhoods.get_mut(index.0.node.as_ref()).unwrap()[index.0.side]
    }
}

impl NeighbourIndexMut<SentinelLinks> for Graph {
    fn neighbours_mut(&mut self, index: SentinelLinks) -> &mut Vec<Uuid> {
        &mut self.sentinel_neighbourhoods.get_mut(index.0.node.as_ref()).unwrap()[index.0.side]
    }
}
