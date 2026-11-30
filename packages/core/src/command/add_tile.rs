use crate::area::{Area, AreaQuery};
use crate::caret::Caret;
use crate::command::transform::{TransformError, UnnecessarySentinelSnafu};
use crate::command::transform::{Transform, TransformInformation, TransformSurroundings};
use crate::command::{Command, RawCommandExecutor};
use crate::context::QueryContext;
use crate::error::{KeyedError, KeyedSnafu, QueryError};
use crate::geometry::Sign::{Negative, Positive};
use crate::geometry::{AreaBounds, AxisBounds, Cardinal, EAST, NORTH, SOUTH, WEST};
use crate::graph::Graph;
use crate::iter::IterativeQueryNavigation;
use crate::key::QueryKey;
use crate::line::{Line, LineQuery};
use crate::node::Node;
use crate::query::{
    ElementInformation, ElementKind, GraphQuery, GroupInformation, Query, Standardisation,
};
use crate::query::{ElementInformation1D, ElementInformation2D};
use geotm_macros::QueryKey;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::{ensure, ResultExt};
use std::fmt::{Debug, Display, Formatter};
use uuid::Uuid;
use crate::surface::{Surface, SurfaceQuery};
use crate::tile::Tile;

// todo: expand the concept of the guide to include both a line and an axis bounds?
/// A simple selection for injecting a new tile along a line.
/// It always results in space being subtracted from each of the selection's areas.
/// It has the loosest requirements: only that there is some non-zero area in the row/column around the line.
/// Unlike other selections, it will never expand the selection line.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, QueryKey, Command)]
pub struct AddTile<K = Line, B = AxisBounds>
where
    K: QueryKey,
    B: 'static + Copy + Clone + Debug + Eq + PartialEq + Serialize + DeserializeOwned + Display,
{
    #[serde(bound(deserialize = "K: QueryKey"))]
    pub destination: K,

    #[serde(bound(deserialize = "B: 'static"))]
    pub intended_bounds: B,
}

impl<K, B> Display for AddTile<K, B>
where
    K: QueryKey,
    B: 'static + Copy + Clone + Debug + Eq + PartialEq + Serialize + DeserializeOwned + Display,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "AddTile({},{})", self.destination, self.intended_bounds)
    }
}

impl<K, B> AddTile<K, B>
where
    K: QueryKey,
    B: 'static + Copy + Clone + Debug + Eq + PartialEq + Serialize + Display + DeserializeOwned,
{
    pub fn new(destination: K, bounds: B) -> Self {
        Self {
            destination,
            intended_bounds: bounds,
        }
    }
}

impl <K> ElementInformation for Query<'_, AddTile<K>>
    where K: QueryKey, for<'a> Query<'a, K>: ElementInformation
{
    fn kind(&self) -> ElementKind {
        self.to(self.destination).kind()
    }
}

impl <K> ElementInformation2D for Query<'_, AddTile<K>>
    where K: QueryKey, for<'a> Query<'a, K>: ElementInformation1D
{
    fn bounds(&self) -> AreaBounds {
        self.to(self.destination).bounds().into()
    }
}

impl TransformInformation for Query<'_, AddTile<Line>>
{
    fn surroundings(&self) -> Option<TransformSurroundings> {
        let destination = self.to(self.destination);
        let mut maybe_neg = destination
            .to_area(|iter| iter.last())
            .map(|area| area.to_segmented(destination.side.axis));

        // we don't need to force the opposing line here
        let mut maybe_pos = destination
            .to_opposing()
            .and_then(|opposing_guide| opposing_guide.to_area(|iter| iter.last()))
            .map(|area| area.to_segmented(destination.side.axis));

        if self.destination.side.sign == Positive {
            std::mem::swap(&mut maybe_neg, &mut maybe_pos);
        }

        TransformSurroundings::new(maybe_neg, maybe_pos)
    }
}

impl Standardisation for Query<'_, AddTile<Line>> {
    type Error = TransformError;
    fn to_normalized(mut self) -> Self {
        let destination = self.to(self.destination);
        if let Some(opposable) = destination.to_opposable() {
            self.destination = *opposable;
        }

        self
    }

    fn to_validated(self) -> Result<Self, TransformError> {
        let destination = self.to(self.destination);
        if !destination.is_connected() {
            Err(TransformError::NotConnected)?
        }

        for sign in [Negative, Positive] {
            if let Some(sentinel) = destination.to_sentinel()
            {
                if self.intended_bounds[destination.side.sign]
                    != sentinel.bounds().side_location
                {
                    Err(TransformError::IncompatibleSurroundings)?
                }
            } else {
                let start = if sign != destination.side.sign {
                    Some(destination)
                } else {
                    destination.to_opposing()
                };
                if let Some(start) = start {
                    match start.kind() {
                        ElementKind::Tile => {
                            if let Some(end) = start.to_iter(!sign).inclusive().last() {
                                // debug_assert_eq!(end.side, !start.side);
                                let end_location = end.bounds().side_location;
                                match sign {
                                    Negative
                                    if self.intended_bounds[sign] <= end_location => {}
                                    Positive
                                    if self.intended_bounds[sign] >= end_location => {}
                                    _ => Err(TransformError::InsufficientSpace)?,
                                }
                            } else {
                                Err(TransformError::IncompatibleSurroundings)?
                            }
                        }
                        _ => {
                            panic!(
                                "Invalid program state: a mixed line should not have arisen from internal logic."
                            )
                        }
                    }
                }
            }
        }

        Ok(self)
    }
}

impl Standardisation for Query<'_, AddTile<Caret<Surface>>> {
    type Error = TransformError;
    fn to_normalized(mut self) -> Self {
        self
    }

    fn to_validated(self) -> Result<Self, TransformError> {
        ensure!(
            self.to(self.destination.node).to_interior().is_none(),
            UnnecessarySentinelSnafu
        );
        Ok(self)
    }
}

impl QueryContext<AddTile<Line>> for Graph
{
    type OutKey = AddTile<Line>;

    type ErrorDetail = QueryError<Line, <Self as QueryContext<Line>>::ErrorDetail, TransformError>;

    fn resolve(
        &self,
        key: AddTile<Line>,
    ) -> Result<Query<'_, Self::OutKey>, KeyedError<AddTile<Line>, Self::ErrorDetail>> {
        (|| {
            Ok(Query::new(self, AddTile::new(*self.resolve(key.destination)?, key.intended_bounds))
                .to_normalized()
                .to_validated()?)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl QueryContext<AddTile<Caret<Surface>>> for Graph
{
    type OutKey = AddTile<Caret<Surface>>;

    type ErrorDetail = QueryError<Caret<Surface>, <Self as QueryContext<Caret<Surface>>>::ErrorDetail, TransformError>;

    fn resolve(
        &self,
        key: AddTile<Caret<Surface>>,
    ) -> Result<Query<'_, Self::OutKey>, KeyedError<AddTile<Caret<Surface>>, Self::ErrorDetail>> {
        (|| {

            Ok(Query::new(self, AddTile::new(* self.resolve(key.destination)?, key.intended_bounds))
                .to_normalized()
                .to_validated()?)
        })()
            .with_context(|_| KeyedSnafu { key })
    }
}

impl RawCommandExecutor<AddTile<Line>> for Graph {
    type Response = Tile;

    fn execute(&mut self, command: AddTile<Line>) -> Self::Response {
        let id = Uuid::new_v4();
        let surface = Query::<Surface>::from(Query::new(self, command.destination[Negative]));
        let initial_bounds = Query::new(self, command).bounds();
        // move most of this into transform's execution
        self.containing_surfaces.insert(id, surface.0);
        self.tile_neighbourhoods
            .insert(id, crate::graph::NeighbourhoodGroup::new());
        self.bounds.insert(id, initial_bounds);

        let destination = Query::new(self, command.destination);
        if let Some(opposing) = destination.to_opposing() {
            self.replace_neighbours(*opposing, Line::new(Tile(id), Tile(id), command.destination.side));
        } else if let Some(sentinel) = destination.to_sentinel() {
            self.link_sentinel(
                *sentinel,
                Tile(id),
            )
        }
        self.replace_neighbours(
            command.destination,
            Line::new(Tile(id), Tile(id), !command.destination.side),
        );
        for sign in [Negative, Positive] {
            let cross_line = Query::new(self, Line::new(
                command.destination[sign],
                Tile(id),
                Cardinal::new(!command.destination.side.axis, sign),
            ));
            if let Some(opposing) = cross_line.to_opposing() {
                self.update_connections(*cross_line);
            } else if let Some(sentinel) = cross_line.to_sentinel() {
                self.link_sentinel(
                    *sentinel,
                    Tile(id),
                )
            }
        }

        self.execute(Transform::new(
            Area::from(Tile(id)),
            command.destination.side.axis,
            command.intended_bounds,
        ));

        Tile(id)
    }
}

/// todo: this logic assumes that it only applies to empty surfaces. All other cases should be normalised to the interior via decoding in the utils?
impl RawCommandExecutor<AddTile<Caret<Surface>>> for Graph {
    type Response = Tile;

    fn execute(&mut self, command: AddTile<Caret<Surface>>) -> Self::Response {
        let id = Uuid::new_v4();
        let destination = Query::new(self, command.destination);
        let initial_bounds = Query::new(self, command.destination.node).bounds();
        self.containing_surfaces.insert(id, destination.node.0);
        self.tile_neighbourhoods
            .insert(id, crate::graph::NeighbourhoodGroup::new());
        self.bounds.insert(id, initial_bounds);

        for dir in [NORTH, SOUTH, EAST, WEST] {
            self.link_sentinel(Caret::new(command.destination.node, dir), Tile(id));;
        }

        Tile(id)
    }
}
