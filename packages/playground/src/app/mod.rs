use eframe::emath::{Rect, Vec2};
use eframe::epaint::{CornerRadius, Stroke};
use egui::epaint::{CircleShape, RectShape};
use egui::{Color32, Key, Modifiers, PointerButton, Pos2, Rangef, Sense, Shape, StrokeKind};
use geotm_core::Axis::*;
use geotm_core::Sign::*;
use geotm_core::prelude::*;
use geotm_core::*;
use std::fmt::Display;

pub mod test;

pub const TILE_STROKE: Stroke = Stroke {
    width: 1f32,
    color: Color32::WHITE,
};
pub const SURFACE_STROKE: Stroke = Stroke {
    width: 2f32,
    color: Color32::RED,
};

pub const CROSSHAIR_EXTENT: i32 = 10;
pub const CROSSHAIR_STROKE: Stroke = Stroke {
    width: 2f32,
    color: Color32::LIGHT_BLUE,
};

pub const DOT_FILL: Color32 = Color32::TRANSPARENT;
pub const DOT_RADIUS: f32 = 3f32;
pub const DOT_STROKE: Stroke = Stroke {
    width: 1f32,
    color: Color32::LIGHT_BLUE,
};

pub const FOCUS_STROKE: Stroke = Stroke {
    width: 2f32,
    color: Color32::LIGHT_BLUE,
};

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

pub trait LogExt<T, E> {
    fn log(&self);
}

pub trait DebugLogExt<T, E> {
    fn log(&self);
}

impl<T, E> LogExt<T, E> for Result<T, E>
where
    T: Display,
    E: Display,
{
    fn log(&self) {
        match self {
            Ok(data) => println!("{}", data),
            Err(err) => eprintln!("{}", err),
        }
    }
}
impl<E> DebugLogExt<(), E> for Result<(), E>
where
    E: Display,
{
    fn log(&self) {
        match self {
            Ok(data) => println!("{:?}", data),
            Err(err) => eprintln!("{}", err),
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
                    state
                        .manager
                        .try_execute(AddSurface(SurfaceShape::new(
                            10,
                            AreaBounds::new(AxisBounds::new(50, 450), AxisBounds::new(50, 450)),
                        )))
                        .log()
                }),
                Box::new(|state| {
                    state
                        .manager
                        .try_execute(
                            AddTile::new(Caret::new(Current, WEST), Auto)
                        )
                        .log()
                }),
                Box::new(|state| {
                    state
                        .manager
                        .try_execute(AddTile::new(Caret::new(Current, WEST), Auto))
                        .log()
                }),
                Box::new(|state| {
                    state
                        .manager
                        .try_execute(AddTile::new(Caret::new(Current, WEST), Auto))
                        .log()
                }),
                Box::new(|state| {
                    state
                        .manager
                        .try_execute(AddTile::new(Caret::new(Current, NORTH), Auto))
                        .log()
                }),
                Box::new(|state| state.manager.try_execute(Focus(EAST)).log()),
                Box::new(|state| {
                    state
                        .manager
                        .try_execute(DeleteTile::new(Current, Auto))
                        .log()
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
                } else {
                    ui.ctx().input(|input| {
                        for event in &input.events {
                            match event {
                                egui::Event::Key {
                                    key,
                                    modifiers,
                                    pressed: true,
                                    ..
                                } if matches!(
                                    key,
                                    Key::ArrowLeft
                                        | Key::ArrowRight
                                        | Key::ArrowUp
                                        | Key::ArrowDown
                                ) =>
                                {
                                    let direction = match key {
                                        Key::ArrowLeft => WEST,
                                        Key::ArrowRight => EAST,
                                        Key::ArrowUp => NORTH,
                                        Key::ArrowDown => SOUTH,
                                        _ => panic!("impossible"),
                                    };

                                    if matches!(modifiers, Modifiers { ctrl: true, .. }) {
                                        self.manager
                                            .try_execute(Focus(Caret::new(Current, direction)))
                                            .log();
                                    } else {
                                        self.manager.try_execute(Focus(direction)).log();
                                    }

                                    break;
                                }
                                egui::Event::Key {
                                    key: Key::Enter,
                                    modifiers: _,
                                    pressed: true,
                                    ..
                                } => {
                                    self.manager.try_execute(AddTile::new(Current, Auto)).log();
                                    println!("result: {:#?}", self.manager.graph());
                                    #[cfg(debug_assertions)]
                                    {
                                        use geotm_core::integrity::assert_graph_integrity;
                                        assert_graph_integrity(self.manager.graph())
                                    }
                                    break;
                                }
                                egui::Event::Key {
                                    key: Key::Delete,
                                    modifiers: _,
                                    pressed: true,
                                    ..
                                } => {
                                    self.manager
                                        .try_execute(DeleteTile::new(Current, Auto))
                                        .log();
                                    println!("result: {:#?}", self.manager.graph());
                                    #[cfg(debug_assertions)]
                                    {
                                        use geotm_core::integrity::assert_graph_integrity;
                                        assert_graph_integrity(self.manager.graph())
                                    }
                                    break;
                                }
                                egui::Event::PointerButton {
                                    pos: Pos2 { x, y },
                                    button: PointerButton::Primary,
                                    pressed: true,
                                    ..
                                } => {
                                    self.manager
                                        .try_execute(Focus(Coord {
                                            x: *x as i32,
                                            y: *y as i32,
                                        }))
                                        .log();
                                    break;
                                }
                                _ => {}
                            }
                        }
                    })
                }

                for node in self
                    .manager
                    .graph()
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
                        SURFACE_STROKE,
                        StrokeKind::Outside,
                    );
                    painter.add(shape);
                }
                for node in self
                    .manager
                    .graph()
                    .iter()
                    .filter_map(|node| node.variants().tile())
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
                        TILE_STROKE,
                        StrokeKind::Inside,
                    );
                    painter.add(shape);
                }

                if let Some(selection) = self.manager.current() {
                    let caret_bounds = self.manager.to(selection.caret).bounds();
                    let cursor = self.manager.current_cursor().unwrap();
                    for axis in Axis::ALL {
                        painter.add(Shape::LineSegment {
                            points: Sign::ALL.map(|sign: Sign| {
                                let mut coord = cursor.coord;
                                coord[axis] += sign * CROSSHAIR_EXTENT;
                                let Coord { x, y } = coord;
                                Pos2::new(x as f32, y as f32)
                            }),
                            stroke: CROSSHAIR_STROKE,
                        });
                    }
                    painter.add(CircleShape {
                        center: Pos2::new(cursor.coord.x as f32, cursor.coord.y as f32),
                        radius: DOT_RADIUS,
                        fill: DOT_FILL,
                        stroke: CROSSHAIR_STROKE,
                    });
                    painter.add(Shape::LineSegment {
                        points: Sign::ALL.map(|sign: Sign| {
                            let mut coord =
                                Coord::new(caret_bounds.side_location, caret_bounds.side_location);
                            coord[!selection.caret.side.axis] = caret_bounds.axis_bounds[sign];
                            let Coord { x, y } = coord;
                            Pos2::new(x as f32, y as f32)
                        }),
                        stroke: FOCUS_STROKE,
                    });
                }
            });
        });
    }
}
