use std::process::exit;
use eframe::emath::{Rect, Vec2};
use eframe::epaint::{CornerRadius, Stroke};
use egui::epaint::RectShape;
use egui::{Color32, Rangef, Sense, StrokeKind};
use geotm_core::command::add::Add;
use geotm_core::command::transform::Transform;
use geotm_core::command::{CommandExecutor, RawCommandExecutor};
use geotm_core::geometry::Axis::{Horizontal, Vertical};
use geotm_core::geometry::Sign::{Negative, Positive};
use geotm_core::geometry::{AreaBounds, AxisBounds, EAST, NORTH, WEST};
use geotm_core::graph::Graph;
use geotm_core::key::Nil;
use geotm_core::node::NodeQuery;
use geotm_core::query::{Bounded, ElementInformation, ElementKind, ToQuery};
use geotm_core::surface::{SentinelQuery, Surface, SurfaceGeometry};
use geotm_util::focus::FocusState;
use serde::{Deserialize, Serialize};

pub mod test;

#[derive(Default)]
pub struct Playground {
    graph: Graph,
    focus_state: FocusState,
    frames: Vec<Box<dyn FnOnce(&mut Playground)>>,
}

#[cfg(test)]
mod tests {
    use crate::app::Playground;

    #[test]
    fn run_commands() {
        let mut playground = Playground::new_with_frames();
        while let Some(task)= playground.frames.pop() {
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
                    state.graph.execute(Add::new(
                        Nil,
                        SurfaceGeometry::new(
                            10,
                            AreaBounds::new(AxisBounds::new(50, 450), AxisBounds::new(50, 450)),
                        ),
                    ));
                }),
                Box::new(|state| {
                    let surface = state.graph.to(Surface(
                        state
                            .graph
                            .iter()
                            .find(|node| node.kind() == ElementKind::Surface)
                            .unwrap()
                            .0,
                    ));
                    let surface_bounds = surface.bounds();
                    let west_side = *surface.to_side(WEST);
                    state
                        .graph
                        .try_execute(Add::new(west_side, surface_bounds[Horizontal]))
                        .unwrap();
                }),
                Box::new(|state| {
                    let surface = state.graph.to(Surface(
                        state
                            .graph
                            .iter()
                            .find(|node| node.kind() == ElementKind::Surface)
                            .unwrap()
                            .0,
                    ));
                    let east_side = *surface
                        .to_side(EAST)
                        .to_interior()
                        .unwrap();

                    state.graph
                        .try_execute(Add::new(east_side, AxisBounds::new(380, 450)))
                        .unwrap();
                }),
                Box::new(|state| {
                    let surface = state.graph.to(Surface(
                        state
                            .graph
                            .iter()
                            .find(|node| node.kind() == ElementKind::Surface)
                            .unwrap()
                            .0,
                    ));
                    let east_side = *surface
                        .to_side(EAST)
                        .to_interior()
                        .unwrap();

                    state.graph
                        .try_execute(Add::new(east_side, AxisBounds::new(380, 450)))
                        .unwrap();
                }),
                Box::new(|state| {
                    let surface = state.graph.to(Surface(
                        state
                            .graph
                            .iter()
                            .find(|node| node.kind() == ElementKind::Surface)
                            .unwrap()
                            .0,
                    ));
                    let east_side = *surface
                        .to_side(EAST)
                        .to_interior()
                        .unwrap();

                    state.graph
                        .try_execute(Add::new(east_side, AxisBounds::new(380, 450)))
                        .unwrap();
                }),
                Box::new(|state| {
                    let surface = state.graph.to(Surface(
                        state
                            .graph
                            .iter()
                            .find(|node| node.kind() == ElementKind::Surface)
                            .unwrap()
                            .0,
                    ));

                    let north_side = *surface
                        .to_side(NORTH)
                        .to_interior()
                        .unwrap();

                    state.graph
                        .try_execute(Add::new(north_side, AxisBounds::new(50, 150)))
                        .unwrap();
                }),
                Box::new(|state| {
                    let surface = state.graph.to(Surface(
                        state
                            .graph
                            .iter()
                            .find(|node| node.kind() == ElementKind::Surface)
                            .unwrap()
                            .0,
                    ));

                    let north_side = *surface
                        .to_side(NORTH)
                        .to_interior()
                        .unwrap();
                    state.graph
                        .try_execute(Add::new(north_side, AxisBounds::new(50, 200)))
                        .unwrap();
                }),
                Box::new(|state| {
                    let surface = state.graph.to(Surface(
                        state
                            .graph
                            .iter()
                            .find(|node| node.kind() == ElementKind::Surface)
                            .unwrap()
                            .0,
                    ));

                    state.graph.try_execute(Transform::new(
                        *surface,
                        Horizontal,
                        SurfaceGeometry::new(30, surface.bounds()),
                    )).unwrap();
                }),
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

                if let Some(task)= self.frames.pop() {
                    task(self);
                    println!("result: {:#?}", self.graph);
                }

                for node in self
                    .graph
                    .iter()
                    .filter(|node| node.kind() == ElementKind::Surface)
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
                for node in self
                    .graph
                    .iter()
                    .filter(|node| node.kind() == ElementKind::Tile)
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
