use crate::command::transform::hint::Hint;
use crate::command::transform::{ShapeResolver, TransformError, TransformSurroundings};
use crate::command::{Nil, UncheckedCommandExecutor};
use crate::error::{EitherError, KeyedError, KeyedSnafu, LeftSnafu, RightSnafu};
use crate::query::KeyResolver;
use crate::query::{Qry, Query, QueryFactory};
use crate::{
    AddTile, AreaBounds, AreaQuery, Auto, Axis, AxisShape, BoundedQuery, Cardinal, Caret,
    CaretQuery, Graph, GroupableQuery, LineQuery, LinksQuery, Neighbours, SentinelQuery,
    SidedQuery, Sign, StandardizableQuery, Tile, Transform, TransformQuery,
};
use geotm_macros::Shorthand;
use itertools::Itertools;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::error::Error;
use std::fmt::{Debug, Display};

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("DeleteTile({target:?}, {shape:?})")]
pub struct DeleteTile<K, S> {
    #[serde(bound = "K: Serialize + DeserializeOwned")]
    pub target: K,
    #[serde(bound = "S: Serialize + DeserializeOwned")]
    pub shape: S,
}

impl<K, S> DeleteTile<K, S> {
    pub fn new(target: K, direction: S) -> Self {
        Self {
            target,
            shape: direction,
        }
    }
}

impl TransformQuery for Qry<'_, DeleteTile<Tile, Cardinal>> {
    fn surroundings(&self) -> Option<TransformSurroundings> {
        let axis = self.shape.axis;
        let tile = self.to(self.target);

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

    fn initial_bounds(&self) -> AreaBounds {
        self.to(self.target).bounds()
    }

    fn axis(&self) -> Axis {
        self.shape.axis
    }
}

impl StandardizableQuery for Qry<'_, DeleteTile<Tile, Cardinal>> {
    type Error = TransformError;

    fn to_validated(self) -> Result<Self, Self::Error> {
        if self
            .to(Caret::new(self.target, self.shape))
            .to_group()
            .to_opposable()
            .and_then(LineQuery::to_opposing)
            .is_some()
            || Cardinal::ALL.into_iter().all(|dir| {
                self.to(Caret::new(self.target, dir))
                    .to_neighbours()
                    .is_empty()
            })
        {
            Ok(self)
        } else {
            Err(TransformError::IncompatibleSurroundings)
        }
    }
}

impl<C, K, S, Q, R, E, F> KeyResolver<DeleteTile<K, S>> for C
where
    Q: Copy + Display + Debug + 'static,
    K: Copy + Display + Debug + 'static,
    S: Copy + Display + Debug + 'static,
    R: Copy + Display + Debug + 'static,
    E: Error + 'static,
    F: Error + 'static,
    Self: KeyResolver<K, Resolved = Q, Error = E>,
    Self: ShapeResolver<DeleteTile<Q, S>, Resolved = R, Error = F>,
{
    type Resolved = R;

    type Error = KeyedError<
        DeleteTile<K, S>,
        EitherError<
            <Self as KeyResolver<K>>::Error,
            <Self as ShapeResolver<DeleteTile<Q, S>>>::Error,
        >,
    >;

    fn resolve(&self, key: DeleteTile<K, S>) -> Result<Self::Resolved, Self::Error> {
        (|| {
            let destination = self.resolve(key.target).context(LeftSnafu)?;
            self.resolve_shape(DeleteTile::new(destination, key.shape))
                .context(RightSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl ShapeResolver<DeleteTile<Tile, Cardinal>> for Graph {
    type Resolved = DeleteTile<Tile, Cardinal>;
    type Error = <Qry<'static, DeleteTile<Tile, Cardinal>> as StandardizableQuery>::Error;

    fn resolve_shape(
        &self,
        key: DeleteTile<Tile, Cardinal>,
    ) -> Result<Self::Resolved, Self::Error> {
        Ok(*self.to(key).to_normalized().to_validated()?)
    }
}

impl ShapeResolver<DeleteTile<Tile, Hint<Cardinal>>> for Graph {
    type Resolved = DeleteTile<Tile, Cardinal>;
    type Error = <Self as ShapeResolver<Self::Resolved>>::Error;

    fn resolve_shape(
        &self,
        key: DeleteTile<Tile, Hint<Cardinal>>,
    ) -> Result<Self::Resolved, Self::Error> {
        let target = self.to(key.target);

        let initial_direction = match key.shape {
            Hint::Maybe(dir) => dir,
            Hint::Auto => Cardinal::ALL[0],
        };

        let caret = target.to_side(initial_direction);

        let direction = if caret.to_group().to_opposing().is_some() {
            Some(initial_direction)
        } else {
            let reverse = target.to_side(!initial_direction);

            if reverse.to_group().to_opposing().is_some() {
                Some(!initial_direction)
            } else {
                (!caret.side.axis)
                    .to_cardinals()
                    .into_iter()
                    .find(|&dir| target.to_side(dir).to_group().to_opposing().is_some())
            }
        };

        let direction = direction.unwrap_or_else(|| {
            if caret.to_group().to_opposable().is_some() {
                initial_direction
            } else {
                let reverse = target.to_side(!initial_direction);
                if reverse.to_group().to_opposable().is_some() {
                    !initial_direction
                } else {
                    (!caret.side.axis)
                        .to_cardinals()
                        .into_iter()
                        .find(|&dir| target.to_side(dir).to_group().to_opposable().is_some())
                        .unwrap_or(initial_direction)
                }
            }
        });

        self.resolve_shape(DeleteTile::new(*target, direction))
    }
}

impl ShapeResolver<DeleteTile<Tile, Auto>> for Graph {
    type Resolved = <Self as ShapeResolver<DeleteTile<Tile, Hint<Cardinal>>>>::Resolved;
    type Error = <Self as ShapeResolver<DeleteTile<Tile, Hint<Cardinal>>>>::Error;

    fn resolve_shape(&self, key: DeleteTile<Tile, Auto>) -> Result<Self::Resolved, Self::Error> {
        self.resolve_shape(DeleteTile::new(key.target, Hint::Auto))
    }
}

impl<K, E> ShapeResolver<DeleteTile<Caret<K>, Auto>> for Graph
where
    K: Copy + Display + Debug + 'static,
    E: Error + 'static,
    for<'a> Qry<'a, K>: TryInto<Qry<'a, Tile>, Error = E>,
{
    type Resolved = DeleteTile<Tile, Cardinal>;
    type Error = KeyedError<
        DeleteTile<Caret<K>, Auto>,
        EitherError<E, <Self as ShapeResolver<DeleteTile<Tile, Hint<Cardinal>>>>::Error>,
    >;

    fn resolve_shape(
        &self,
        key: DeleteTile<Caret<K>, Auto>,
    ) -> Result<Self::Resolved, Self::Error> {
        let result = (|| {
            self.resolve_shape(DeleteTile::new(
                *TryInto::<Qry<Tile>>::try_into(self.to(key.target.node)).context(LeftSnafu)?,
                Hint::Maybe(key.target.side),
            ))
            .context(RightSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })?;
        Ok(result)
    }
}

impl UncheckedCommandExecutor<DeleteTile<Tile, Cardinal>> for Graph {
    type Outcome = Nil;

    fn execute(&mut self, command: DeleteTile<Tile, Cardinal>) -> Self::Outcome {
        // first remove cross-axis connections
        for dir in (!command.shape.axis).to_cardinals() {
            let caret = self.to(command.target).to_side(dir);
            let neighbours = caret.to_neighbours();
            if neighbours.is_empty() {
                let sentinel = *caret.to_group().to_sentinel().unwrap().to_sentinel_links();
                self.remove_connection(sentinel, Caret::new(command.target, dir));
            } else {
                // cross-axis connections don't need replacements - the refresh will handle that.
                let side = *caret;
                let neighbours = neighbours.into_iter().map(|qry| *qry).collect_vec();
                for neighbour in neighbours {
                    self.disconnect(side, neighbour)
                }
            }
        }

        // todo: nope, this code is still bad; do it another day

        if let Some(surroundings) = self.to(command).surroundings() {
            let surrounding_area = surroundings.area();
            let mut surrounding_bounds = self.to(surrounding_area).bounds()[command.shape.axis];

            let target = self.to(command.target);
            let surrounding_lines = Sign::ALL.map(|sign| {
                let dir = Cardinal::new(command.shape.axis, sign);
                let caret = target.to_side(dir);
                let adjacent = if let Some(segmented) = surroundings.part(sign) {
                    Some(*self.to(segmented.area()).to_side(!dir))
                } else {
                    surrounding_bounds[sign] = caret.bounds().side_location;
                    None
                };
                (*caret.to_group(), adjacent)
            });

            for (&(side_line, adjacent), &(_, opp_adjacent)) in
                surrounding_lines.iter().zip(surrounding_lines.iter().rev())
            {
                if let Some(adjacent) = adjacent {
                    self.change_connections(adjacent, Some(side_line), opp_adjacent);
                } else {
                    let side_line = self.to(side_line);
                    if side_line
                        .into_iter()
                        .all(|caret| caret.to_neighbours().is_empty())
                    {
                        let sentinel = *side_line.to_sentinel().unwrap().to_sentinel_links();
                        let parts = side_line.into_iter().map(|qry| *qry).collect_vec();
                        for part in parts {
                            self.remove_connection(sentinel, part);
                        }
                    } else {
                        let parts = side_line.into_iter().map(|qry| *qry).collect_vec();
                        for part in parts {
                            let neighbours = self
                                .to(part)
                                .to_neighbours()
                                .into_iter()
                                .map(|qry| *qry)
                                .collect_vec();
                            for neighbour in neighbours {
                                self.remove_connection(Neighbours(neighbour), part);
                            }
                        }
                    }
                }
            }

            self.execute(Transform::new(
                surrounding_area,
                AxisShape::new(command.shape.axis, surrounding_bounds),
            ));
        }

        self.containing_surfaces.remove(command.target.as_ref());
        self.tile_neighbourhoods.remove(command.target.as_ref());
        self.bounds.remove(command.target.as_ref());

        Nil
    }
}
