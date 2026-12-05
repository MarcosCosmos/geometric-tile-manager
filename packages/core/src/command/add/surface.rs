use crate::command::RawCommandExecutor;
use crate::command::add::Add;
use crate::command::transform::surface::SurfaceShape;
use crate::error::{KeyedError, QueryError};
use crate::graph::{Graph, NeighbourhoodGroup};
use crate::key::Nil;
use crate::query::{Qry, ToQuery};
use crate::resolve::QueryResolver;
use crate::surface::Surface;

impl QueryResolver<Add<Surface, Nil, SurfaceShape>> for Graph {
    type OutKey = Add<Surface, Nil, SurfaceShape>;

    type ErrorDetail = QueryError<Add<Surface, Nil, SurfaceShape>, !, !>;

    fn resolve(
        &self,
        key: Add<Surface, Nil, SurfaceShape>,
    ) -> Result<
        Qry<'_, Self::OutKey>,
        KeyedError<Add<Surface, Nil, SurfaceShape>, Self::ErrorDetail>,
    > {
        Ok(self.to(key))
    }
}

impl RawCommandExecutor<Add<Surface, Nil, SurfaceShape>> for Graph {
    type Response = Surface;

    fn execute(&mut self, command: Add<Surface, Nil, SurfaceShape>) -> Self::Response {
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
