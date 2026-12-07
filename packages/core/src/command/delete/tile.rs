use crate::command::RawCommandExecutor;
use crate::command::transform::{TransformError, TransformSurroundings};
use crate::error::{KeyedError, KeyedSnafu, QueryError};
use crate::query::{Qry, TryToQuery};
use crate::{
    AreaBounds, AreaQuery, AxisShape, BoundedQuery, Cardinal, Caret, CaretQuery, Graph,
    GroupableQuery, LineQuery, SidedQuery, Sign, StandardizableQuery, Tile, ToQuery, Transform,
    TransformQuery,
};
use geotm_macros::Shorthand;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::fmt::Debug;

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("DeleteTile({target})")]
pub struct DeleteTile<T = Caret<Tile>> {
    #[serde(bound = "T: Serialize + DeserializeOwned")]
    pub target: T,
}

impl<T> DeleteTile<T> {
    pub fn new(origin: T) -> Self {
        Self { target: origin }
    }
}

impl BoundedQuery<AreaBounds> for Qry<'_, DeleteTile> {
    fn bounds(&self) -> AreaBounds {
        self.to(self.target).to_node().bounds()
    }
}

impl TransformQuery for Qry<'_, DeleteTile> {
    fn surroundings(&self) -> Option<TransformSurroundings> {
        let axis = self.target.side.axis;
        let tile = self.to(self.target).to_node();

        let [maybe_neg, maybe_pos] = Sign::ALL.map(|sign| {
            tile.to_side(Cardinal { axis, sign })
                .to_group()
                .to_opposing()
                .map(|start| {
                    start
                        .to_area(|iter| iter.last())
                        .unwrap()
                        .to_segmented(axis)
                })
        });

        TransformSurroundings::new(maybe_neg, maybe_pos)
    }
}

impl StandardizableQuery for Qry<'_, DeleteTile<Caret<Tile>>> {
    type Error = TransformError;

    fn to_validated(self) -> Result<Self, Self::Error> {
        if self
            .to(self.target)
            .to_group()
            .to_opposable()
            .and_then(LineQuery::to_opposing)
            .is_some()
        {
            Ok(self)
        } else {
            Err(TransformError::IncompatibleSurroundings)
        }
    }
}

impl TryToQuery<DeleteTile> for Graph {
    type OutKey = DeleteTile;
    type ErrorDetail =
        QueryError<Caret<Tile>, <Self as TryToQuery<Caret<Tile>>>::ErrorDetail, TransformError>;

    fn try_to(
        &self,
        key: DeleteTile,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<DeleteTile, Self::ErrorDetail>> {
        (|| {
            Ok(self
                .to(DeleteTile::new(*self.try_to(key.target)?))
                .to_normalized()
                .to_validated()?)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl RawCommandExecutor<DeleteTile> for Graph {
    type Outcome = ();

    fn execute(&mut self, command: DeleteTile) -> Self::Outcome {
        // first remove cross-axis connections
        for dir in (!command.target.side.axis).to_cardinals() {
            let caret = self.to(command.target.node).to_side(dir);
            let neighbours: Vec<_> = caret.to_neighbours().into_iter().map(|qry| *qry).collect();
            if neighbours.is_empty() {
                let sentinel = *caret.to_group().to_sentinel().unwrap();
                self.disconnect_sentinel(sentinel, command.target.node);
            } else {
                // cross-axis connections don't need replacements - the refresh will handle that.
                let side = *caret;
                for neighbour in neighbours {
                    let neighbour_caret = Caret::new(neighbour, !dir);
                    self.disconnect(side, neighbour_caret)
                }
            }
        }

        if let Some(surroundings) = self.to(command).surroundings() {
            let surrounding_area = surroundings.area();
            let mut surrounding_bounds =
                self.to(surrounding_area).bounds()[command.target.side.axis];

            let target = self.to(command.target).to_node();
            let surrounding_lines = Sign::ALL.map(|sign| {
                let dir = Cardinal::new(command.target.side.axis, sign);
                let caret = target.to_side(dir);
                let adjacent = if let Some(segmented) = surroundings.part(sign) {
                    Some(*self.to(segmented.area()).to_side(!dir))
                } else {
                    surrounding_bounds[sign] = caret.bounds().side_location;
                    None
                };
                (*caret.to_group(), adjacent)
            });

            for (&(side, adjacent), &(_, opp_adjacent)) in
                surrounding_lines.iter().zip(surrounding_lines.iter().rev())
            {
                if let Some(adjacent) = adjacent {
                    self.change_connections(adjacent, Some(side), opp_adjacent);
                } else {
                    self.disconnect_sentinel(
                        *self.to(side).to_sentinel().unwrap(),
                        command.target.node,
                    )
                }
            }

            self.execute(Transform::new(
                surrounding_area,
                AxisShape::new(command.target.side.axis, surrounding_bounds),
            ));
        }

        self.containing_surfaces
            .remove(command.target.node.as_ref());
        self.tile_neighbourhoods
            .remove(command.target.node.as_ref());
        self.bounds.remove(command.target.node.as_ref());
    }
}
