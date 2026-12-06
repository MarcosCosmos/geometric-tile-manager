use crate::error::{KeyedError, KeyedSnafu};
use crate::query::{Qry, TryToQuery};
use crate::{Graph, Surface, ToQuery};
use geotm_macros::Shorthand;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::fmt::Debug;

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("DeleteSurface({})")]
pub struct DeleteSurface<T = Surface>(#[serde(bound = "T: Serialize + DeserializeOwned")] pub T);

impl TryToQuery<DeleteSurface> for Graph {
    type OutKey = DeleteSurface;
    type ErrorDetail = KeyedError<Surface, <Self as TryToQuery<Surface>>::ErrorDetail>;

    fn try_to(
        &self,
        key: DeleteSurface,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<DeleteSurface, Self::ErrorDetail>> {
        Ok(self.to(DeleteSurface(
            *self.try_to(key.0).with_context(|_| KeyedSnafu { key })?,
        )))
    }
}
