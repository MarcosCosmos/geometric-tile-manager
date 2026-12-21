use crate::command::select::{FocusNavigator, Selector};
use crate::command::{
    UncheckedCommandExecutor,
    select::{Current, NoFocusError, NoFocusSnafu},
};
use crate::coord::{ClosestSideExt, ClosestToCoordExt};
use crate::error::{KeyedError, KeyedSnafu};
use crate::node::NodeNotFound;
use crate::prelude::*;
use crate::query::QueryFactory;
use crate::{
    AddSurface, AddTile, Area, Auto, Axis, AxisBounds, AxisShape, Cardinal, Caret, Coord,
    DeleteSurface, DeleteTile, Diagonal, Focus, Graph, Line, Node, Qry, Surface, SurfaceShape,
    Tile, Transform, WEST,
};
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::collections::HashMap;
use std::fmt::Debug;
use std::ops::Deref;
use uuid::Uuid;

#[derive(Copy, Clone, Serialize, Deserialize, Shorthand)]
#[fmt("@{caret:?}:{area:?}")]
pub struct Selection {
    pub caret: Caret<Node>,
    pub area: Option<Area>,
}

impl Selection {
    /// The side of the selected area (if any) corresponding to the selected caret
    pub fn line(&self) -> Option<Line> {
        self.area.map(|area| area.side(self.caret.direction))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct History(HashMap<Surface, Coord>);

impl Deref for History {
    type Target = HashMap<Surface, Coord>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn center_on(&mut self, target: Qry<Caret<Node>>) {
        let target_surface = *target.to_surface();
        let bounds = target.bounds();
        let axis = target.direction.axis;
        let mut cursor = Coord::default();
        cursor[!axis] = bounds.axis_bounds.center();
        cursor[axis] = bounds.side_location;
        self.0.insert(target_surface, cursor);
    }

    pub fn update(&mut self, target: Qry<Caret<Node>>, search_axis: Axis) {
        if let Some(cursor) = self.0.get_mut(target.to_surface().deref()) {
            let bounds = target.bounds();
            if target.direction.axis != search_axis {
                cursor[!target.direction.axis] = bounds.axis_bounds.center();
            }
            cursor[target.direction.axis] = bounds.side_location;
        } else {
            self.center_on(target);
        }
    }

    pub fn prune(&mut self, graph: &Graph) {
        self.0.retain(|&surface, _| graph.resolve(surface).is_ok());
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Metadata {
    pub selection: Option<Selection>,
    pub history: History,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TileManager {
    graph: Graph,
    meta: Metadata,
}

impl TileManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn current_selection(&self) -> Option<&Selection> {
        self.meta.selection.as_ref()
    }

    pub fn current_cursor(&self) -> Option<Coord> {
        Some(self.meta
            .history[self.graph.to(self.current_selection()?.caret).to_surface().deref()])
    }

    pub fn clear_selection_area(&mut self) {
        if let Some(ref mut selection) = self.meta.selection {
            selection.area = None;
        }
    }

    /// Checks if the current Elm<Caret<Tile>, Caret<Surface>> still exists in the graph, and sets it to none if not.
    /// Currently, this needs to be manually run after any nodes are removed, to prevent invalid and potentially panicked navigation.
    pub fn prune(&mut self) {
        if let Some(ref mut selection) = self.meta.selection {
            if !self
                .graph
                .bounds
                .contains_key(selection.caret.node.as_ref())
            {
                self.meta.selection = None;
            } else if let Some(_area) = selection.area
                && Diagonal::ALL.into_iter().any(|_dir| {
                    !self
                        .graph
                        .bounds
                        .contains_key(selection.caret.node.as_ref())
                })
            {
                selection.area = None;
            }
        }
        self.meta.history.prune(&self.graph);
    }

    fn lazy_init_selection<F>(&mut self, f: F)
    where
        F: FnOnce(&Self) -> Caret<Node>,
    {
        if self.meta.selection.is_none() {
            let caret = f(self);
            self.meta.history.center_on(self.graph.to(caret));
            self.meta.selection = Some(Selection { caret, area: None });
        }
    }

    /// returns none if there is no current focus
    pub fn try_navigate_focus(&mut self) -> Option<FocusNavigator<'_>> {
        if let Metadata {
            history: ref mut history,
            selection: Some(ref mut selection),
        } = self.meta
        {
            selection.area = None;
            Some(FocusNavigator::new(
                &self.graph,
                &mut selection.caret,
                history,
            ))
        } else {
            None
        }
    }

    /// returns none if there is no current focus
    pub fn try_navigate_selection(&mut self) -> Option<Selector<'_>> {
        if let Metadata {
            history: ref mut history,
            selection: Some(ref mut selection),
        } = self.meta
        {
            Some(Selector::new(
                &self.graph,
                selection,
                history,
            ))
        } else {
            None
        }
    }

    pub fn navigate_or_set_focus(&mut self, default: Caret<Node>) -> FocusNavigator<'_> {
        self.lazy_init_selection(|_| default);
        self.try_navigate_focus().unwrap()
    }

    pub fn navigate_or_set_focus_with<F>(&mut self, f: F) -> FocusNavigator<'_>
    where
        F: FnOnce(&Self) -> Caret<Node>,
    {
        self.lazy_init_selection(f);
        self.try_navigate_focus().unwrap()
    }

    pub fn navigate_or_set_selection(&mut self, default: Caret<Node>) -> Selector<'_> {
        self.lazy_init_selection(|_| default);
        self.try_navigate_selection().unwrap()
    }

    pub fn navigate_or_set_selection_with<F>(&mut self, f: F) -> Selector<'_>
    where
        F: FnOnce(&Self) -> Caret<Node>,
    {
        self.lazy_init_selection(f);
        self.try_navigate_selection().unwrap()
    }
}

impl AsRef<Graph> for TileManager {
    fn as_ref(&self) -> &Graph {
        &self.graph
    }
}

impl QueryFactory for TileManager {
    fn to<K>(&self, key: K) -> Qry<'_, K>
    where
        K: Copy,
    {
        self.graph.to(key)
    }
}

impl KeyResolver<Uuid> for TileManager {
    type Resolved = <Graph as KeyResolver<Uuid>>::Resolved;
    type Error = <Graph as KeyResolver<Uuid>>::Error;

    fn resolve(&self, key: Uuid) -> Result<Self::Resolved, Self::Error> {
        self.graph.resolve(key)
    }
}

impl KeyResolver<Coord> for TileManager {
    type Resolved = Caret<Node>;
    type Error = KeyedError<Coord, NodeNotFound>;

    fn resolve(&self, key: Coord) -> Result<Self::Resolved, Self::Error> {
        let surface = self
            .as_ref()
            .surfaces()
            .closest_to(key)
            .map(|surface| surface.wrap())
            .ok_or(NodeNotFound)
            .with_context(|_| KeyedSnafu { key })?;
        let result = self
            .as_ref()
            .tiles()
            .filter_map(|tile| {
                if tile.to_surface().as_ref() == surface.as_ref() {
                    Some(tile.wrap())
                } else {
                    None
                }
            })
            .closest_to(key)
            .unwrap_or(surface)
            .to_closest_side(key);
        Ok(*result)
    }
}

// todo: current will be generic with 4 types: node, caret, area, line.
impl KeyResolver<Current> for TileManager {
    type Resolved = Caret<Node>;
    type Error = KeyedError<Current, NoFocusError>;

    fn resolve(&self, key: Current) -> Result<Self::Resolved, Self::Error> {
        if let Some(result) = self.current_selection() {
            Ok(result.caret)
        } else {
            NoFocusSnafu.fail().with_context(|_| KeyedSnafu { key })
        }
    }
}

impl ShapeResolver<AddTile<Caret<Surface>, Auto>> for TileManager {
    type Resolved = AddTile<Caret<Surface>, Auto>;

    type Error = <Graph as ShapeResolver<AddTile<Surface, Auto>>>::Error;

    fn resolve_shape(
        &self,
        mut key: AddTile<Caret<Surface>, Auto>,
    ) -> Result<Self::Resolved, Self::Error> {
        key.target.node = self
            .graph
            .resolve_shape(AddTile::new(key.target, key.shape))?
            .target;
        Ok(key)
    }
}

impl UncheckedCommandExecutor<AddSurface> for TileManager {
    type Outcome = <Graph as UncheckedCommandExecutor<AddSurface>>::Outcome;
    fn execute(&mut self, command: AddSurface) -> Self::Outcome {
        let outcome = self.graph.execute(command);
        self.navigate_or_set_focus_with(|manager| *manager.graph.to(outcome).to_side(WEST).wrap());
        outcome
    }
}

impl UncheckedCommandExecutor<AddTile<Caret<Surface>, Auto>> for TileManager {
    type Outcome = <Graph as UncheckedCommandExecutor<AddTile<Surface, Auto>>>::Outcome;
    fn execute(&mut self, command: AddTile<Caret<Surface>, Auto>) -> Self::Outcome {
        let outcome = self.graph.execute(AddTile::new(command.target.node, Auto));
        let destination = *self
            .graph
            .to(Caret::new(outcome, command.target.direction))
            .wrap();
        self.navigate_or_set_focus(destination)
            .set_target(destination);
        outcome
    }
}

impl UncheckedCommandExecutor<AddTile<Line, AxisBounds>> for TileManager {
    type Outcome = <Graph as UncheckedCommandExecutor<AddTile<Line, AxisBounds>>>::Outcome;
    fn execute(&mut self, command: AddTile<Line, AxisBounds>) -> Self::Outcome {
        let outcome = self.graph.execute(command);
        let destination = *self
            .graph
            .to(Caret::new(outcome, command.target.direction))
            .wrap();
        self.navigate_or_set_focus(destination)
            .set_target(destination);
        outcome
    }
}

impl UncheckedCommandExecutor<DeleteTile<Tile, Cardinal>> for TileManager {
    type Outcome = <Graph as UncheckedCommandExecutor<DeleteTile<Tile, Cardinal>>>::Outcome;
    fn execute(&mut self, command: DeleteTile<Tile, Cardinal>) -> Self::Outcome {
        let coord = if self
            .current_selection()
            .is_some_and(|current| current.caret.node.as_ref() == command.target.as_ref())
        {
            Some(self.current_cursor().unwrap())
        } else {
            None
        };
        let outcome = self.graph.execute(command);
        self.prune();
        if let Some(coord) = coord
            && let Ok(nearest) = (*self).resolve(coord)
        {
            self.navigate_or_set_focus_with(|manager| *manager.graph.to(nearest));
        }

        outcome
    }
}

impl UncheckedCommandExecutor<DeleteSurface> for TileManager {
    type Outcome = <Graph as UncheckedCommandExecutor<DeleteSurface>>::Outcome;
    fn execute(&mut self, command: DeleteSurface) -> Self::Outcome {
        let coord = self.current_cursor();
        let outcome = self.graph.execute(command);
        self.prune();
        if let Some(coord) = coord
            && let Ok(nearest) = (*self).resolve(coord)
        {
            self.navigate_or_set_focus_with(|manager| *manager.graph.to(nearest));
        }

        outcome
    }
}

impl UncheckedCommandExecutor<Transform<Surface, SurfaceShape>> for TileManager {
    type Outcome = <Graph as UncheckedCommandExecutor<Transform<Surface, SurfaceShape>>>::Outcome;
    fn execute(&mut self, command: Transform<Surface, SurfaceShape>) -> Self::Outcome {
        self.graph.execute(command)
    }
}

impl UncheckedCommandExecutor<Transform<Area, AxisShape>> for TileManager {
    type Outcome = <Graph as UncheckedCommandExecutor<Transform<Area, AxisShape>>>::Outcome;
    fn execute(&mut self, command: Transform<Area, AxisShape>) -> Self::Outcome {
        self.graph.execute(command)
    }
}
