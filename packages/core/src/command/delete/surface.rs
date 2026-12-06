use std::fmt::{Debug, Display, Formatter};
use serde::{Deserialize, Serialize};
use serde::de::DeserializeOwned;
use snafu::ResultExt;
use geotm_macros::Encode;
use crate::{Graph, QueryResolver, Surface, ToQuery};
use crate::error::{KeyedError, KeyedSnafu};
use crate::query::Qry;

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Encode)]
#[encode("DeleteSurface({})")]
pub struct DeleteSurface<T=Surface>
{
    #[serde(bound = "T: Serialize + DeserializeOwned")]
    pub target: T,
}

impl QueryResolver<DeleteSurface> for Graph {
    type OutKey = DeleteSurface;
    type ErrorDetail = KeyedError<Surface, <Self as QueryResolver<Surface>>::ErrorDetail>;

    fn resolve(&self, key: DeleteSurface) -> Result<Qry<'_, Self::OutKey>, KeyedError<DeleteSurface, Self::ErrorDetail>> {
        self.resolve(key.target).with_context(|_| KeyedSnafu { key })?;
        Ok(self.to(key))
    }
}

