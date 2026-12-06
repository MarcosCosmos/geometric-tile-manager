use crate::command::transform::TransformError;
use crate::error::{KeyedError, KeyedSnafu, QueryError};
use crate::query::{Qry, TryToQuery};
use crate::{
    Caret, Graph, GroupableQuery, LineQuery, StandardizableQuery, Tile, ToQuery,
};
use geotm_macros::Shorthand;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::fmt::Debug;
use crate::command::RawCommandExecutor;

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("DeleteTile({origin})")]
pub struct DeleteTile<T = Caret<Tile>> {
    #[serde(bound = "T: Serialize + DeserializeOwned")]
    pub origin: T,
}

impl<T> DeleteTile<T> {
    pub fn new(origin: T) -> Self {
        Self { origin }
    }
}

impl StandardizableQuery for Qry<'_, DeleteTile<Caret<Tile>>> {
    type Error = TransformError;

    fn to_validated(self) -> Result<Self, Self::Error> {
        if self
            .to(self.origin)
            .to_group()
            .to_opposable()
            .unwrap()
            .to_opposing()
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
                .to(DeleteTile::new(*self.try_to(key.origin)?))
                .to_normalized()
                .to_validated()?)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl RawCommandExecutor<DeleteTile> for Graph {
    type Outcome = ();

    fn execute(&mut self, command: DeleteTile) -> Self::Outcome {
        let line = self.to(command.origin).to_group().to_opposable().unwrap();
        
    }
}
