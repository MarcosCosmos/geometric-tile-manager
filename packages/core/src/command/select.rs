use super::{Nil, UncheckedCommandExecutor};
use crate::coord::ClosestToCoordExt;
use crate::error::{KeyedError, KeyedSnafu};
use crate::manager::{History, Selection, TileManager};
use crate::{Area, Cardinal, Caret, Graph, Node, Qry, prelude::*};
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, Snafu};
use std::fmt::{Debug, Display};
use std::ops::Deref;

/// Nothing is focused
#[derive(Debug, Snafu)]
#[snafu(visibility(pub(crate)))]
pub struct NoFocusError;

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("Focus({:?})")]
pub struct Focus<K>(pub K);

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("Select({:?})")]
pub struct Select<K>(pub K);

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("ClearSelection")]
pub struct ClearSelection;

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("@")]
pub struct Current;

pub struct FocusNavigator<'a> {
    graph: &'a Graph,
    caret: &'a mut Caret<Node>,
    history: &'a mut History,
}
pub struct Selector<'a> {
    graph: &'a Graph,
    selection: &'a mut Selection,
    history: &'a mut History,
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
    pub fn new(graph: &'a Graph, caret: &'a mut Caret<Node>, history: &'a mut History) -> Self {
        Self {
            graph,
            caret,
            history,
        }
    }
}

impl Deref for FocusNavigator<'_> {
    type Target = Caret<Node>;

    fn deref(&self) -> &Self::Target {
        self.caret
    }
}

impl Navigation for FocusNavigator<'_> {
    type Direction = Cardinal;
    fn peek(&self, direction: Cardinal) -> Option<Caret<Node>> {
        let current = self.graph.to(**self);
        let old_side = current.direction;
        let historical_location =
            self.history[current.to_surface().deref()][!direction.axis];

        match current.variants() {
            Node::Tile(current)
                if direction.axis != old_side.axis
                    && let Some(result) = current.peek(direction.sign) =>
            {
                Some(result.into())
            }
            Node::Surface(current)
                if direction.axis == old_side.axis
                    && direction.sign == !old_side.sign
                    && let Some(line) = current.to_interior() =>
            {
                line.into_iter()
                    .min_by_key(|caret| caret.bounds().axis_bounds.distance_to(historical_location))
                    .map(|qry| *qry.wrap())
            }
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
                                    .to_side(current.direction)
                                    .to_neighbours()
                                    .wrap()
                            }
                        }
                        Node::Surface(current) => current.to_neighbours().wrap(),
                    };
                    match prelims.variants() {
                        Node::Surface(surfaces)
                            if let Some(next_surface) =
                                surfaces.into_iter().min_by_key(|caret| {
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
                // .or_else(||Caret::new(current.node, direction).into())
            }
        }
    }
}

impl CaretNavigationMut<Node> for FocusNavigator<'_> {
    fn set_node(&mut self, node: Node) {
        self.set_target(Caret::new(node, self.direction))
    }

    fn set_direction(&mut self, direction: Cardinal) {
        self.caret.direction = direction;
        self.history.update(self.graph.to(*self.caret), direction.axis);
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
        self.history.update(self.graph.to(target), direction.axis);
        *self.caret = target;
        Some(self)
    }

    /// This allows arbitrary updates to the focus.
    /// Always fully overrides the corresponding history cursor data
    fn set_target(&mut self, target: Caret<Node>) {
        if self.caret != &target {
            self.history.center_on(self.graph.to(target));
            *self.caret = target;
        }
    }
}

impl<'a> Selector<'a> {
    pub fn new(
        graph: &'a Graph,
        selection: &'a mut Selection,
        history: &'a mut History,
    ) -> Self {
        Self {
            graph,
            selection,
            history
        }
    }

    fn step(&mut self, direction: Cardinal) -> Option<&mut Self> {
        let cursor = self.history[self.graph.to(self.selection.caret).to_surface().deref()];

        let next_caret = match self.graph.to(self.selection.caret).variants() {
            Node::Surface(mut surface_caret) => {
                if let Some(area) = surface_caret.to_node().to_interior() {
                    self.selection.area = Some(*area);
                    area.to_side(direction)
                        .into_iter()
                        .closest_to(cursor)
                        .unwrap()
                        .wrap()
                } else {
                    surface_caret.direction = direction;
                    surface_caret.wrap()
                }
            },
            Node::Tile(tile_caret) => {
                let area = if let Some(area) = self.selection.area {
                    self.graph.to(area)
                } else {
                    let area = tile_caret.to_node().to_group();
                    self.selection.area = Some(*area);
                    area
                };
                let line = if direction.axis == tile_caret.direction.axis {
                    let mut line = area.to_side(tile_caret.direction);
                    let mut siblings = line.to_siblings(direction.sign);
                    if direction.sign == tile_caret.direction.sign {
                        line = siblings.find(|sib| sib.direction.sign == direction.sign)?;
                        self.selection.area = Some(*area.with_side(*line));
                    } else {
                        line = siblings.next()?;
                        if *line == *area.to_side(!tile_caret.direction) {
                            // without this we would be creating an invalid and inverted area, instead we should flip the caret.
                            line = area.to_side(direction);
                        } else {
                            line = siblings.find(|sib| sib.direction.sign != direction.sign)?;
                            self.selection.area = Some(*area.with_side(*line));
                        }
                    }
                    line
                } else {
                    area.to_side(direction)
                };
                line
                    .into_iter()
                    .closest_to(cursor)
                    .unwrap()
                    .wrap()
            }
        };

        self.selection.caret = *next_caret;
        self.history.update(next_caret, direction.axis);
        Some(self)
    }
}

impl UncheckedCommandExecutor<Focus<Caret<Node>>> for TileManager {
    type Outcome = Caret<Node>;

    fn execute(&mut self, command: Focus<Caret<Node>>) -> Self::Outcome {
        self.navigate_or_set_focus(command.0).set_target(command.0);
        command.0
    }
}

impl UncheckedCommandExecutor<Focus<Cardinal>> for TileManager {
    type Outcome = Option<Caret<Node>>;

    fn execute(&mut self, command: Focus<Cardinal>) -> Self::Outcome {
        let mut nav = self.try_navigate_focus()?;
        nav.next(command.0);
        Some(*nav)
    }
}

impl UncheckedCommandExecutor<Select<Cardinal>> for TileManager {
    type Outcome = Option<Selection>;

    fn execute(&mut self, command: Select<Cardinal>) -> Self::Outcome {
        let mut nav = self.try_navigate_selection()?;
        nav.step(command.0);
        Some(*self.current_selection().unwrap())
    }
}

impl UncheckedCommandExecutor<ClearSelection> for TileManager {
    type Outcome = Nil;

    fn execute(&mut self, command: ClearSelection) -> Self::Outcome {
        self.clear_selection_area();
        Nil
    }
}
impl<C, K, Q> KeyResolver<Focus<K>> for C
where
    K: Copy + Display + Debug + 'static,
    Q: Copy,
    Self: KeyResolver<K, Resolved = Q> + QueryFactory,
    for<'a> Qry<'a, Q>: Into<Qry<'a, Caret<Node>>>,
{
    type Resolved = Focus<Caret<Node>>;

    type Error = KeyedError<Focus<K>, <Self as KeyResolver<K>>::Error>;

    fn resolve(&self, key: Focus<K>) -> Result<Self::Resolved, Self::Error> {
        Ok(Focus(*Into::<Qry<Caret<Node>>>::into(
            self.try_to(key.0).with_context(|_| KeyedSnafu { key })?,
        )))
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

impl KeyResolver<Select<Cardinal>> for TileManager {
    type Resolved = Select<Cardinal>;

    type Error = KeyedError<Select<Cardinal>, <Self as KeyResolver<Current>>::Error>;

    fn resolve(&self, key: Select<Cardinal>) -> Result<Self::Resolved, Self::Error> {
        self.resolve(Current).with_context(|_| KeyedSnafu { key })?;
        Ok(key)
    }
}

impl KeyResolver<ClearSelection> for TileManager {
    type Resolved = ClearSelection;

    type Error = !;

    fn resolve(&self, key: ClearSelection) -> Result<Self::Resolved, Self::Error> {
        Ok(key)
    }
}
