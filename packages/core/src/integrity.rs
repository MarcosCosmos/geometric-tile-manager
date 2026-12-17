use crate::Sign::{Negative, Positive};
use crate::surface::SurfaceInformation;
use crate::{Axis, BoundedInformation, BoundsAlignment, Cardinal, CaretQuery, GapBoundedQuery, Graph, InteriorQuery, Node, SentinelQuery, SidedQuery, ToVariantsQuery};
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
            assert!(bounds[axis][Negative] <= bounds[axis][Positive]);
        }
        for dir in Cardinal::ALL {
            let caret =  node.to_side(dir);
            let neighbours = caret.to_neighbours();
            for neighbour in neighbours {
                assert!(neighbour.to_neighbours().into_iter().any(|reverse_neighbour| reverse_neighbour.node == *node))
            }
            for (current, next) in neighbours.into_iter().zip(neighbours.into_iter().skip(1)) {
                assert!(current <= next); // relative order of neighbours is correct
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
                        assert_ne!(caret.side, neighbour.side);
                        let neighbour_bounds = neighbour.bounds();
                        let neighbour_node_bounds = neighbour.to_node().bounds();
                        

                        if caret_bounds.axis_bounds.distance_between(&neighbour_bounds.axis_bounds) >= gap {
                                panic!("Tile neighbours should always be within the gap distance of each other along the axis of their length");
                        }
                        
                        if bounds[dir.axis].extent() >= gap && neighbour_node_bounds[dir.axis].extent() >= gap {
                            assert_eq!(i32::abs_diff(caret_bounds.side_location, neighbour_bounds.side_location) as i32, gap);
                        }
                    }
                }
            },
            Node::Surface(surface) => {
                for dir in Cardinal::ALL {
                    let caret = surface.to_side(dir);
                    let bounds = caret.bounds();
                    let interior_line = surface.to_side(dir).to_sentinel_links();
                    for contained_caret in interior_line.into_iter() {
                        let contained_bounds = contained_caret.bounds();
                        assert_eq!(bounds.side_location, contained_bounds.side_location);
                    }
                    for (current, next) in interior_line.into_iter().zip(interior_line.into_iter().skip(1)) {
                        assert!(current <= next); // relative order of the interior sentinels is correct
                    }
                    let neighbours = caret.to_neighbours();
                    for neighbour in neighbours.into_iter() {
                        assert_eq!(caret.side, neighbour.side);
                    }
                }
            },
        }
    }
}