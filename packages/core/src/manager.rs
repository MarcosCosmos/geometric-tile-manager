use crate::command::select::{Current, FocusNavigator, NoFocusError, NoFocusSnafu};
use crate::command::transform::hint::Hint;
use crate::coord::ClosestSideExt;
use crate::error::{KeyedError, KeyedSnafu, LookupSnafu, QueryError, ValidationSnafu};
use crate::prelude::*;
use crate::{
    AddSurface, AddTile, Area, Auto, AxisBounds, AxisShape, Cardinal, Caret, DeleteSurface,
    DeleteTile, Diagonal, EAST, Graph, HistoryCursor, Line, Node, Qry, Response, Selection,
    Surface, SurfaceShape, Tile, Transform, UncheckedCommandExecutor, WEST,
};
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::collections::HashMap;
use std::fmt::{Debug, Display};
use uuid::Uuid;
use crate::command::Nil;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TileManager {
    pub(crate) graph: Graph,
    pub(crate) selection: Option<Selection>,
    pub(crate) cursors: HashMap<Uuid, HistoryCursor>,
}

impl TileManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn graph(&self) -> &Graph {
        &self.graph
    }

    pub fn current(&self) -> Option<&Selection> {
        self.selection.as_ref()
    }

    pub fn current_cursor(&self) -> Option<&HistoryCursor> {
        self.cursors
            .get(self.graph.to(self.current()?.caret).to_surface().as_ref())
    }

    /// Checks if the current Elm<Caret<Tile>, Caret<Surface>> still exists in the graph, and sets it to none if not.
    /// Currently, this needs to be manually run after any nodes are removed, to prevent invalid and potentially panicked navigation.
    pub fn prune(&mut self) {
        if let Some(ref mut selection) = self.selection {
            if !self
                .graph
                .bounds
                .contains_key(selection.caret.node.as_ref())
            {
                self.selection = None;
            } else if let Some(ref area) = selection.area
                && Diagonal::ALL.into_iter().any(|dir| {
                    !self
                        .graph
                        .bounds
                        .contains_key(selection.caret.node.as_ref())
                })
            {
                selection.area = None;
            }
        }
        self.cursors
            .retain(|&id, _| self.graph.resolve(Surface(id)).is_ok());
    }

    /// returns none if there is no current focus
    pub fn try_navigate(&mut self) -> Option<FocusNavigator> {
        if self.selection.is_some() {
            Some(FocusNavigator::new(self))
        } else {
            None
        }
    }

    pub fn navigate_or_set(&mut self, default: Caret<Node>) -> FocusNavigator {
        self.navigate_or_set_with(|_| default)
    }

    pub fn navigate_or_set_with<F>(&mut self, f: F) -> FocusNavigator
    where
        F: FnOnce(&Self) -> Caret<Node>,
    {
        if self.current().is_none() {
            let target = f(self);
            let mut nav = FocusNavigator::new(self);
            nav.set_target(target);
            nav
        } else {
            self.try_navigate().unwrap()
        }
    }

    pub fn iter(&self) -> crate::graph::Iter<'_> {
        self.graph.iter()
    }
}

impl<'a> UncheckedQueryFactory for &'a TileManager {
    type Query<K>
    where
        K: Copy,
    = Qry<'a, K>;

    fn to<K>(self, key: K) -> Self::Query<K>
    where
        K: Copy,
    {
        self.graph.to(key)
    }
}

impl<K> QueryFactory<K> for TileManager
where
    K: Copy + Display + Debug,
    Self: KeyResolver<K>,
{
    type Resolved = <Self as KeyResolver<K>>::Resolved;
    type Error = <Self as KeyResolver<K>>::Error;

    fn try_to(&self, key: K) -> Result<Qry<'_, Self::Resolved>, Self::Error>
    where
        K: Copy,
    {
        Ok(self.graph.to(self.resolve(key)?))
    }
}

impl<K> KeyResolver<K> for TileManager
where
    K: Display + Debug,
    Graph: KeyResolver<K>,
{
    type Resolved = <Graph as KeyResolver<K>>::Resolved;
    type Error = <Graph as KeyResolver<K>>::Error;

    fn resolve(&self, key: K) -> Result<Self::Resolved, Self::Error> {
        self.graph.resolve(key)
    }
}

// todo: current will be generic with 4 types: node, caret, area, line.
impl KeyResolver<Current> for TileManager {
    type Resolved = Caret<Node>;
    type Error = KeyedError<Current, NoFocusError>;

    fn resolve(&self, key: Current) -> Result<Self::Resolved, Self::Error> {
        if let Some(result) = self.current() {
            Ok(result.caret)
        } else {
            NoFocusSnafu.fail().with_context(|_| KeyedSnafu { key })
        }
    }
}

impl KeyResolver<Caret<Current>> for TileManager {
    type Resolved = Caret<Node>;
    type Error = KeyedError<Caret<Current>, <Self as KeyResolver<Current>>::Error>;

    fn resolve(&self, key: Caret<Current>) -> Result<Self::Resolved, Self::Error> {
        let mut result = self.resolve(Current).with_context(|_| KeyedSnafu { key })?;
        result.side = key.side;
        Ok(result)
    }
}

impl KeyResolver<DeleteTile<Current, Current>> for TileManager {
    type Resolved = <Graph as KeyResolver<DeleteTile<Tile, Hint<Cardinal>>>>::Resolved;
    type Error = KeyedError<
        DeleteTile<Current, Current>,
        QueryError<
            <Self as KeyResolver<Current>>::Error,
            <Graph as KeyResolver<DeleteTile<Tile, Hint<Cardinal>>>>::Error,
        >,
    >;

    fn resolve(&self, key: DeleteTile<Current, Current>) -> Result<Self::Resolved, Self::Error> {
        (|| {
            let current = self.resolve(key.target).context(LookupSnafu)?;
            self.graph
                .resolve(DeleteTile::new(
                    Tile(*current.node.as_ref()),
                    Hint::Maybe(current.side),
                ))
                .context(ValidationSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl<S> KeyResolver<DeleteTile<Current, S>> for TileManager
where
    S: Copy + Display + Debug + 'static,
    Graph: KeyResolver<DeleteTile<Tile, S>>,
{
    type Resolved = <Graph as KeyResolver<DeleteTile<Tile, S>>>::Resolved;
    type Error = KeyedError<
        DeleteTile<Current, S>,
        QueryError<
            <Self as KeyResolver<Current>>::Error,
            <Graph as KeyResolver<DeleteTile<Tile, S>>>::Error,
        >,
    >;

    fn resolve(&self, key: DeleteTile<Current, S>) -> Result<Self::Resolved, Self::Error> {
        (|| {
            let current = self.resolve(key.target).context(LookupSnafu)?;
            self.graph
                .resolve(DeleteTile::new(Tile(*current.node.as_ref()), key.shape))
                .context(ValidationSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl<S> KeyResolver<AddTile<Current, S>> for TileManager
where
    S: Copy + Display + Debug + 'static,
    Graph: KeyResolver<AddTile<Caret<Node>, S>>,
{
    type Resolved = <Graph as KeyResolver<AddTile<Caret<Node>, S>>>::Resolved;
    type Error = KeyedError<
        AddTile<Current, S>,
        QueryError<
            <Self as KeyResolver<Current>>::Error,
            <Graph as KeyResolver<AddTile<Caret<Node>, S>>>::Error,
        >,
    >;

    fn resolve(&self, key: AddTile<Current, S>) -> Result<Self::Resolved, Self::Error> {
        (|| {
            let current = self.resolve(key.target).context(LookupSnafu)?;
            self.graph
                .resolve(AddTile::new(current, key.shape))
                .context(ValidationSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl<S> KeyResolver<AddTile<Caret<Current>, S>> for TileManager
where
    S: Copy + Display + Debug + 'static,
    Graph: KeyResolver<AddTile<Caret<Node>, S>>,
{
    type Resolved = <Graph as KeyResolver<AddTile<Caret<Node>, S>>>::Resolved;
    type Error = KeyedError<
        AddTile<Caret<Current>, S>,
        QueryError<
            <Self as KeyResolver<Caret<Current>>>::Error,
            <Graph as KeyResolver<AddTile<Caret<Node>, S>>>::Error,
        >,
    >;

    fn resolve(&self, key: AddTile<Caret<Current>, S>) -> Result<Self::Resolved, Self::Error> {
        (|| {
            let current = self.resolve(key.target).context(LookupSnafu)?;
            self.graph
                .resolve(AddTile::new(current, key.shape))
                .context(ValidationSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl<C, R, O> CommandExecutor<C> for TileManager
where
    R: Copy + Serialize,
    O: Serialize,
    C: Copy + Display + Debug,
    Self: KeyResolver<C, Resolved = R> + UncheckedCommandExecutor<R, Outcome = O>,
{
    type Response = Response<R, O>;
    type Error = <Self as KeyResolver<C>>::Error;

    fn try_execute(&mut self, command: C) -> Result<Self::Response, Self::Error> {
        let resolved = self.resolve(command)?;
        Ok(Response::new(resolved, self.execute(resolved)))
    }
}

impl UncheckedCommandExecutor<AddSurface> for TileManager {
    type Outcome = <Graph as UncheckedCommandExecutor<AddSurface>>::Outcome;
    fn execute(&mut self, command: AddSurface) -> Self::Outcome {
        let outcome = self.graph.execute(command);
        self.navigate_or_set_with(|manager| *manager.graph.to(outcome).to_side(WEST).wrap());
        outcome
    }
}

impl UncheckedCommandExecutor<AddTile<Surface, Auto>> for TileManager {
    type Outcome = <Graph as UncheckedCommandExecutor<AddTile<Surface, Auto>>>::Outcome;
    fn execute(&mut self, command: AddTile<Surface, Auto>) -> Self::Outcome {
        let outcome = self.graph.execute(command);
        let destination = *self.graph.to(Caret::new(outcome, EAST)).wrap();
        self.navigate_or_set(destination).set_target(destination);
        outcome
    }
}

impl UncheckedCommandExecutor<AddTile<Caret<Surface>, Auto>> for TileManager {
    type Outcome = <Graph as UncheckedCommandExecutor<AddTile<Surface, Auto>>>::Outcome;
    fn execute(&mut self, command: AddTile<Caret<Surface>, Auto>) -> Self::Outcome {
        let outcome = self.graph.execute(AddTile::new(command.target.node, Auto));
        let destination = *self
            .graph
            .to(Caret::new(outcome, command.target.side))
            .wrap();
        self.navigate_or_set(destination).set_target(destination);
        outcome
    }
}

impl UncheckedCommandExecutor<AddTile<Line, AxisBounds>> for TileManager {
    type Outcome = <Graph as UncheckedCommandExecutor<AddTile<Line, AxisBounds>>>::Outcome;
    fn execute(&mut self, command: AddTile<Line, AxisBounds>) -> Self::Outcome {
        let outcome = self.graph.execute(command);
        let destination = *self
            .graph
            .to(Caret::new(outcome, command.target.side))
            .wrap();
        self.navigate_or_set(destination).set_target(destination);
        outcome
    }
}

impl UncheckedCommandExecutor<DeleteTile<Tile, Cardinal>> for TileManager {
    type Outcome = <Graph as UncheckedCommandExecutor<DeleteTile<Tile, Cardinal>>>::Outcome;
    fn execute(&mut self, command: DeleteTile<Tile, Cardinal>) -> Self::Outcome {
        let coord = if self
            .current()
            .is_some_and(|current| current.caret.node.as_ref() == command.target.as_ref())
        {
            Some(
                self.navigate_or_set(
                    *self
                        .graph
                        .to(Caret::new(command.target, command.shape))
                        .wrap(),
                )
                .active_cursor()
                .coord,
            )
        } else {
            None
        };
        let outcome =self.graph.execute(command);
        self.prune();
        if let Some(coord) = coord
            && let Ok(nearest) = self.resolve(coord)
        {
            self.navigate_or_set_with(|manager| *manager.graph.to(nearest).to_closest_side(coord));
        }
        
        outcome
    }
}

impl UncheckedCommandExecutor<DeleteSurface> for TileManager {
    type Outcome = <Graph as UncheckedCommandExecutor<DeleteSurface>>::Outcome;
    fn execute(&mut self, command: DeleteSurface) -> Self::Outcome {
        let coord = if self.current().is_some_and(|current| {
            self.graph.to(current.caret).to_surface().as_ref() == self.graph.to(command.0).as_ref()
        }) {
            self.try_navigate().map(|nav| nav.active_cursor().coord)
        } else {
            None
        };
        let outcome = self.graph.execute(command);
        self.prune();
        if let Some(coord) = coord
            && let Ok(nearest) = self.resolve(coord)
        {
            self.navigate_or_set_with(|manager| *manager.graph.to(nearest).to_closest_side(coord));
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

impl<T, S> UncheckedCommandExecutor<Node<T, S>> for TileManager
where
    Self: UncheckedCommandExecutor<T>
        + UncheckedCommandExecutor<S, Outcome = <Self as UncheckedCommandExecutor<T>>::Outcome>,
{
    type Outcome = <Self as UncheckedCommandExecutor<T>>::Outcome;
    fn execute(&mut self, command: Node<T, S>) -> Self::Outcome {
        match command {
            Node::Tile(tile) => self.execute(tile),
            Node::Surface(surface) => self.execute(surface),
        }
    }
}
