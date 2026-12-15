use crate::coord::Coord;
use crate::error::{KeyedError, KeyedSnafu};
use crate::manager::TileManager;
use crate::{prelude::*, Area, Axis, Cardinal, Caret, Graph, Node, Qry, Sign::*, UncheckedCommandExecutor};
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, Snafu};
use std::collections::HashMap;
use std::fmt::{Debug, Display};
use std::ops::Deref;
use itertools::Itertools;
use uuid::Uuid;

#[derive(Clone, Serialize, Deserialize, Shorthand)]
#[fmt("@{caret:?}:{area:?}")]
pub struct Selection {
    pub caret: Caret<Node>,
    pub area: Option<Area>,
}

impl Selection {
    pub fn effective_area(&self) -> Option<Area> {
        self.area.or_else(|| match self.caret.node {
            Node::Tile(tile) => Some(tile.into()),
            Node::Surface(_) => None,
        })
    }
}

#[derive(Copy, Clone, Serialize, Deserialize, Shorthand)]
#[fmt("{coord:?}.{axis:?}")]
pub struct HistoryCursor {
    pub coord: Coord,
    pub axis: Axis,
}

pub struct FocusNavigator<'a> {
    graph: &'a Graph,
    selection: &'a mut Option<Selection>,
    cursors: &'a mut HashMap<Uuid, HistoryCursor>,
}

/// Nothing is focused
#[derive(Debug, Snafu)]
#[snafu(visibility(pub(crate)))]
pub struct NoFocusError;

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("Focus({:?})")]
pub struct Focus<K>(pub K);

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("@")]
pub struct Current;

impl UncheckedCommandExecutor<Focus<Caret<Node>>> for TileManager {
    type Outcome = Caret<Node>;

    fn execute(&mut self, command: Focus<Caret<Node>>) -> Self::Outcome {
        self.navigate_or_set(command.0).set_target(command.0);
        command.0
    }
}

impl UncheckedCommandExecutor<Focus<Cardinal>> for TileManager {
    type Outcome = Option<Caret<Node>>;

    fn execute(&mut self, command: Focus<Cardinal>) -> Self::Outcome {
        let mut nav = self.try_navigate()?;
        nav.next(command.0);
        Some(*nav)
    }
}
impl <C, K, Q> KeyResolver<Focus<K>> for C
    where K: Copy + Display + Debug + 'static,
        Q: Copy,
        Self: KeyResolver<K, Resolved=Q>,
        for<'a> &'a Self: QueryFactory<Query<Q>:Into<Qry<'a, Caret<Node>>>>
{
    type Resolved = Focus<Caret<Node>>;

    type Error = KeyedError<Focus<K>, <Self as KeyResolver<K>>::Error>;

    fn resolve(&self, key: Focus<K>) -> Result<Self::Resolved, Self::Error> {
        Ok(Focus(*Into::<Qry<Caret<Node>>>::into(self.try_to(key.0).with_context(|_| KeyedSnafu { key })?)))
    }
}

impl KeyResolver<Focus<Coord>> for TileManager {
    type Resolved = Focus<Caret<Node>>;

    type Error = KeyedError<Focus<Coord>, <Self as KeyResolver<Coord>>::Error>;

    fn resolve(&self, key: Focus<Coord>) -> Result<Self::Resolved, Self::Error> {
        Ok(Focus(
            *self
                .try_to(key.0)
                .with_context(|_| KeyedSnafu { key })?
                .to_closest_side(key.0),
        ))
    }
}

impl KeyResolver<Focus<Cardinal>> for TileManager {
    type Resolved = Focus<Cardinal>;

    type Error = KeyedError<Focus<Cardinal>, <Self as KeyResolver<Current>>::Error>;

    fn resolve(&self, key: Focus<Cardinal>) -> Result<Self::Resolved, Self::Error> {
        self.resolve(Current).with_context(|_| KeyedSnafu { key })?;
        Ok(key)
    }
}


/// The navigator does it's best to stick to facilitate navigating tiles in a stable and minimal fashion.
/// When focusing directionally, it will stick to any gutter it is already in if possible for that direction.
/// Otherwise, it will look for the neighbour in the given direction that is closest (via the center Coord).
/// If that neighbour is the containing surface, it will try to move to the next surface over. If that succeeds, it will try to check for a similarly nearest tile inside that surface.
/// When moving outside of a gutter, the resulting Elm<Caret<Tile>, Caret<Surface>> will always be on the side facing opposite the requested direction.
/// It also maintains miminal single-axis history to ensure these movements are reversible.
///
/// Note: the navigator is a short-lived controller that wraps an internal state and an immutable graph reference, so that said graph reference can be freely released.
/// todo: this may potentially manage shrinking and expanding selection gutters about the focus in future
impl<'a> FocusNavigator<'a> {
    pub fn active_cursor(&self) -> &HistoryCursor {
        &self.cursors[self.graph.to(**self).to_surface().as_ref()]
    }

    pub fn new(manager: &'a mut TileManager) -> Self {
        let TileManager {
            graph,
            selection,
            cursors,
            ..
        } = manager;
        Self {
            graph,
            selection,
            cursors,
        }
    }
}

impl Deref for FocusNavigator<'_> {
    type Target = Caret<Node>;

    fn deref(&self) -> &Self::Target {
        &self.selection.as_ref().unwrap().caret
    }
}

impl Navigation for FocusNavigator<'_> {
    type Direction = Cardinal;
    fn peek(&self, direction: Cardinal) -> Option<Caret<Node>> {
        let mut current = self.graph.to(**self);
        let old_side = current.side;
        let cursor = self.active_cursor();
        let historical_location = cursor.coord[!direction.axis];

        match current.variants() {
            Node::Tile(current) if direction.axis != old_side.axis
                && let Some(result) = current.peek(direction.sign) => Some(result.into()),
            Node::Surface(current) if direction.axis == old_side.axis && direction.sign == !old_side.sign && let Some(line) = current.to_interior() => {
                line.into_iter()
                    .min_by_key(|caret| caret.bounds().axis_bounds.distance_to(historical_location))
                    .map(|qry| *qry.wrap())
            },
            _ => {
                let candidates = {
                    let prelims = match current.variants() {
                        Node::Tile(current) => {
                            let tiles = current.to_node().to_side(direction).to_neighbours();
                            if !tiles.is_empty() {
                                tiles.wrap()
                            } else {
                                current
                                    .to_surface()
                                    .to_side(current.side)
                                    .to_neighbours()
                                    .wrap()
                            }
                        }
                        Node::Surface(current) => current.to_neighbours().wrap(),
                    };
                    match prelims.variants() {
                        Node::Surface(surfaces)
                        if let Some(next_surface) = surfaces.into_iter().min_by_key(|caret| {
                            caret.bounds().axis_bounds.distance_to(historical_location)
                        }) =>
                            {
                                let distant = next_surface.to_sentinel_links();
                                if distant.is_empty() {
                                    prelims.wrap()
                                } else {
                                    distant.wrap()
                                }
                            }
                        _ => prelims.wrap(),
                    }
                };
                candidates
                    .into_iter()
                    .min_by_key(|caret| caret.bounds().axis_bounds.distance_to(historical_location))
                    .map(|qry| *qry)
                    .or_else(||Caret::new(current.node, direction).into())
            }
        }
    }
}

impl CaretNavigationMut<Node> for FocusNavigator<'_> {
    fn set_node(&mut self, node: Node) {
        self.set_target(Caret::new(node, self.side))
    }

    fn set_side(&mut self, side: Cardinal) {
        self.set_target(Caret::new(self.node, side))
    }
}

impl NavigationMut for FocusNavigator<'_> {
    /// Returns none if there is no neighbour to focus in the given direction
    /// Note: if the result is none, the current focus is unchanged
    fn next(&mut self, direction: Cardinal) -> Option<&mut Self> {
        // for now, we try not to assume that the state memory is up to date
        // we'll have to decide whether or not to deliberately clean it after operations but for now it is relatively safer to do a check
        // also this draft doesn't currently account for content swapping, which would probably be supported by mapping layer instead of managing more complex graph manipulations
        // for that we will probably need id type parameterisation for Elm<Caret<Tile>, Caret<Surface>>s, e.g. with a newtype for outer ids, and have outer ids be what is stored in the nav state.
        let target = self.peek(direction)?;
        *self.selection = Some(Selection {
            caret: target,
            area: match target.node {
                Node::Tile(tile) => Some(tile.into()),
                Node::Surface(_) => None,
            },
        });
        // this is the history for the new target now!
        let target = self.graph.to(target);
        let target_surface_id = *target.to_surface();
        let bounds = target.bounds();
        if let Some(cursor) = self.cursors.get_mut(target_surface_id.as_ref()) {
            if target.side.axis != direction.axis {
                cursor.coord[!target.side.axis] = bounds.axis_bounds.center();
            }
            cursor.coord[target.side.axis] = bounds.side_location;
            cursor.axis = target.side.axis;
        } else {
            let axis = target.side.axis;
            let mut location = Coord::default();
            location[axis] = bounds.axis_bounds.center();
            location[!axis] = bounds.side_location;
            self.cursors.insert(
                target_surface_id.0,
                HistoryCursor {
                    coord: location,
                    axis,
                },
            );
        }

        Some(self)
    }

    /// This allows arbitrary updates to the focus.
    /// Always clears the history
    fn set_target(&mut self, target: Caret<Node>) {
        if self.selection.is_none() || target != **self {
            *self.selection = Some(Selection {
                caret: target,
                area: match target.node {
                    Node::Tile(tile) => Some(tile.into()),
                    Node::Surface(_) => None,
                },
            });
            let target = self.graph.to(target);
            let bounds = target.bounds();
            let surface_id = *target.to_surface();
            let axis = target.side.axis;
            let mut location = Coord::default();
            location[!axis] = bounds.axis_bounds.center();
            location[axis] = bounds.side_location;
            self.cursors.insert(
                surface_id.0,
                HistoryCursor {
                    coord: location,
                    axis,
                },
            );
        }
    }
}
