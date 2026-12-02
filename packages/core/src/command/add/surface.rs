use crate::command::RawCommandExecutor;
use crate::command::add::Add;
use crate::context::QueryContext;
use crate::error::{KeyedError, QueryError};
use crate::graph::{Graph, NeighbourhoodGroup};
use crate::key::Nil;
use crate::query::{Qry, ToQuery};
use crate::surface::{Surface, SurfaceGeometry};

impl QueryContext<Add<Surface, Nil, SurfaceGeometry>> for Graph {
    type OutKey = Add<Surface, Nil, SurfaceGeometry>;

    type ErrorDetail = QueryError<Add<Surface, Nil, SurfaceGeometry>, !, !>;

    fn resolve(
        &self,
        key: Add<Surface, Nil, SurfaceGeometry>,
    ) -> Result<
        Qry<'_, Self::OutKey>,
        KeyedError<Add<Surface, Nil, SurfaceGeometry>, Self::ErrorDetail>,
    > {
        Ok(self.to(key))
    }
}

impl RawCommandExecutor<Add<Surface, Nil, SurfaceGeometry>> for Graph {
    type Response = Surface;

    fn execute(&mut self, command: Add<Surface, Nil, SurfaceGeometry>) -> Self::Response {
        let id = Self::new_id();
        self.bounds.insert(id, command.shape.bounds);
        self.gaps.insert(id, command.shape.gap);
        self.surface_neighbourhoods
            .insert(id, NeighbourhoodGroup::new());
        self.sentinel_neighbourhoods
            .insert(id, NeighbourhoodGroup::new());
        Surface(id)
    }
}
