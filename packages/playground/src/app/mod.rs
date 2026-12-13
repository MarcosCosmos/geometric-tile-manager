use eframe::emath::{Rect, Vec2};
use eframe::epaint::{CornerRadius, Stroke};
use egui::epaint::RectShape;
use egui::{Color32, Rangef, Sense, StrokeKind};
use geotm_core::prelude::*;
use geotm_core::*;
use geotm_core::Axis::*;
use geotm_core::Sign::*;

pub mod test;

#[derive(Default)]
pub struct Playground {
    manager: TileManager,
    frames: Vec<Box<dyn FnOnce(&mut Playground)>>,
}

#[cfg(test)]
mod tests {
    use crate::app::Playground;

    #[test]
    fn run_commands() {
        let mut playground = Playground::new_with_frames();
        while let Some(task) = playground.frames.pop() {
            task(&mut playground);
        }
    }
}

impl Playground {
    pub(crate) fn new_with_frames() -> Self {
        // Customize egui here with cc.egui_ctx.set_fonts and cc.egui_ctx.set_global_style.
        // Restore app state using cc.storage (requires the "persistence" feature).
        // Use the cc.gl (a glow::Context) to create graphics shaders and buffers that you can use
        // for e.g. egui::PaintCallback.
        let mut result = Playground {
            frames: vec![
                Box::new(|state| {
                    state.manager.try_execute(AddSurface(SurfaceShape::new(
                        10,
                        AreaBounds::new(AxisBounds::new(50, 450), AxisBounds::new(50, 450)),
                    ))).unwrap();
                }),
                Box::new(|state| {
                    state.manager
                        .try_execute(AddTile::new(Caret::new(Current, WEST), Auto))
                        .unwrap();
                }),
                Box::new(|state| {
                    state.manager
                        .try_execute(AddTile::new(Caret::new(Current, WEST), Auto))
                        .unwrap();
                }),
                Box::new(|state| {
                    state.manager
                        .try_execute(AddTile::new(Caret::new(Current, WEST), Auto))
                        .unwrap();
                }),
                Box::new(|state| {
                    state.manager
                        .try_execute(AddTile::new(Caret::new(Current, NORTH), Auto))
                        .unwrap();
                }),
                Box::new(|state| {
                    state.manager
                        .try_execute(Focus(EAST))
                        .unwrap();
                }),

                Box::new(|state| {
                    state.manager
                        .try_execute(DeleteTile::new(Current, Auto))
                        .unwrap();
                }),
                // Box::new(|state| {
                //     let surface = state
                //         .graph
                //         .iter()
                //         .find_map(|node| node.variants().surface())
                //         .unwrap();
                //     let east_side = *surface.to_side(EAST).to_interior().unwrap();
                //
                //     state
                //         .graph
                //         .try_execute(AddTile::new(east_side, AxisBounds::new(380, 450)))
                //         .unwrap();
                // }),
                // Box::new(|state| {
                //     let surface = state
                //         .graph
                //         .iter()
                //         .find_map(|node| node.variants().surface())
                //         .unwrap();
                //     let east_side = *surface.to_side(EAST).to_interior().unwrap();
                //
                //     state
                //         .graph
                //         .try_execute(AddTile::new(east_side, AxisBounds::new(380, 450)))
                //         .unwrap();
                // }),
                // Box::new(|state| {
                //     let surface = state
                //         .graph
                //         .iter()
                //         .find_map(|node| node.variants().surface())
                //         .unwrap();
                //     let east_side = *surface.to_side(EAST).to_interior().unwrap();
                //
                //     state
                //         .graph
                //         .try_execute(AddTile::new(east_side, AxisBounds::new(380, 450)))
                //         .unwrap();
                // }),
                // Box::new(|state| {
                //     let surface = state
                //         .graph
                //         .iter()
                //         .find_map(|node| node.variants().surface())
                //         .unwrap();
                //
                //     let north_side = *surface.to_side(NORTH).to_interior().unwrap();
                //
                //     state
                //         .graph
                //         .try_execute(AddTile::new(north_side, AxisBounds::new(50, 150)))
                //         .unwrap();
                // }),
                // Box::new(|state| {
                //     let surface = state
                //         .graph
                //         .iter()
                //         .find_map(|node| node.variants().surface())
                //         .unwrap();
                //
                //     let north_side = *surface.to_side(NORTH).to_interior().unwrap();
                //     state
                //         .graph
                //         .try_execute(AddTile::new(north_side, AxisBounds::new(50, 200)))
                //         .unwrap();
                // }),
                // Box::new(|state| {
                //     let surface = state
                //         .graph
                //         .iter()
                //         .find_map(|node| node.variants().surface())
                //         .unwrap();
                //
                //     state
                //         .graph
                //         .try_execute(Transform::new(
                //             *surface,
                //             SurfaceShape::new(30, surface.bounds()),
                //         ))
                //         .unwrap();
                // }),
                // Box::new(|state| {
                //     let surface = state
                //         .graph
                //         .iter()
                //         .find_map(|node| node.variants().surface())
                //         .unwrap();
                //     let bottom_left_tile = surface
                //         .to_side(SOUTH)
                //         .to_sentinel_links()
                //         .into_iter()
                //         .next()
                //         .unwrap()
                //         .to_node();
                //
                //     println!("{}", *bottom_left_tile);
                //
                //     state
                //         .graph
                //         .try_execute(DeleteTile::new(*bottom_left_tile.to_side(EAST)))
                //         .unwrap();
                // }),
            ],
            ..Default::default()
        };
        result.frames.reverse();
        result
    }
    pub(crate) fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        Self::new_with_frames()
    }
}

impl eframe::App for Playground {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            egui::Frame::dark_canvas(ui.style()).show(ui, |ui| {
                let (resp, painter) = ui.allocate_painter(
                    Vec2::new(ui.available_width(), ui.available_height()),
                    Sense::click_and_drag(),
                );
                let _canvas = resp.rect;

                let pixels_per_point = ui.pixels_per_point();
                let _pixel_size = 1.0 / pixels_per_point;

                if let Some(task) = self.frames.pop() {
                    task(self);
                    println!("result: {:#?}", self.manager.graph());
                }

                for node in self
                    .manager
                    .iter()
                    .filter_map(|node| node.variants().surface())
                {
                    let bounds = node.bounds();
                    let shape = RectShape::new(
                        Rect::from_x_y_ranges(
                            Rangef::new(
                                bounds[Horizontal][Negative] as f32,
                                bounds[Horizontal][Positive] as f32,
                            ),
                            Rangef::new(
                                bounds[Vertical][Negative] as f32,
                                bounds[Vertical][Positive] as f32,
                            ),
                        ),
                        CornerRadius::ZERO,
                        Color32::BLACK,
                        Stroke::new(2f32, Color32::RED),
                        StrokeKind::Outside,
                    );
                    // println!("{:}: {:} -> {:}", *node, node.kind(), bounds);
                    //
                    // println!(
                    //     "{NORTH} {:}",
                    //     Query::<NeighbourTiles>::from(node.to_side(NORTH))
                    //         .into_iter()
                    //         .map(|node| *node)
                    //         .format(",")
                    // );
                    // println!(
                    //     "{SOUTH} {:}",
                    //     Query::<NeighbourTiles>::from(node.to_side(SOUTH))
                    //         .into_iter()
                    //         .map(|node| *node)
                    //         .format(",")
                    // );
                    // println!(
                    //     "{WEST} {:}",
                    //     Query::<NeighbourTiles>::from(node.to_side(EAST))
                    //         .into_iter()
                    //         .map(|node| *node)
                    //         .format(",")
                    // );
                    // println!(
                    //     "{EAST} {:}",
                    //     Query::<NeighbourTiles>::from(node.to_side(WEST))
                    //         .into_iter()
                    //         .map(|node| *node)
                    //         .format(",")
                    // );
                    painter.add(shape);
                }
                for node in self.manager.iter().filter_map(|node| node.variants().tile()) {
                    let bounds = node.bounds();
                    let shape = RectShape::new(
                        Rect::from_x_y_ranges(
                            Rangef::new(
                                bounds[Horizontal][Negative] as f32,
                                bounds[Horizontal][Positive] as f32,
                            ),
                            Rangef::new(
                                bounds[Vertical][Negative] as f32,
                                bounds[Vertical][Positive] as f32,
                            ),
                        ),
                        CornerRadius::ZERO,
                        Color32::TRANSPARENT,
                        Stroke::new(1f32, Color32::WHITE),
                        StrokeKind::Inside,
                    );
                    // println!("{:}: {:} -> {:}", *node, node.kind(), bounds);
                    painter.add(shape);
                }
            });
        });

        // if self.frames.is_empty() {
        //     exit(0)
        // }
    }
}
