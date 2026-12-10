use crate::coord::{ClosestSideExt, Coord};
use crate::focus::{Current, Focus, FocusNavigator, FocusState, NoFocusError, NoFocusSnafu};
use geotm_core::Sign::{Negative, Positive};
use geotm_core::command::transform::TransformError;
use geotm_core::command::{RawCommandExecutor, Response};
use geotm_core::error::{
    KeyedError, KeyedSnafu, LookupSnafu, QueryError, ValidationSnafu, WrongKindError,
};
use geotm_core::prelude::*;
use geotm_core::query::{Auto, Qry, Query};
use geotm_core::{AddSurface, AddTile, Area, AxisBounds, AxisShape, Cardinal, Caret, DeleteSurface, DeleteTile, Graph, Line, Node, Sign, Surface, SurfaceShape, Tile, Transform, EAST, NORTH_EAST, NORTH_WEST, SOUTH_EAST, SOUTH_WEST, WEST, graph};
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::fmt::{Debug, Display};
use uuid::Uuid;
use crate::hint::Hint;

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

// impl TryToQuery<Uuid> for TileManager {
//     type OutKey = Node;
//
//     type Error = <Graph as TryToQuery<Uuid>>::Error;
//
//     fn try_to(&self, key: Uuid) -> Result<Qry<Self::OutKey>, Self::Error> {
//         self.graph.try_to(key)
//     }
// }
//
// impl TryToQuery<Caret<Uuid>> for TileManager {
//     type OutKey = Caret<Node>;
//
//     type Error = KeyedError<Caret<Uuid>, <Self as TryToQuery<Uuid>>::Error>;
//
//     fn try_to(&self, key: Caret<Uuid>) -> Result<Qry<Self::OutKey>, Self::Error> {
//         (|| {
//             Ok(self
//                 .graph
//                 .to(Caret::new(*self.graph.try_to(key.node)?, key.side)))
//         })()
//         .with_context(|_| KeyedSnafu { key })
//     }
// }
//
// impl TryToQuery<Line<Uuid>> for TileManager {
//     type OutKey = Line;
//
//     type Error = KeyedError<Line<Uuid>, <Graph as TryToQuery<Line>>::Error>;
//
//     fn try_to(&self, key: Line<Uuid>) -> Result<Qry<Self::OutKey>, Self::Error> {
//         self.graph
//             .try_to(Line::new(
//                 Tile(key[Negative]),
//                 Tile(key[Positive]),
//                 key.side,
//             ))
//             .with_context(|_| KeyedSnafu { key })
//     }
// }
//
// impl TryToQuery<Area<Uuid>> for TileManager {
//     type OutKey = Area;
//
//     type Error = KeyedError<Area<Uuid>, <Graph as TryToQuery<Area>>::Error>;
//
//     fn try_to(&self, key: Area<Uuid>) -> Result<Qry<Self::OutKey>, Self::Error> {
//         self.graph
//             .try_to(Area::new(
//                 Tile(key[NORTH_WEST]),
//                 Tile(key[NORTH_EAST]),
//                 Tile(key[SOUTH_EAST]),
//                 Tile(key[SOUTH_WEST]),
//             ))
//             .with_context(|_| KeyedSnafu { key })
//     }
// }
//
// impl TryToQuery<Focus<Caret<Uuid>>> for TileManager {
//     type OutKey = Focus<Caret<Node>>;
//
//     type Error = KeyedError<Focus<Caret<Uuid>>, <Self as TryToQuery<Caret<Uuid>>>::Error>;
//
//     fn try_to(&self, key: Focus<Caret<Uuid>>) -> Result<Qry<Self::OutKey>, Self::Error> {
//         Ok(self.graph.to(Focus(
//             *self.try_to(key.0).with_context(|_| KeyedSnafu { key })?,
//         )))
//     }
// }


// impl TryToQuery<AddTile<Caret<Uuid>, Hint<AxisBounds>>> for TileManager {
//     type OutKey = Node<AddTile<Line, AxisBounds>, AddTile<Caret<Surface>, Auto>>;
//     type Error = QueryError<Caret<Uuid>, <Self as TryToQuery<Caret<Uuid>>>::Error, TransformError>;
//
//     fn try_to(
//         &self,
//         key: AddTile<Caret<Uuid>>,
//     ) -> Result<Qry<Self::OutKey>, KeyedError<AddTile<Caret<Uuid>>, Self::Error>> {
//         (|| {
//             Ok(self.graph.to(rewrap_addtile(
//                 &self.graph,
//                 AddTile::new(*self.try_to(key.destination)?, key.shape),
//             )?))
//         })()
//         .with_context(|_| KeyedSnafu { key })
//     }
// }
//
// impl TryToQuery<AddTile<Line<Uuid>>> for TileManager {
//     type OutKey = AddTile<Line, AxisBounds>;
//     type Error = QueryError<Line<Uuid>, <Self as TryToQuery<Line<Uuid>>>::Error, TransformError>;
//
//     fn try_to(
//         &self,
//         key: AddTile<Line<Uuid>>,
//     ) -> Result<Qry<Self::OutKey>, KeyedError<AddTile<Line<Uuid>>, Self::Error>> {
//         (|| {
//             Ok(self
//                 .graph
//                 .to(AddTile::new(*self.try_to(key.destination)?, key.shape))
//                 .to_normalized()
//                 .to_validated()?)
//         })()
//         .with_context(|_| KeyedSnafu { key })
//     }
// }
//
// impl TryToQuery<DeleteTile<Caret<Uuid>>> for TileManager {
//     type OutKey = DeleteTile;
//     type Error = QueryError<Caret<Uuid>, <Self as TryToQuery<Caret<Uuid>>>::Error, WrongKindError>;
//
//     fn try_to(
//         &self,
//         key: DeleteTile<Caret<Uuid>>,
//     ) -> Result<Qry<Self::OutKey>, KeyedError<DeleteTile<Caret<Uuid>>, Self::Error>> {
//         (|| {
//             Ok(self.graph.to(DeleteTile(Caret::new(
//                 *self
//                     .graph
//                     .to(Tile((*self.try_to(key.0)?).node.into()))
//                     .to_validated()?,
//                 key.0.side,
//             ))))
//         })()
//         .with_context(|_| KeyedSnafu { key })
//     }
// }

// impl TryToQuery<DeleteTile<Uuid>> for TileManager {
//     type OutKey = DeleteTile;
//     type Error = KeyedError<QueryError<<Graph as TryToQuery<Tile>>::Error, WrongKindError>;
//
//     fn try_to(
//         &self,
//         key: DeleteTile<Uuid>,
//     ) -> Result<Qry<Self::OutKey>, KeyedError<DeleteTile<Uuid>, Self::Error>> {
//         (|| Ok(smart_delete(self.graph.try_to(Tile(key.0))?)))()
//             .with_context(|_| KeyedSnafu { key })
//     }
// }

impl TryToQuery<Focus<Coord>> for TileManager {
    type OutKey = Focus<Caret<Node>>;

    type Error = KeyedError<Focus<Coord>, <Self as TryToQuery<Coord>>::Error>;

    fn try_to(&self, key: Focus<Coord>) -> Result<Qry<Self::OutKey>, Self::Error> {
        Ok(self.graph.to(Focus(
            *self
                .try_to(key.0)
                .with_context(|_| KeyedSnafu { key })?
                .to_closest_side(key.0),
        )))
    }
}

impl TryToQuery<Focus<Cardinal>> for TileManager {
    type OutKey = Focus<Cardinal>;

    type Error = !;

    fn try_to(&self, key: Focus<Cardinal>) -> Result<Qry<Self::OutKey>, Self::Error> {
        Ok(self.graph.to(key))
    }
}

impl TryToQuery<Current> for TileManager {
    type OutKey = Caret<Node>;
    type Error = KeyedError<Current, NoFocusError>;

    fn try_to(&self, key: Current) -> Result<Qry<Self::OutKey>, Self::Error> {
        if let Some(result) = self.focus_state.current() {
            Ok(self.graph.to(result))
        } else {
            NoFocusSnafu.fail().with_context(|_| KeyedSnafu { key })
        }
    }
}


// todo: later we may expose some of these rewraps as try_to to cover more input variation, since e.g. we don't currently support many of the direct key signatures the underling graph does
// we may also move some of the signatures into core, but not yet.
fn rewrap_addtile_by_line(
    command: Qry<AddTile<Line, Hint<AxisBounds>>>
) -> Result<Qry<AddTile<Line, AxisBounds>>, <Qry<AddTile<Line, AxisBounds>> as StandardizableQuery>::Error> {
    let mut line = command.to(command.destination);
    line = line.to_opposable().unwrap_or(line);
    let shape = match command.shape {
        Hint::Maybe(shape) => shape,
        Hint::Auto => {
            let surroundings = command.to(AddTile::new(*line, ())).surroundings().unwrap();
            let (size, count): (i32, i32) = Sign::ALL.into_iter()
                .filter_map(|sign| surroundings.part(sign))
                .map(|segmented| (
                    segmented.segments.iter()
                        .map(|area| command.to(*area).bounds()[command.destination.side.axis].extent())
                        .sum(),
                    segmented.segments.len() as i32
                )).reduce(|(size_acc, count_acc), (size, count)|(size_acc + size, count_acc + count)).unwrap();
            let extent = size / (count + 1);
            let small_half = extent / 2;
            let large_half = extent - small_half;
            let location = line.bounds().side_location;
            let mut shape = AxisBounds::new(location, location);
            shape[line.side.sign] = large_half;
            shape[!line.side.sign] = small_half;
            shape
        }
    };
    command.to(AddTile::new(*line, shape))
        .to_normalized()
        .to_validated()
}

fn rewrap_addtile_by_caret(
    graph: &Graph,
    key: AddTile<Caret<Node>, Hint<AxisBounds>>,
) -> Result<Qry<Node<AddTile<Line, AxisBounds>, AddTile<Caret<Surface>, Auto>>>, <Qry<Node<AddTile<Line, AxisBounds>, AddTile<Caret<Surface>, Auto>>> as StandardizableQuery>::Error>{
    let destination = graph.to(key.destination);
    let target = match destination.variants() {
        Node::Tile(tile_caret) => Node::Tile(tile_caret.to_group()),
        Node::Surface(surface_caret) => {
            if let Some(interior) = graph.to(surface_caret).to_interior() {
                Node::Tile(interior)
            } else {
                Node::Surface(
                    surface_caret
                )
            }
        }
    };
    match target {
        Node::Tile(line) => match rewrap_addtile_by_line(graph.to(AddTile::new(*line, key.shape))) {
            Ok(qry) => Ok(graph.to(Node::Tile(*qry))),
            Err(err) => Err(Node::Tile(err)),
        },
        Node::Surface(surface_caret) => match graph.to(AddTile::new(*surface_caret, Auto)).to_normalized().to_validated() {
            Ok(qry) => Ok(graph.to(Node::Surface(*qry))),
            Err(err) => Err(Node::Surface(err)),
        }
    }
}

impl TryToQuery<AddTile<Current, Hint<AxisBounds>>> for TileManager {
    type OutKey = Node<AddTile<Line, AxisBounds>, AddTile<Caret<Surface>, Auto>>;
    type Error = KeyedError<
        AddTile<Current, Hint<AxisBounds>>,
        QueryError<<Self as TryToQuery<Current>>::Error, <Qry<'static, Node<AddTile<Line, AxisBounds>, AddTile<Caret<Surface>, Auto>>> as StandardizableQuery>::Error>
    >;

    fn try_to(
        &self,
        key: AddTile<Current, Hint<AxisBounds>>,
    ) -> Result<Qry<Self::OutKey>, Self::Error> {
        (|| {
            rewrap_addtile_by_caret(
                &self.graph,
                AddTile::new(*self.try_to(key.destination).context(LookupSnafu)?, key.shape),
            ).context(ValidationSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

fn smart_delete(tile: Qry<'_, Tile>) -> Qry<DeleteTile> {
    for dir in Cardinal::ALL {
        let side = tile.to_side(dir);
        if side.to_group().to_opposable().is_some() {
            return tile.to(DeleteTile(*side));
        }
    }

    tile.to(DeleteTile(*tile.to_side(EAST)))
}

fn smart_delete_with_hint(caret: Qry<'_, Caret<Tile>>) -> Qry<DeleteTile> {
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
                return caret.to(DeleteTile(*side));
            }
        }
    }

    caret.to(DeleteTile(*caret))
}

impl TryToQuery<DeleteTile<Current>> for TileManager {
    type OutKey = DeleteTile;
    type Error = KeyedError<DeleteTile<Current>, <Self as TryToQuery<Current>>::Error>;

    fn try_to(
        &self,
        key: DeleteTile<Current>,
    ) -> Result<Qry<Self::OutKey>, Self::Error> {
        (|| {
            let current = self.try_to(key.0)?;
            Ok(smart_delete_with_hint(
                self.graph
                    .to(Caret::new(Tile(current.node.into()), current.side))
            ))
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
    type Error = <Self as TryToQuery<C>>::Error;

    fn try_execute(&mut self, command: C) -> Result<Self::Response, Self::Error> {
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

impl RawCommandExecutor<AddTile<Caret<Surface>, Auto>> for TileManager {
    type Outcome = <Graph as RawCommandExecutor<AddTile<Caret<Surface>, Auto>>>::Outcome;
    fn execute(&mut self, command: AddTile<Caret<Surface>, Auto>) -> Self::Outcome {
        let outcome = self.graph.execute(command);
        let destination = *self
            .graph
            .to(Caret::new(outcome, command.destination.side))
            .wrap();
        self.navigate(destination).set_target(destination);
        outcome
    }
}

impl RawCommandExecutor<AddTile<Line, AxisBounds>> for TileManager {
    type Outcome = <Graph as RawCommandExecutor<AddTile<Line, AxisBounds>>>::Outcome;
    fn execute(&mut self, command: AddTile<Line, AxisBounds>) -> Self::Outcome {
        let outcome = self.graph.execute(command);
        let destination = *self
            .graph
            .to(Caret::new(outcome, command.destination.side))
            .wrap();
        self.navigate(destination).set_target(destination);
        outcome
    }
}

impl RawCommandExecutor<Node<AddTile<Line, AxisBounds>, AddTile<Caret<Surface>, Auto>>>
    for TileManager
{
    type Outcome = Tile;

    fn execute(
        &mut self,
        command: Node<AddTile<Line, AxisBounds>, AddTile<Caret<Surface>, Auto>>,
    ) -> Self::Outcome {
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
        self.focus_state.prune(&self.graph);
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
        self.focus_state.prune(&self.graph);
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
