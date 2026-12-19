use crate::Sign::{Negative, Positive};
use crate::surface::SurfaceInformation;
use crate::{
    Axis, BoundedInformation, Cardinal, CaretQuery, Graph, InteriorQuery, Node, SentinelQuery,
    SidedQuery, ToVariantsQuery,
};
use std::error::Error;

/// Validates the integrity of this component of the graph.
/// In general this is a debug utility and you should panic on failure.  
pub trait Validate: Sized {
    type Error: Error + 'static;

    fn validate(self) -> Result<Self, Self::Error> {
        Ok(self)
    }
}

pub fn assert_graph_integrity(graph: &Graph) {
    for node in graph {
        let bounds = node.bounds();
        for axis in Axis::ALL {
            if bounds[axis][Negative] > bounds[axis][Positive] {
                eprintln!(
                    "Integrity failure @ {}.bounds()[{axis}] is inverted. {}",
                    *node, bounds[axis]
                );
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
                    eprintln!(
                        "Integrity failure @ {}: Neighbour {} does not have a reciprocal connection.",
                        *caret.to_neighbours(),
                        *neighbour.to_neighbours()
                    );
                }
            }
            for (current, next) in neighbours.into_iter().zip(neighbours.into_iter().skip(1)) {
                if current > next {
                    eprintln!(
                        "Integrity failure @ {}: {} and {} are arranged in the wrong order.",
                        *caret.to_neighbours(),
                        *current,
                        *next
                    );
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
                            eprintln!(
                                "Integrity failure @ {}: neighbour {} is facing in the wrong direction.",
                                *neighbours, *neighbour
                            );
                        }
                        let neighbour_bounds = neighbour.bounds();
                        let neighbour_node_bounds = neighbour.to_node().bounds();

                        let distance = caret_bounds
                            .axis_bounds
                            .distance_between(&neighbour_bounds.axis_bounds);
                        if distance >= gap {
                            eprintln!(
                                "Integrity failure @ {}: parallel distance to neighbour {} is {distance} which exceeds the local gap configuration ({gap}).",
                                *neighbours, *neighbour
                            );
                        }

                        if bounds[dir.axis].extent() >= gap
                            && neighbour_node_bounds[dir.axis].extent() >= gap
                        {
                            let distance = i32::abs_diff(
                                caret_bounds.side_location,
                                neighbour_bounds.side_location,
                            );
                            if distance != gap as u32 {
                                eprintln!(
                                    "Integrity failure @ {}: opposing distance to neighbour {} is {distance} which does not match the local gap configuration ({gap}) even though they do not appear to be overcrowded.",
                                    *neighbours, *neighbour
                                );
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
                            eprintln!(
                                "Integrity failure @ {}: interior neighbour {}'s side_location is {} which does not match the corresponding surface edge ({})",
                                *sentinel_links,
                                *contained_caret,
                                contained_bounds.side_location,
                                bounds.side_location
                            )
                        }
                    }
                    for (current, next) in sentinel_links
                        .into_iter()
                        .zip(sentinel_links.into_iter().skip(1))
                    {
                        if current > next {
                            eprintln!(
                                "Integrity failure @ {}: {} and {} are arranged in the wrong order.",
                                *sentinel_links, *current, *next
                            );
                        }
                    }
                    let neighbours = caret.to_neighbours();
                    for neighbour in neighbours.into_iter() {
                        if neighbour.direction == caret.direction {
                            eprintln!(
                                "Integrity failure @ {}: neighbour {} is facing in the wrong direction.",
                                *neighbours, *neighbour
                            );
                        }
                    }
                }
            }
        }
    }
}
