use crate::Sign::{Negative, Positive};
use crate::prelude::*;
use crate::surface::SurfaceInformation;
use crate::{caret, Axis, Cardinal, Graph, Node};
use std::error::Error;
use std::fmt::{Display, Formatter};
use snafu::{FromString, Whatever};

/// Validates the integrity of this component of the graph.
/// In general this is a debug utility and you should panic on failure.  
pub trait Validate: Sized {
    type Error: Error + 'static;

    fn validate(self) -> Result<Self, Self::Error> {
        Ok(self)
    }
}

pub struct IntegrityErrors(Vec<Whatever>);

impl Display for IntegrityErrors {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("IntegrityErrors").field_with(|f| {
            let mut list = f.debug_list();
            for err in &self.0 {
                list.entry_with(|fmt| Display::fmt(&err, fmt));
            }
            list.finish()
        }).finish()
    }
}

pub fn assert_graph_integrity(graph: &Graph) -> Result<(), IntegrityErrors> {
    let mut errs: Vec<Whatever> = Vec::new();
    for node in graph.nodes() {
        let bounds = node.bounds();
        for axis in Axis::ALL {
            if bounds[axis][Negative] > bounds[axis][Positive] {
                errs.push(Whatever::without_source(format!(
                    "Integrity failure @ {}.bounds()[{axis}] is inverted. {}",
                    *node, bounds[axis]
                )));
            }
        }
        for dir in Cardinal::ALL {
            let caret = node.to_side(dir);
            let neighbours = caret.to_neighbours();
            for neighbour in neighbours {
                if !neighbour
                    .to_neighbours()
                    .into_iter()
                    .any(|reverse_neighbour| reverse_neighbour.node == *node)
                {
                    errs.push(Whatever::without_source(format!(
                        "Integrity failure @ {}: Neighbour {} does not have a reciprocal connection.",
                        *caret.to_neighbours(),
                        *neighbour.to_neighbours()
                    )));
                }
            }
            for (current, next) in neighbours.into_iter().zip(neighbours.into_iter().skip(1)) {
                if current > next {
                    errs.push(Whatever::without_source(format!(
                        "Integrity failure @ {}: {} and {} are arranged in the wrong order.",
                        *caret.to_neighbours(),
                        *current,
                        *next
                    )));
                }
            }
        }

        match node.variants() {
            Node::Tile(tile) => {
                let bounds = tile.bounds();
                let surface = tile.to_surface();
                let gap = surface.gap();
                for dir in Cardinal::ALL {
                    let caret = tile.to_side(dir);
                    let caret_bounds = caret.bounds();
                    let neighbours = caret.to_neighbours();
                    for neighbour in neighbours.into_iter() {
                        if neighbour.direction == caret.direction {
                            errs.push(Whatever::without_source(format!(
                                "Integrity failure @ {}: neighbour {} is facing in the wrong direction.",
                                *neighbours, *neighbour
                            )));
                        }
                        let neighbour_bounds = neighbour.bounds();
                        let neighbour_node_bounds = neighbour.to_node().bounds();

                        let distance = caret_bounds
                            .axis_bounds
                            .abs_diff(&neighbour_bounds.axis_bounds);
                        if distance >= gap as u32 {
                            errs.push(Whatever::without_source(format!(
                                "Integrity failure @ {}: parallel distance to neighbour {} is {distance} which is >= the local gap configuration ({gap}, should be less).",
                                *neighbours, *neighbour
                            )));
                        }

                        let distance = match dir.sign {
                            Positive => neighbour_bounds.side_location - caret_bounds.side_location,
                            Negative => caret_bounds.side_location - neighbour_bounds.side_location,
                        };

                        if bounds[dir.axis].extent() >= gap as u32
                            && neighbour_node_bounds[dir.axis].extent() >= gap as u32
                        {
                            if distance != gap as i32 {
                                errs.push(Whatever::without_source(format!(
                                    "Integrity failure @ {}: opposing distance to neighbour {} is {distance} which does not match the local gap configuration ({gap}) even though they do not appear to be overcrowded.",
                                    *neighbours, *neighbour
                                )));
                            }
                        } else {
                            if distance < 0 {
                                errs.push(Whatever::without_source(format!(
                                    "Integrity failure @ {}: opposing distance to neighbour {} is 'negative', implying that the tiles intersect or are incorrectly ordered. The distance found was: {distance}",
                                    *neighbours, *neighbour
                                )));
                            }
                        }
                    }
                }
            }
            Node::Surface(surface) => {
                for dir in Cardinal::ALL {
                    let caret = surface.to_side(dir);
                    let bounds = caret.bounds();
                    let sentinel_links = surface.to_side(dir).to_sentinel_links();
                    for contained_caret in sentinel_links.into_iter() {
                        let contained_bounds = contained_caret.bounds();
                        if contained_bounds.side_location != bounds.side_location {
                            errs.push(Whatever::without_source(format!(
                                "Integrity failure @ {}: interior neighbour {}'s side_location is {} which does not match the corresponding surface edge ({})",
                                *sentinel_links,
                                *contained_caret,
                                contained_bounds.side_location,
                                bounds.side_location
                            )));
                        }
                    }
                    for (current, next) in sentinel_links
                        .into_iter()
                        .zip(sentinel_links.into_iter().skip(1))
                    {
                        if current > next {
                            errs.push(Whatever::without_source(format!(
                                "Integrity failure @ {}: {} and {} are arranged in the wrong order.",
                                *sentinel_links, *current, *next
                            )));
                        }
                    }
                    let neighbours = caret.to_neighbours();
                    for neighbour in neighbours.into_iter() {
                        if neighbour.direction == caret.direction {
                            errs.push(Whatever::without_source(format!(
                                "Integrity failure @ {}: neighbour {} is facing in the wrong direction.",
                                *neighbours, *neighbour
                            )));
                        }
                    }
                }
            }
        }
    }

    if errs.len() > 1 {
        Err(IntegrityErrors(errs))
    } else {
        Ok(())
    }
}
