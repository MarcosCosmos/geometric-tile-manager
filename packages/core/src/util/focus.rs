use crate::util::coord::Coord;
use crate::util::manager::TileManager;
use crate::error::ValidationError;
use crate::{prelude::*, Sign::*, Cardinal, Axis, Caret, Graph, Node, Surface, UncheckedCommandExecutor};
use geotm_macros::{Shorthand, ValidationError};
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, Snafu};
use std::collections::HashMap;
use std::ops::Deref;
use uuid::Uuid;

#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct HistoryCursor {
    pub coord: Coord,
    pub axis: Axis,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FocusState {
    target: Option<Caret<Node>>,
    cursors: HashMap<Uuid, HistoryCursor>,
}

impl FocusState {
    pub fn new() -> Self {
        Self {
            target: None,
            cursors: HashMap::new(),
        }
    }

    pub fn current(&self) -> Option<Caret<Node>> {
        self.target
    }

    /// Checks if the current Elm<Caret<Tile>, Caret<Surface>> still exists in the graph, and sets it to none if not.
    /// Currently, this needs to be manually run after any nodes are removed, to prevent invalid and potentially panicked navigation.
    pub fn prune(&mut self, graph: &Graph) {
        self.target
            .take_if(|c| graph.resolve(*c.node.as_ref()).is_err());
        self.cursors
            .retain(|&id, _| graph.resolve(Surface(id)).is_ok());
    }

    /// returns none if there is no current focus
    pub fn try_navigate<'b>(&mut self, graph: &'b Graph) -> Option<FocusNavigator<'_, 'b>> {
        if self.target.is_some() {
            Some(FocusNavigator {
                state: self,
                context: graph,
            })
        } else {
            None
        }
    }


    pub fn navigate_or_set<'a, 'b>(
        &'a mut self,
        graph: &'b Graph,
        default: Caret<Node>,
    ) -> FocusNavigator<'a, 'b> {
        self.navigate_or_set_with(graph, |_| default)
    }

    pub fn navigate_or_set_with<'a, 'b, F>(
        &'a mut self,
        graph: &'b Graph,
        f: F,
    ) -> FocusNavigator<'a, 'b> where F: FnOnce(&Self) -> Caret<Node>  {
        if self.current().is_none() {
            let target = f(self);
            let mut nav = FocusNavigator {
                state: self,
                context: graph,
            };
            nav.set_target(target);
            nav
        } else {
            self.try_navigate(graph).unwrap()
        }
    }
}

impl Default for FocusState {
    fn default() -> Self {
        Self::new()
    }
}

pub struct FocusNavigator<'a, 'b> {
    state: &'a mut FocusState,
    context: &'b Graph,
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
impl<'a, 'b> FocusNavigator<'a, 'b> {
    pub fn active_cursor(&self) -> &HistoryCursor {
        &self.state.cursors[self.context.to(**self).to_surface().as_ref()]
    }
}

impl Deref for FocusNavigator<'_, '_> {
    type Target = Caret<Node>;

    fn deref(&self) -> &Self::Target {
        self.state.target.as_ref().unwrap()
    }
}

impl Navigation for FocusNavigator<'_, '_> {
    type Direction = Cardinal;
    fn peek(&self, direction: Cardinal) -> Option<Caret<Node>> {
        let current = self.context.to(**self);

        if let Node::Tile(current) = current.variants()
            && direction.axis != current.side.axis
            && let Some(result) = current.peek(direction.sign)
        {
            Some(result.into())
        } else {
            let cursor = self.active_cursor();
            let axis = direction.axis;
            let historical_location = cursor.coord[axis];
            let candidates = {
                let prelims = match current.variants() {
                    Node::Tile(current) => {
                        let tiles = current.to_neighbours();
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
                    _ => panic!("???"),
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
        }
    }
}

impl CaretNavigationMut<Node> for FocusNavigator<'_, '_> {
    fn set_node(&mut self, node: Node) {
        self.state.target.as_mut().unwrap().node = node;
    }

    fn set_side(&mut self, side: Cardinal) {
        self.state.target.as_mut().unwrap().side = side;
    }
}

impl NavigationMut for FocusNavigator<'_, '_> {
    /// Returns none if there is no neighbour to focus in the given direction
    /// Note: if the result is none, the current focus is unchanged
    fn next(&mut self, direction: Cardinal) -> Option<&mut Self> {
        // for now, we try not to assume that the state memory is up to date
        // we'll have to decide whether or not to deliberately clean it after operations but for now it is relatively safer to do a check
        // also this draft doesn't currently account for content swapping, which would probably be supported by mapping layer instead of managing more complex graph manipulations
        // for that we will probably need id type parameterisation for Elm<Caret<Tile>, Caret<Surface>>s, e.g. with a newtype for outer ids, and have outer ids be what is stored in the nav state.
        let target = self.peek(direction)?;
        self.state.target = Some(target);
        // this is the history for the new target now!
        let target = self.context.to(target);
        let target_surface_id = *target.to_surface();
        let bounds = target.bounds();
        if let Some(cursor) = self.state.cursors.get_mut(target_surface_id.as_ref()) {
            if direction.axis == cursor.axis {
                cursor.coord[direction.axis] = bounds.side_location;
            } else {
                cursor.coord[cursor.axis] = bounds.axis_bounds.center();
            }
            cursor.axis = direction.axis;
        } else {
            let axis = target.side.axis;
            let mut location = Coord::default();
            location[axis] = bounds.axis_bounds.center();
            location[!axis] = bounds.side_location;
            self.state.cursors.insert(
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
        if self.state.current().is_none() || target != **self {
            self.state.target = Some(target);
            let target = self.context.to(target);
            let bounds = target.bounds();
            let surface_id = *target.to_surface();
            let axis = target.side.axis;
            let mut location = Coord::default();
            location[axis] = if let Some(cursor) = self.state.cursors.get(&surface_id.0)
                && cursor.axis == axis
            {
                cursor.coord[axis].clamp(bounds.axis_bounds[Negative], bounds.axis_bounds[Positive])
            } else {
                bounds.axis_bounds.center()
            };
            location[!axis] = bounds.side_location;
            self.state.cursors.insert(
                surface_id.0,
                HistoryCursor {
                    coord: location,
                    axis,
                },
            );
        }
    }
}

/// Nothing is focused
#[derive(Debug, Snafu, ValidationError)]
#[snafu(visibility(pub(crate)))]
pub struct NoFocusError;

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("Focus({})")]
pub struct Focus<K>(pub K);

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("@")]
pub struct Current;

impl UncheckedCommandExecutor<Focus<Caret<Node>>> for TileManager {
    type Outcome = ();

    fn execute(&mut self, command: Focus<Caret<Node>>) -> Self::Outcome {
        self.navigate_or_set(command.0).set_target(command.0);
    }
}

impl UncheckedCommandExecutor<Focus<Cardinal>> for TileManager {
    type Outcome = Option<Caret<Node>>;

    fn execute(&mut self, command: Focus<Cardinal>) -> Self::Outcome {
        Some(**self.try_navigate()?.next(command.0)?)
    }
}
