use std::error::Error;
use crate::command::{Nil, UncheckedCommandExecutor};
use crate::error::{KeyedError, KeyedSnafu};
use crate::query::KeyResolver;
use crate::query::QueryFactory;
use crate::{Cardinal, Caret, CaretQuery, Graph, SidedQuery, Surface};
use geotm_macros::Shorthand;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::fmt::{Debug, Display};
use uuid::Uuid;

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("DeleteSurface({:?})")]
pub struct DeleteSurface<K = Uuid>(#[serde(bound = "K: Serialize + DeserializeOwned")] pub Surface<K>);

impl<C, K, E> KeyResolver<DeleteSurface<K>> for C
where
    K: Copy + Display + Debug + 'static,
    E: Error + 'static,
    Self: KeyResolver<Surface<K>, Resolved = Surface, Error = E>,
{
    type Resolved = DeleteSurface;
    type Error = KeyedError<DeleteSurface<K>, E>;
    
    fn resolve(&self, key: DeleteSurface<K>) -> Result<Self::Resolved, Self::Error> {
        Ok(DeleteSurface(
            self.resolve(key.0).with_context(|_| KeyedSnafu { key })?,
        ))
    }
}

impl UncheckedCommandExecutor<DeleteSurface> for Graph {
    type Outcome = Nil;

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
                self.disconnect(Caret::new(command.0, dir), neighbour)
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
        
        Nil
    }
}
