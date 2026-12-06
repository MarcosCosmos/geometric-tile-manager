use std::fmt::{Debug, Display, Formatter};
use serde::{Deserialize, Serialize};
use serde::de::DeserializeOwned;
use snafu::ResultExt;
use geotm_macros::Encode;
use crate::{AxisShape, Caret, Graph, GroupableQuery, LineQuery, QueryResolver, StandardizableQuery, Tile, ToQuery};
use crate::command::transform::TransformError;
use crate::error::{KeyedError, KeyedSnafu, QueryError};
use crate::query::Qry;

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Encode)]
#[encode("DeleteTile({})")]
pub struct DeleteTile<T=Caret<Tile>>
{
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
        if self.to(self.origin).to_group().to_opposable().unwrap().to_opposing().is_some() {
            Ok(self)
        } else {
            Err(TransformError::IncompatibleSurroundings)
        }
    }
}

impl QueryResolver<DeleteTile> for Graph {
    type OutKey = DeleteTile;
    type ErrorDetail =  QueryError<Caret<Tile>, <Self as QueryResolver<Caret<Tile>>>::ErrorDetail, TransformError>;

    fn resolve(&self, key: DeleteTile) -> Result<Qry<'_, Self::OutKey>, KeyedError<DeleteTile, Self::ErrorDetail>> {
        (|| {
            Ok(self.to(DeleteTile::new(*self.resolve(key.origin)?)).to_normalized().to_validated()?)
        })().with_context(|_| KeyedSnafu { key })
    }
}