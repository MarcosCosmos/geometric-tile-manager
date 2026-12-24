use crate::Sign::{Negative, Positive};
use crate::command::UncheckedCommandExecutor;
use crate::command::transform::hint::Hint;
use crate::command::transform::{
    IncompatibleSurroundingsSnafu, SegmentedArea, ShapeResolver, TransformError,
    TransformSurroundings,
};
use crate::error::{EithErr, KeyedError, KeyedSnafu, LeftSnafu, RightSnafu};
use crate::query::KeyResolver;
use crate::query::{Qry, Query};
use crate::{
    Area, AreaBounds, Auto, Axis, Cardinal, Caret, Graph, Line, Nil, Sign, Tile, prelude::*,
    transform_key_resolver,
};
use geotm_macros::Shorthand;
use itertools::Itertools;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::error::Error;
use std::fmt::{Debug, Display};

#[derive(Copy, Clone, Default, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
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
                .to_parallel_opposing()
                .map(|start| {
                    start
                        .to_area(|iter| iter.last())
                        .unwrap()
                        .to_segmented(axis)
                })
        });

        // this is for the special pathological layouts where a tile has absolutely no parallel neighbours.
        TransformSurroundings::new(maybe_neg, maybe_pos).or_else(|| {
            if Cardinal::ALL
                .into_iter()
                .all(|dir| tile.to_side(dir).to_neighbours().is_empty())
            {
                None
            } else {
                // in this case the inward
                let outward_opposing = tile
                    .to_side(self.shape)
                    .to_group()
                    .to_parallel_opposable()
                    .unwrap()
                    .to_parallel_opposing()
                    .unwrap();
                let outward = outward_opposing
                    .to_area(|iter| iter.last())
                    .unwrap()
                    .to_segmented(axis);

                Some(match self.shape.sign {
                    Negative => TransformSurroundings::Negative(outward),
                    Positive => TransformSurroundings::Positive(outward),
                })
            }
        })
    }

    fn initial_bounds(&self) -> AreaBounds {
        self.to(self.target).bounds()
    }

    fn axis(&self) -> Axis {
        self.shape.axis
    }

    fn total_bounds(&self) -> AreaBounds {
        let mut result = self.initial_bounds();
        if let Some(surroundings) = self.surroundings() {
            for sign in Sign::ALL {
                if let Some(part) = surroundings.part(sign) {
                    for axis in Axis::ALL {
                        result[axis] =
                            result[axis].span(&(*self.graph()).to(part.area()).bounds()[axis])
                    }
                }
            }
        }
        result
    }
}

transform_key_resolver!(DeleteTile);

impl<C> ShapeResolver<DeleteTile<Tile, Cardinal>> for C
where
    Self: QueryFactory,
{
    type Resolved = DeleteTile<Tile, Cardinal>;
    type Error = KeyedError<DeleteTile<Tile, Cardinal>, TransformError>;

    fn resolve_shape(
        &self,
        key: DeleteTile<Tile, Cardinal>,
    ) -> Result<Self::Resolved, Self::Error> {
        if self
            .to(Caret::new(key.target, key.shape))
            .to_group()
            .to_parallel_opposable()
            .and_then(LineQuery::to_parallel_opposing)
            .is_some()
            || Cardinal::ALL.into_iter().all(|dir| {
                self.to(Caret::new(key.target, dir))
                    .to_neighbours()
                    .is_empty()
            })
        {
            Ok(key)
        } else {
            IncompatibleSurroundingsSnafu
                .fail()
                .with_context(|_| KeyedSnafu { key })
        }
    }
}

impl<C, R, E> ShapeResolver<DeleteTile<Tile, Hint<Cardinal>>> for C
where
    R: Copy,
    E: Error + 'static,
    C: QueryFactory + ShapeResolver<DeleteTile<Tile, Cardinal>, Resolved = R, Error = E>,
{
    type Resolved = R;
    type Error = E;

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

        let direction = if caret.to_group().to_parallel_opposing().is_some() {
            Some(initial_direction)
        } else {
            let reverse = target.to_side(!initial_direction);

            if reverse.to_group().to_parallel_opposing().is_some() {
                Some(!initial_direction)
            } else {
                (!caret.direction.axis)
                    .to_cardinals()
                    .into_iter()
                    .find(|&dir| {
                        target
                            .to_side(dir)
                            .to_group()
                            .to_parallel_opposing()
                            .is_some()
                    })
            }
        };

        let direction = direction.unwrap_or_else(|| {
            if caret.to_group().to_parallel_opposable().is_some() {
                initial_direction
            } else {
                let reverse = target.to_side(!initial_direction);
                if reverse.to_group().to_parallel_opposable().is_some() {
                    !initial_direction
                } else {
                    (!caret.direction.axis)
                        .to_cardinals()
                        .into_iter()
                        .find(|&dir| {
                            target
                                .to_side(dir)
                                .to_group()
                                .to_parallel_opposable()
                                .is_some()
                        })
                        .unwrap_or(initial_direction)
                }
            }
        });

        self.resolve_shape(DeleteTile::new(*target, direction))
    }
}

impl<C, R, E> ShapeResolver<DeleteTile<Tile, Auto>> for C
where
    R: Copy,
    E: Error + 'static,
    Self: ShapeResolver<DeleteTile<Tile, Hint<Auto>>, Resolved = R, Error = E>,
{
    type Resolved = R;
    type Error = E;

    fn resolve_shape(&self, key: DeleteTile<Tile, Auto>) -> Result<Self::Resolved, Self::Error> {
        self.resolve_shape(DeleteTile::new(key.target, Hint::Auto))
    }
}

impl<C, K, R, E, F> ShapeResolver<DeleteTile<Caret<K>, Auto>> for C
where
    K: Copy + Display + Debug + 'static,
    R: Copy,
    E: Error + 'static,
    F: Error + 'static,
    for<'a> Qry<'a, K>: TryInto<Qry<'a, Tile>, Error = E>,
    Self: QueryFactory + ShapeResolver<DeleteTile<Tile, Hint<Cardinal>>, Resolved = R, Error = F>,
{
    type Resolved = R;
    type Error = KeyedError<DeleteTile<Caret<K>, Auto>, EithErr<E, F>>;

    fn resolve_shape(
        &self,
        key: DeleteTile<Caret<K>, Auto>,
    ) -> Result<Self::Resolved, Self::Error> {
        let result = (|| {
            self.resolve_shape(DeleteTile::new(
                *TryInto::<Qry<Tile>>::try_into(self.to(key.target.node)).context(LeftSnafu)?,
                Hint::Maybe(key.target.direction),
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
        // first gather repair data for the eventual transform and connection refresh
        let surrounding_data = self.to(command).surroundings().map(|surroundings| {
            let bounds = self.to(command).total_bounds()[command.shape.axis];
            let [cross_neg, cross_pos] = (!command.shape.axis).to_cardinals();
            match surroundings {
                TransformSurroundings::Negative(segmented) => {
                    let [neg_corner, pos_corner] =
                        Cardinal::new(command.shape.axis, Negative).to_diagonals();
                    (
                        [
                            self.to(Line::new(
                                segmented.segments[0][neg_corner],
                                command.target,
                                cross_neg,
                            ))
                            .to_all_opposing()
                            .key(),
                            self.to(Line::new(
                                segmented.segments.iter().last().unwrap()[pos_corner],
                                command.target,
                                cross_pos,
                            ))
                            .to_all_opposing()
                            .key(),
                        ],
                        bounds,
                        segmented,
                        Some(Negative),
                    )
                }
                TransformSurroundings::Positive(segmented) => {
                    let [neg_corner, pos_corner] =
                        Cardinal::new(command.shape.axis, Positive).to_diagonals();
                    (
                        [
                            self.to(Line::new(
                                command.target,
                                segmented.segments[0][neg_corner],
                                cross_neg,
                            ))
                            .to_all_opposing()
                            .key(),
                            self.to(Line::new(
                                command.target,
                                segmented.segments.iter().last().unwrap()[pos_corner],
                                cross_pos,
                            ))
                            .to_all_opposing()
                            .key(),
                        ],
                        bounds,
                        segmented,
                        Some(Positive),
                    )
                }
                TransformSurroundings::Bidirectional(mut neg, pos) => {
                    neg.segments.extend(pos.segments);
                    let area = self.to(neg.area());
                    (
                        [
                            area.to_side(cross_neg).to_all_opposing().key(),
                            area.to_side(cross_pos).to_all_opposing().key(),
                        ],
                        bounds,
                        neg,
                        None,
                    )
                }
            }
        });

        // then remove cross-axis connections
        for dir in (!command.shape.axis).to_cardinals() {
            let caret = self.to(command.target).to_side(dir);
            if let Some(sentinel) = caret.to_sentinel() {
                self.remove_connection(
                    *sentinel.to_sentinel_links(),
                    Caret::new(command.target, dir),
                );
            } else {
                // cross-axis connections don't need replacements yet, they won't be known until after the transform
                let side = *caret;
                let neighbours = caret.to_neighbours().into_iter().keys().collect_vec();
                for neighbour in neighbours {
                    self.disconnect(side, neighbour)
                }
            }
        }

        let target = self.to(command.target);
        let surrounding_lines = Sign::ALL.map(|sign| {
            let dir = Cardinal::new(command.shape.axis, sign);
            let caret = target.to_side(dir);
            let adjacent = if caret.to_sentinel().is_some() {
                None
            } else {
                let neighbours = caret.to_neighbours();
                Some(Line::new(
                    neighbours.into_iter().next().unwrap().node,
                    neighbours.into_iter().next_back().unwrap().node,
                    !dir,
                ))
            };
            (*caret.to_group(), adjacent)
        });

        match surrounding_lines {
            [(neg, Some(neg_opp)), (pos, Some(pos_opp))] => {
                // this order of operations is important as otherwise the reconnections may not happen
                self.change_neighbours(neg_opp, Some(neg), Some(pos_opp));
                self.change_neighbours(pos_opp, Some(pos), None);
            }
            [(inner, Some(inner_opp)), (outer, None)]
            | [(outer, None), (inner, Some(inner_opp))] => {
                self.change_neighbours(inner_opp, Some(inner), None);
                self.change_sentinel_links(
                    *self.to(outer).to_sentinel().unwrap().to_sentinel_links(),
                    Some(outer),
                    Some(inner_opp),
                );
            }
            [(neg, None), (pos, None)] => {
                self.change_sentinel_links(
                    *self.to(neg).to_sentinel().unwrap().to_sentinel_links(),
                    Some(neg),
                    None,
                );
                self.change_sentinel_links(
                    *self.to(pos).to_sentinel().unwrap().to_sentinel_links(),
                    Some(pos),
                    None,
                );
            }
        }

        self.containing_surfaces.remove(command.target.as_ref());
        self.tile_neighbourhoods.remove(command.target.as_ref());
        self.bounds.remove(command.target.as_ref());

        if let Some((cross_opposing_lines, desired_bounds, segmented, solo_side)) = surrounding_data
        {
            let area = segmented.area();

            // if we were a singular sided surround, and we naively transformed just the segmented area, then we might have some stray nodes sticking out into us.
            // the safe thing to do is apply an in-place transform to the new opposing line resulting from our newly changed connections,
            // with a special affected area that is uniquely larger than the official cropped area of that opposing section.
            if let Some(sign) = solo_side {
                let surround_start = self.to(area.side(Cardinal::new(command.shape.axis, !sign)));
                let start_bounds = surround_start.bounds();
                if let Some(opp_line) = surround_start.to_all_opposing() {
                    let gap = surround_start.to_surface().gap();
                    let opp_area = Area::from_lines(
                        *opp_line,
                        Line {
                            direction: !opp_line.direction,
                            ..*opp_line
                        },
                    );
                    let mut desired_opp_bounds = self.to(opp_area).bounds()[command.shape.axis];
                    let mut affected_bounds = desired_opp_bounds;
                    affected_bounds[sign] = start_bounds.side_location;
                    desired_opp_bounds[sign] = (sign).select(
                        desired_opp_bounds[!sign],
                        desired_bounds[!sign] + (!sign * gap as i32),
                    );

                    self.resize_area(
                        opp_area,
                        command.shape.axis,
                        Some(affected_bounds),
                        desired_opp_bounds,
                        None,
                        Positive,
                    );

                    for sign in Sign::ALL {
                        let cross_side = self
                            .to(opp_area)
                            .to_side(Cardinal::new(!command.shape.axis, sign));
                        if let Some(cross_opposing) = cross_side.to_all_opposing() {
                            self.refresh_tile_connections(*cross_side, *cross_opposing);
                        }
                    }
                }
            }

            // we can't use the transform command directly here because the cross-axis connections won't be established until the surroundings are properly positioned.
            self.resize_area(
                segmented.area(),
                command.shape.axis,
                Some(desired_bounds),
                desired_bounds,
                None,
                Positive,
            );

            for opposing_line in cross_opposing_lines.into_iter().flatten() {
                self.refresh_tile_connections(
                    *self.to(area).to_side(!opposing_line.direction),
                    opposing_line,
                )
            }
        }

        Nil
    }
}
