use crate::caret::Caret;
use crate::geometry::{AreaBounds, Axis, Axis::*, AxisBounds, Cardinal, Sign, Sign::*};
use crate::iter::{IterableQuery, QueryIterExt};

use crate::Area;
use crate::cardinal_data::CardinalData;
use crate::caret::CaretQuery;
use crate::line::Line;
use crate::links::{LinksQuery, Neighbours, SentinelLinks};
use crate::node::{Node, NodeKey};
use crate::query::{BoundedInformation, GroupInformation, Qry, Qryz, QueryFactory, SidedQuery};
use crate::surface::{InteriorQuery, Surface, SurfaceInformation, SurfaceQuery};
use crate::tile::Tile;
use crate::variants::ToVariantsQuery;
use itertools::Itertools;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::ops::Deref;
use uuid::Uuid;

pub(crate) type NeighbourhoodGroup = CardinalData<Vec<Uuid>>;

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
        start_sign: Sign,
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
            self.resize_area(*interior, axis, None, desired_bounds, old_gap, start_sign);
        }
    }

    pub(crate) fn resize_area(
        &mut self,
        target: Area,
        axis: Axis,
        affected_bounds: Option<AxisBounds>,
        desired_bounds: AxisBounds,
        old_gap: Option<u16>,
        start_sign: Sign,
    ) -> impl Iterator<Item=Tile> {
        let target = self.to(target);
        debug_assert!(target.has_valid_bounds());
        debug_assert!(
            target
                .to_side(Cardinal::new(!axis, Negative))
                .is_connected()
        );
        debug_assert!(
            target
                .to_side(Cardinal::new(!axis, Positive))
                .is_connected()
        );

        // default to the inner bounds
        let affected_bounds = target.outer_bounds()[axis]
            .clamp(&affected_bounds.unwrap_or_else(|| target.bounds()[axis]));

        // this implementation combines a backtracking dfs with a forward tracking dfs to provide a scaling algorithm that works for both grid and non-grid areas
        // the first dfs determines the number of gaps and the second computes the new geometry, preserving the already-adjusted geometry of any nodes that have already been updated.
        // it can be recombined into a single backtracking DFS but that should go in the opposite direction,
        // so that the end corresponding to the packing direction consistently covers any slack/imprecision in the new geometry
        let new_gap = target.to_surface().gap();
        let old_gap = old_gap.unwrap_or(new_gap);
        let old_target_size = affected_bounds.extent() as usize;
        let new_target_size = desired_bounds.extent() as usize;

        let start_dir = Cardinal::new(axis, start_sign);
        let end_dir = !start_dir;

        let desired_start = desired_bounds[start_sign];
        let desired_end = desired_bounds[!start_sign];

        let mut exterior: CardinalData<HashSet<_>> = Default::default();
        for dir in Cardinal::ALL {
            exterior[dir] = target
                .to_side(dir)
                .into_iter()
                .map(|caret| caret.node)
                .collect();
        }

        /// A simple ticketing system that batches a caret together with all of it's siblings (in a given range).
        /// The lines themselves aren't actually processed, we only need to merge the processing of carets that belong in the same line by giving them an id.
        /// Note: reading the lines is not enough, for now at least we do need to use graph traversal to be able to reach all of the lines in the correct order.
        let mut ticket_counter = 0usize;
        let mut line_tickets = HashMap::<Caret<Tile>, usize>::new();

        // HashMap<Tile, (gap_count, repair)>
        let mut node_gaps: HashMap<Tile, usize> = HashMap::new();

        let start: Vec<Tile> = target
            .to_side(start_dir)
            .into_iter()
            .map(|caret| caret.node)
            .collect();

        // we want the resize algorithm to be stable, so start by building the ordered vec, and then subsequently turn it into a roots hashset.
        // Vec<(Tile, Option(gap_count))>
        let mut resize_stack: Vec<(Tile, Option<usize>)> =
            start.iter().map(|&tile| (tile, Some(0usize))).collect();

        let mut visited = HashSet::new();

        // effectively a HashMap<usize, Option<side_location>>
        let mut line_locations: Vec<Option<i32>> = Vec::new();

        resize_stack.sort_by_cached_key(|&(tile, _)| self.to(tile).bounds()[axis][!start_sign]);

        // first compute new locations for each of the distinct lines along the resize axis
        // to prevent nodes getting hemmed in between other already solved nodes
        // we want to order the dfs to expand the end-most path first (based on the node's original end-sided location)

        // todo: I think there are potential scenarios where out-of-area children are being muted during the resize expansion, e.g. due to left/right issues.

        while let Some((tile, gap_count)) = resize_stack.last_mut() {
            let tile = *tile;
            let children = self.to(tile).to_side(end_dir).to_neighbours();
            let is_leaf = exterior[end_dir].contains(&tile);
            if !is_leaf && let Some(mut gap_count) = gap_count.take() {
                gap_count += 1;
                let mut novel_children: Vec<Tile> = children
                    .into_iter()
                    .map(|caret| caret.node)
                    .filter(|child| !visited.contains(child))
                    .collect();
                novel_children
                    .sort_by_cached_key(|&child| self.to(child).bounds()[axis][!start_sign]);
                for child in novel_children {
                    visited.insert(child);
                    resize_stack.push((child, Some(gap_count)))
                }
            } else {
                let gap_count = if is_leaf {
                    gap_count.unwrap()
                } else {
                    children
                        .into_iter()
                        .map(|caret| node_gaps[&caret.node])
                        .max()
                        .unwrap()
                };

                node_gaps.insert(tile, gap_count);

                // map the node's sides onto unique tickets for lines which are what we're actually storing positions for

                let [start_ticket, end_ticket] =
                    [start_dir, end_dir].map(|dir| {
                        let caret = tile.side(dir);
                        if let Some(&ticket) = line_tickets.get(&caret) {
                            ticket
                        } else {
                            let ticket = ticket_counter;
                            ticket_counter += 1;

                            line_tickets.insert(caret, ticket);
                            line_locations.push(None);

                            let caret = self.to(caret);
                            for sign in Sign::ALL {
                                let directed_exterior = &exterior[Cardinal::new(!axis, sign)];
                                if !directed_exterior.contains(&caret.node) {
                                    for sib in caret.to_siblings(sign).keys().take_while_inclusive(
                                        |caret| !directed_exterior.contains(&caret.node),
                                    ) {
                                        line_tickets.insert(sib, ticket);
                                    }
                                }
                            }
                            ticket
                        }
                    });

                let end_location = if let Some(location) = line_locations[end_ticket] {
                    location
                } else {
                    let location = if is_leaf {
                        desired_end
                    } else {
                        (!start_sign).select(
                            desired_start,
                            line_locations
                                [line_tickets[children.into_iter().next().unwrap().deref()]]
                            .unwrap()
                                + (start_sign * new_gap as i32),
                        )
                    };
                    *line_locations[end_ticket].insert(location)
                };

                // !visited.contains() implies we are one of the roots of this dfs
                let start_location = *line_locations[start_ticket].get_or_insert_with(|| {
                    if !visited.contains(&tile) {
                        desired_start
                    } else {
                        let original = self.to(tile).bounds()[axis];
                        let clamped = original.clamp(&affected_bounds);
                        let old_extent = clamped.extent() as f64;
                        let old_tax = gap_count * old_gap as usize;
                        let new_tax = gap_count * new_gap as usize;
                        let new_space = new_target_size.saturating_sub(new_tax);
                        let old_space = old_target_size.saturating_sub(old_tax);

                        let new_extent = if old_space == 0 {
                            if gap_count == 0 {
                                new_space as i32
                            } else {
                                (new_space as f64 / (gap_count + 1) as f64).round() as i32
                            }
                        } else {
                            let old_space = old_target_size - old_tax;
                            let scale = new_space as f64 / old_space as f64;
                            (old_extent * scale).round() as i32
                        };

                        (!start_sign)
                            .select(desired_start, end_location + (start_sign * new_extent))
                    }
                });

                // assert that our local start and end are in bounds
                debug_assert_eq!(
                    desired_start,
                    start_sign.select(desired_start, start_location)
                );
                debug_assert_eq!(desired_end, (!start_sign).select(desired_end, end_location));

                // assert that our local start and end are correctly ordered
                debug_assert_eq!(
                    start_location,
                    start_sign.select(start_location, end_location)
                );
                debug_assert_eq!(
                    end_location,
                    (!start_sign).select(end_location, start_location)
                );

                resize_stack.pop();
            }
        }

        // next resize the tiles based on the positions we computed for associated lines
        for &tile in node_gaps.keys() {
            let original = self.to(tile).bounds()[axis];
            let clamped = original.clamp(&affected_bounds);
            let repair = AxisBounds::new(
                original[Negative] - clamped[Negative],
                original[Positive] - clamped[Positive],
            );

            let bounds_mut = &mut self.bounds.get_mut(tile.as_ref()).unwrap()[axis];

            for dir in axis.to_cardinals() {
                bounds_mut[dir.sign] =
                    line_locations[line_tickets[&tile.side(dir)]].unwrap() + repair[dir.sign];
            }
        }

        // finally, we need to refresh the interior cross-axis connections.

        line_tickets.clear();
        let refresh_dir = Cardinal::new(!axis, Positive);

        visited.clear();
        visited.extend(exterior[refresh_dir].iter().copied());

        let mut refresh_stack: Vec<_> = exterior[!refresh_dir]
            .iter()
            .copied()
            .filter(|tile| !visited.contains(tile))
            .collect();

        while let Some(tile) = refresh_stack.pop() {
            let own_caret = self.to(tile).to_side(refresh_dir);
            let children = own_caret.to_neighbours();
            // note: because the cross axis isn't neccessarily a clean line,
            // we need to filter for nodes that were confirmed to be inside the area during the traversal along the resize axis
            for child in children.into_iter().map(|caret| caret.node).filter(|child| node_gaps.contains_key(child) && visited.insert(*child)) {
                refresh_stack.push(child);
            }

            if !line_tickets.contains_key(own_caret.deref()) {
                let opp_caret = children.into_iter().next().unwrap();

                let [(own_neg, opp_neg), (own_pos, opp_pos)] = Sign::ALL.map(|sign| {
                    let directed_exterior = &exterior[Cardinal::new(axis, sign)];
                    (
                        own_caret
                            .to_siblings(sign)
                            .inclusive()
                            .keys()
                            .find_or_last(|sib| {
                                line_tickets.insert(*sib, ticket_counter);
                                directed_exterior.contains(&sib.node)
                            })
                            .unwrap()
                            .node,
                        opp_caret
                            .to_siblings(sign)
                            .inclusive()
                            .map(|caret| caret.node)
                            .find_or_last(|opp_tile| directed_exterior.contains(opp_tile))
                            .unwrap(),
                    )
                });

                self.refresh_tile_connections(
                    Line::new(own_neg, own_pos, own_caret.direction),
                    Line::new(opp_neg, opp_pos, opp_caret.direction),
                );

                ticket_counter += 1;
            }
        }

        node_gaps.into_keys()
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
