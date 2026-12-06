use crate::command::RawCommandExecutor;
use crate::error::{KeyedError, KeyedSnafu};
use crate::query::{Qry, TryToQuery};
use crate::{Cardinal, Caret, CaretQuery, Graph, SidedQuery, Surface, Tile, ToQuery};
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

impl RawCommandExecutor<DeleteSurface> for Graph {
    type Outcome = ();

    fn execute(&mut self, command: DeleteSurface) -> Self::Outcome {
        for dir in Cardinal::ALL {
            let neighbours: Vec<_> = self
                .to(command.0)
                .to_side(dir)
                .to_neighbours()
                .into_iter()
                .map(|qry| *qry)
                .collect();
            for neighbour in neighbours {
                self.disconnect(Caret::new(command.0, dir), Caret::new(neighbour, !dir))
            }
        }
        self.surface_neighbourhoods.remove(command.0.as_ref());
        let orphan_tiles = self
            .containing_surfaces
            .extract_if(|_, surface| surface == command.0.as_ref())
            .map(|(tile, _)| tile);
        for tile in orphan_tiles {
            self.tile_neighbourhoods.remove(&tile);
            self.bounds.remove(&tile);
        }
        self.sentinel_neighbourhoods.remove(command.0.as_ref());
        self.bounds.remove(command.0.as_ref());
        self.gaps.remove(command.0.as_ref());
    }
}
