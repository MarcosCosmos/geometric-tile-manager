use crate::coord::{ClosestSideExt, Coord};
use crate::focus::{Current, Focus, FocusNavigator, FocusState, NoFocusError};
use geotm_core::Sign::{Negative, Positive};
use geotm_core::command::transform::TransformError;
use geotm_core::command::{RawCommandExecutor, Response};
use geotm_core::error::{KeyedError, KeyedSnafu, QueryError, WrongKindError};
use geotm_core::prelude::*;
use geotm_core::query::{Qry, Query};
use geotm_core::{AddSurface, AddTile, Area, AxisShape, Cardinal, Caret, DeleteSurface, DeleteTile, Graph, Line, Node, Surface, SurfaceShape, Tile, Transform, EAST, NORTH_EAST, NORTH_WEST, SOUTH_EAST, SOUTH_WEST, WEST};
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::fmt::{Debug, Display};
use uuid::Uuid;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TileManager {
    graph: Graph,
    focus_state: FocusState,
}

impl TileManager {
    /// returns none if there is no current focus
    pub fn try_navigate(&mut self) -> Option<FocusNavigator<'_, '_>> {
        self.focus_state.try_navigate(&self.graph)
    }

    pub fn navigate(&mut self, default: Caret<Node>) -> FocusNavigator<'_, '_> {
        self.focus_state.navigate(&self.graph, default)
    }

    pub fn iter(&self) -> geotm_core::graph::Iter {
        self.graph.iter()
    }
}

impl TryToQuery<Uuid> for TileManager {
    type OutKey = Node;

    type ErrorDetail = <Graph as TryToQuery<Uuid>>::ErrorDetail;

    fn try_to(
        &self,
        key: Uuid,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Uuid, Self::ErrorDetail>> {
        self.graph.try_to(key)
    }
}

impl TryToQuery<Caret<Uuid>> for TileManager {
    type OutKey = Caret<Node>;

    type ErrorDetail = KeyedError<Uuid, <Self as TryToQuery<Uuid>>::ErrorDetail>;

    fn try_to(
        &self,
        key: Caret<Uuid>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Caret<Uuid>, Self::ErrorDetail>> {
        (|| {
            Ok(self
                .graph
                .to(Caret::new(*self.graph.try_to(key.node)?, key.side)))
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl TryToQuery<Line<Uuid>> for TileManager {
    type OutKey = Line;

    type ErrorDetail = KeyedError<Line, <Graph as TryToQuery<Line>>::ErrorDetail>;

    fn try_to(
        &self,
        key: Line<Uuid>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Line<Uuid>, Self::ErrorDetail>> {
        self.graph
            .try_to(Line::new(
                Tile(key[Negative]),
                Tile(key[Positive]),
                key.side,
            ))
            .with_context(|_| KeyedSnafu { key })
    }
}

impl TryToQuery<Area<Uuid>> for TileManager {
    type OutKey = Area;

    type ErrorDetail = KeyedError<Area, <Graph as TryToQuery<Area>>::ErrorDetail>;

    fn try_to(
        &self,
        key: Area<Uuid>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Area<Uuid>, Self::ErrorDetail>> {
        self.graph
            .try_to(Area::new(
                Tile(key[NORTH_WEST]),
                Tile(key[NORTH_EAST]),
                Tile(key[SOUTH_EAST]),
                Tile(key[SOUTH_WEST]),
            ))
            .with_context(|_| KeyedSnafu { key })
    }
}

impl TryToQuery<Focus<Caret<Uuid>>> for TileManager {
    type OutKey = Focus<Caret<Node>>;

    type ErrorDetail = KeyedError<Caret<Uuid>, <Self as TryToQuery<Caret<Uuid>>>::ErrorDetail>;

    fn try_to(
        &self,
        key: Focus<Caret<Uuid>>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Focus<Caret<Uuid>>, Self::ErrorDetail>> {
        (|| Ok(self.graph.to(Focus(*self.try_to(key.0)?))))().with_context(|_| KeyedSnafu { key })
    }
}

impl TryToQuery<Focus<Coord>> for TileManager {
    type OutKey = Focus<Caret<Node>>;

    type ErrorDetail = KeyedError<Coord, <Self as TryToQuery<Coord>>::ErrorDetail>;

    fn try_to(
        &self,
        key: Focus<Coord>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Focus<Coord>, Self::ErrorDetail>> {
        (|| {
            Ok(self
                .graph
                .to(Focus(*self.try_to(key.0)?.to_closest_side(key.0))))
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl TryToQuery<Focus<Cardinal>> for TileManager {
    type OutKey = Focus<Cardinal>;

    type ErrorDetail = !;

    fn try_to(
        &self,
        key: Focus<Cardinal>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Focus<Cardinal>, !>> {
        Ok(self.graph.to(key))
    }
}

impl TryToQuery<Current> for TileManager {
    type OutKey = Caret<Node>;
    type ErrorDetail =
        QueryError<Caret<Node>, <Graph as TryToQuery<Caret<Node>>>::ErrorDetail, NoFocusError>;

    fn try_to(
        &self,
        key: Current,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Current, Self::ErrorDetail>> {
        (|| {
            if let Some(result) = self.focus_state.current() {
                Ok(self.graph.try_to(result)?)
            } else {
                Err(NoFocusError)?
            }
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

fn rewrap_addtile(
    graph: &Graph,
    key: AddTile<Caret<Node>>,
) -> Result<Node<AddTile<Line>, AddTile<Caret<Surface>>>, TransformError> {
    let destination = graph.to(key.destination).variants();
    let result = match destination {
        Node::Tile(tile_caret) => Node::Tile(
            *graph
                .to(AddTile::new(*tile_caret.to_group(), key.shape))
                .to_normalized()
                .to_validated()?,
        ),
        Node::Surface(surface_caret) => {
            if let Some(interior) = graph.to(surface_caret).to_interior() {
                Node::Tile(AddTile::new(*interior, key.shape))
            } else {
                Node::Surface(
                    *graph
                        .to(AddTile::new(*surface_caret, key.shape))
                        .to_normalized()
                        .to_validated()?,
                )
            }
        }
    };
    Ok(result)
}

impl TryToQuery<AddTile<Current>> for TileManager {
    type OutKey = Node<AddTile<Line>, AddTile<Caret<Surface>>>;
    type ErrorDetail =
        QueryError<Current, <Self as TryToQuery<Current>>::ErrorDetail, TransformError>;

    fn try_to(
        &self,
        key: AddTile<Current>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<AddTile<Current>, Self::ErrorDetail>> {
        (|| {
            Ok(self.graph.to(rewrap_addtile(
                &self.graph,
                AddTile::new(*self.try_to(key.destination)?, key.shape),
            )?))
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl TryToQuery<AddTile<Caret<Uuid>>> for TileManager {
    type OutKey = Node<AddTile<Line>, AddTile<Caret<Surface>>>;
    type ErrorDetail =
        QueryError<Caret<Uuid>, <Self as TryToQuery<Caret<Uuid>>>::ErrorDetail, TransformError>;

    fn try_to(
        &self,
        key: AddTile<Caret<Uuid>>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<AddTile<Caret<Uuid>>, Self::ErrorDetail>> {
        (|| {
            Ok(self.graph.to(rewrap_addtile(
                &self.graph,
                AddTile::new(*self.try_to(key.destination)?, key.shape),
            )?))
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl TryToQuery<AddTile<Line<Uuid>>> for TileManager {
    type OutKey = AddTile<Line>;
    type ErrorDetail =
        QueryError<Line<Uuid>, <Self as TryToQuery<Line<Uuid>>>::ErrorDetail, TransformError>;

    fn try_to(
        &self,
        key: AddTile<Line<Uuid>>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<AddTile<Line<Uuid>>, Self::ErrorDetail>> {
        (|| {
            Ok(self
                .graph
                .to(AddTile::new(*self.try_to(key.destination)?, key.shape))
                .to_normalized()
                .to_validated()?)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl TryToQuery<DeleteTile<Caret<Uuid>>> for TileManager {
    type OutKey = DeleteTile;
    type ErrorDetail =
        QueryError<Caret<Uuid>, <Self as TryToQuery<Caret<Uuid>>>::ErrorDetail, WrongKindError>;

    fn try_to(
        &self,
        key: DeleteTile<Caret<Uuid>>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<DeleteTile<Caret<Uuid>>, Self::ErrorDetail>> {
        (|| {
            Ok(self.graph.to(DeleteTile(Caret::new(
                *self
                    .graph
                    .to(Tile((*self.try_to(key.0)?).node.into()))
                    .to_validated()?,
                key.0.side,
            ))))
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

fn smart_delete(
    tile: Qry<'_, Tile>
) -> Qry<DeleteTile> {
    for dir in Cardinal::ALL {
        let side = tile.to_side(dir);
        if side.to_group().to_opposable().is_some() {
            return tile.to(DeleteTile(*side))
        }
    }

    tile.to(DeleteTile(*tile.to_side(EAST)))
}

fn smart_delete_with_hint(
    caret: Qry<'_, Caret<Tile>>
) -> Qry<DeleteTile> {
    if caret.to_group().to_opposable().is_some() {
        return caret.to(DeleteTile(*caret));
    } else {
        let node = caret.to_node();
        let reverse = node.to_side(!caret.side);

        if reverse.to_group().to_opposable().is_some() {
            return caret.to(DeleteTile(*reverse));
        }

        for dir in (!caret.side.axis).to_cardinals() {
            let side = node.to_side(dir);
            if side.to_group().to_opposable().is_some() {
                return caret.to(DeleteTile(*side))
            }
        }
    }

    caret.to(DeleteTile(*caret))
}

impl TryToQuery<DeleteTile<Uuid>> for TileManager {
    type OutKey = DeleteTile;
    type ErrorDetail =
    QueryError<Tile, <Graph as TryToQuery<Tile>>::ErrorDetail, WrongKindError>;

    fn try_to(
        &self,
        key: DeleteTile<Uuid>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<DeleteTile<Uuid>, Self::ErrorDetail>> {
        (|| {
            Ok(smart_delete(self.graph.try_to(Tile(key.0))?))
        })()
            .with_context(|_| KeyedSnafu { key })
    }
}

impl TryToQuery<DeleteTile<Current>> for TileManager {
    type OutKey = DeleteTile;
    type ErrorDetail =
    QueryError<Current, <Self as TryToQuery<Current>>::ErrorDetail, WrongKindError>;

    fn try_to(
        &self,
        key: DeleteTile<Current>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<DeleteTile<Current>, Self::ErrorDetail>> {
        (|| {
            let current = self.try_to(key.0)?;
            Ok(smart_delete_with_hint(self.graph.to(Tile(current.node.into())).to_validated()?.to_side(current.side)))
        })()
            .with_context(|_| KeyedSnafu { key })
    }
}

impl<C, R, O> CommandExecutor<C> for TileManager
where
    R: Copy + Serialize,
    O: Serialize,
    C: Copy + Display + Debug,
    Self: TryToQuery<C, OutKey = R> + RawCommandExecutor<R, Outcome = O>,
{
    type Response = Response<R, O>;
    type ErrorDetail = <Self as TryToQuery<C>>::ErrorDetail;

    fn try_execute(
        &mut self,
        command: C,
    ) -> Result<Self::Response, KeyedError<C, Self::ErrorDetail>> {
        let resolved = *(*self).try_to(command)?;
        Ok(Response::new(resolved, self.execute(resolved)))
    }
}

impl RawCommandExecutor<AddSurface> for TileManager {
    type Outcome = <Graph as RawCommandExecutor<AddSurface>>::Outcome;
    fn execute(&mut self, command: AddSurface) -> Self::Outcome {
        let outcome = self.graph.execute(command);
        self.navigate(*self.graph.to(outcome).to_side(WEST).wrap());
        outcome
    }
}

impl RawCommandExecutor<AddTile<Caret<Surface>>> for TileManager {
    type Outcome = <Graph as RawCommandExecutor<AddTile<Caret<Surface>>>>::Outcome;
    fn execute(&mut self, command: AddTile<Caret<Surface>>) -> Self::Outcome {
        let outcome = self.graph.execute(command);
        let destination = *self
            .graph
            .to(Caret::new(outcome, command.destination.side))
            .wrap();
        self.navigate(destination).set_target(destination);
        outcome
    }
}

impl RawCommandExecutor<AddTile<Line>> for TileManager {
    type Outcome = <Graph as RawCommandExecutor<AddTile<Line>>>::Outcome;
    fn execute(&mut self, command: AddTile<Line>) -> Self::Outcome {
        let outcome = self.graph.execute(command);
        let destination = *self
            .graph
            .to(Caret::new(outcome, command.destination.side))
            .wrap();
        self.navigate(destination).set_target(destination);
        outcome
    }
}

impl RawCommandExecutor<Node<AddTile<Line>, AddTile<Caret<Surface>>>> for TileManager {
    type Outcome = Tile;

    fn execute(&mut self, command: Node<AddTile<Line>, AddTile<Caret<Surface>>>) -> Self::Outcome {
        self.graph.execute(command)
    }
}

impl RawCommandExecutor<DeleteTile> for TileManager {
    type Outcome = <Graph as RawCommandExecutor<DeleteTile>>::Outcome;
    fn execute(&mut self, command: DeleteTile) -> Self::Outcome {
        let coord = if self
            .focus_state
            .current()
            .is_some_and(|current| current.node.as_ref() == command.0.node.as_ref())
        {
            Some(
                self.navigate(*self.graph.to(command.0).wrap())
                    .active_cursor()
                    .coord,
            )
        } else {
            None
        };
        let outcome = self.graph.execute(command);
        if let Some(coord) = coord
            && let Ok(nearest) = self.try_to(coord)
        {
            self.navigate(*nearest.to_closest_side(coord));
        }
        outcome
    }
}

impl RawCommandExecutor<DeleteSurface> for TileManager {
    type Outcome = <Graph as RawCommandExecutor<DeleteSurface>>::Outcome;
    fn execute(&mut self, command: DeleteSurface) -> Self::Outcome {
        let coord = if self.focus_state.current().is_some_and(|current| {
            self.graph.to(current).to_surface().as_ref() == self.graph.to(command.0).as_ref()
        }) {
            self.try_navigate().map(|nav| nav.active_cursor().coord)
        } else {
            None
        };
        let outcome = self.graph.execute(command);
        if let Some(coord) = coord
            && let Ok(nearest) = self.try_to(coord)
        {
            self.navigate(*nearest.to_closest_side(coord));
        }
        outcome
    }
}

impl RawCommandExecutor<Transform<Surface, SurfaceShape>> for TileManager {
    type Outcome = <Graph as RawCommandExecutor<Transform<Surface, SurfaceShape>>>::Outcome;
    fn execute(&mut self, command: Transform<Surface, SurfaceShape>) -> Self::Outcome {
        self.graph.execute(command)
    }
}

impl RawCommandExecutor<Transform<Area, AxisShape>> for TileManager {
    type Outcome = <Graph as RawCommandExecutor<Transform<Area, AxisShape>>>::Outcome;
    fn execute(&mut self, command: Transform<Area, AxisShape>) -> Self::Outcome {
        self.graph.execute(command)
    }
}
