use crate::Sign::{Negative, Positive};
use crate::command::RawCommandExecutor;
use crate::command::transform::{TransformError, TransformSurroundings};
use crate::error::{KeyedError, KeyedSnafu, QueryError};
use crate::query::{Qry, TryToQuery};
use crate::{
    Area, AreaBounds, AreaQuery, AxisShape, BoundedQuery, Cardinal, Caret, CaretQuery, Graph,
    GroupableQuery, Line, LineQuery, SidedQuery, Sign, StandardizableQuery, Tile, ToQuery,
    Transform, TransformQuery,
};
use geotm_macros::Shorthand;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::fmt::Debug;
use std::process::Command;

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
        let surrounding_area = self.to(command).surroundings().unwrap().area();
        let mut surrounding_bounds = self.to(surrounding_area).bounds()[command.target.side.axis];
        let target = self.to(command.target).to_node();
        let [(neg_line, neg_adjacent), (pos_line, pos_adjacent)] = command.target.side.axis.to_cardinals().map(|dir| {
            let side = target.to_side(dir);
            let mut neighbours = side.to_neighbours().into_iter();
            let adjacent = if let Some(neg) =neighbours.next().map(|qry|*qry) {
                Some(Line::new(
                    neg,
                    neighbours.next_back().map(|qry| *qry).unwrap_or(neg),
                    !dir,
                ))
            } else {
                surrounding_bounds[dir.sign] = target.bounds()[dir.axis][dir.sign];
                None
            };
            (*side.to_group(), adjacent)
        });

        if let Some(neg_adjacent) = neg_adjacent {
            self.change_connections(
                neg_adjacent,
                Some(neg_line),
                pos_adjacent,
            );
        } else {
            self.disconnect_sentinel(*self.to(neg_line).to_sentinel().unwrap(), command.target.node)
        }
        if let Some(pos_adjacent) = neg_adjacent {
            self.change_connections(
                pos_adjacent,
                Some(pos_line),
                neg_adjacent,
            );
        } else {

            self.disconnect_sentinel(*self.to(pos_line).to_sentinel().unwrap(), command.target.node)
        }

        self.containing_surfaces.remove(command.target.node.as_ref());
        self.tile_neighbourhoods.remove(command.target.node.as_ref());
        self.bounds.remove(command.target.node.as_ref());

        self.execute(Transform::new(
            surrounding_area,
            AxisShape::new(command.target.side.axis, surrounding_bounds),
        ));
    }
}
