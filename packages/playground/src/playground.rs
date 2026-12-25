use eframe::emath::{Pos2, Rangef, Rect, Vec2};
use eframe::epaint::{CircleShape, Color32, CornerRadius, RectShape, Shape, Stroke, StrokeKind};
use eframe::{App, Frame};
use egui::{
    CentralPanel, Event, Frame as CoreFrame, InputState, Key, Modifiers, PointerButton, Sense, Ui,
};
use geotm_core::Axis::{Horizontal, Vertical};
use geotm_core::Sign::{Negative, Positive};
use geotm_core::manager::SelectionZone;
use geotm_core::{
    AddSurface, AddTile, AreaBounds, Auto, Axis, AxisBounds, Cardinal, Caret, Coord, Current,
    DeleteTile, EAST, Focus, LineBounds, NORTH, Nil, Node, SOUTH, Select, Sign, SurfaceShape, Tile,
    TileManager, WEST, prelude::*,
};
use std::fmt::{Debug, Display};

pub const TILE_STROKE: Stroke = Stroke {
    width: 1.,
    color: Color32::WHITE,
};
pub const SURFACE_STROKE: Stroke = Stroke {
    width: 2.,
    color: Color32::LIGHT_GRAY,
};

pub const SURFACE_DASH_LENGTH: f32 = 10.;
pub const SURFACE_GAP_LENGTH: f32 = 5.;

pub const DOT_FILL: Color32 = Color32::TRANSPARENT;
pub const DOT_RADIUS: f32 = 3.;
pub const DOT_STROKE: Stroke = Stroke {
    width: 1.,
    color: Color32::LIGHT_BLUE,
};

pub const CROSSHAIR_EXTENT: i32 = DOT_RADIUS as i32;
pub const CROSSHAIR_STROKE: Stroke = Stroke {
    width: 1.,
    color: Color32::LIGHT_BLUE,
};

pub const SELECTED_STROKE: Stroke = Stroke {
    width: 2.,
    color: Color32::LIGHT_BLUE,
};

pub const NEIGHBOUR_STROKE: Stroke = Stroke {
    width: 2.,
    color: Color32::GREEN,
};

pub const PREDICTION_WRAP_DIST: i32 = 50;
pub const TRANSFORM_PREDICTION_STROKE: Stroke = Stroke {
    width: 2.,
    color: Color32::MAGENTA,
};
pub const TRANSFORM_PREDICTION_DASH_LENGTH: f32 = 10.;
pub const TRANSORM_PREDICTION_GAP_LENGTH: f32 = 20.;

pub const DELETE_PREDICTION_STROKE: Stroke = Stroke {
    width: 2.,
    color: Color32::RED,
};

pub const SELECTED_LINE_DASH_LENGTH: f32 = 10.;
pub const SELECTED_GAP_LENGTH: f32 = 5.;

pub const TRANSFORM_DELTA: i32 = 5;

trait CoordExt {
    fn into_pos2(self) -> Pos2;
}

impl CoordExt for Coord {
    fn into_pos2(self) -> Pos2 {
        Pos2::new(self[Horizontal] as f32, self[Vertical] as f32)
    }
}

trait LineBoundsExt {
    fn into_path(self) -> [Pos2; 2];
}

impl LineBoundsExt for LineBounds {
    fn into_path(self) -> [Pos2; 2] {
        let mut start = Coord::new(self.side_location, self.side_location);
        start[!self.side.axis] = self.axis_bounds[Negative];
        let mut end = Coord::new(self.side_location, self.side_location);
        end[!self.side.axis] = self.axis_bounds[Positive];
        [start, end].map(CoordExt::into_pos2)
    }
}

pub struct Playground {
    pub(crate) manager: TileManager,
}

impl Default for Playground {
    fn default() -> Self {
        Self::new()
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
            Err(err) => eprintln!("{:#}", err),
        }
    }
}
impl<E> DebugLogExt<(), E> for Result<(), E>
where
    E: Display,
{
    fn log(&self) {
        match self {
            Ok(data) => println!("{:#?}", data),
            Err(err) => eprintln!("{:#}", err),
        }
    }
}

macro_rules! debug_assert_integrity {
    ($self:ident) => {
        debug_assert!({
            use geotm_core::integrity::assert_graph_integrity;
            let result = assert_graph_integrity($self.manager.as_ref());
            let was_ok = result.is_ok();
            result.log();
            if !was_ok {
                eprintln!("INTEGRITY FAILURE! (SEE ABOVE)");
            }
            true
        })
    };
}

impl App for Playground {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut Frame) {
        CentralPanel::default().show(ui, |ui| {
            CoreFrame::dark_canvas(ui.style()).show(ui, |ui| {
                let (resp, painter) = ui.allocate_painter(
                    Vec2::new(ui.available_width(), ui.available_height()),
                    Sense::click_and_drag(),
                );
                let _canvas = resp.rect;

                let pixels_per_point = ui.pixels_per_point();
                let _pixel_size = 1.0 / pixels_per_point;

                ui.ctx().input(|input| self.on_input(input));

                for node in self.manager.as_ref().surfaces() {
                    let bounds = node.bounds();
                    let rect = Rect::from_x_y_ranges(
                        Rangef::new(
                            bounds[Horizontal][Negative] as f32,
                            bounds[Horizontal][Positive] as f32,
                        ),
                        Rangef::new(
                            bounds[Vertical][Negative] as f32,
                            bounds[Vertical][Positive] as f32,
                        ),
                    );
                    let surface_line = Shape::dashed_line(
                        &[
                            rect.left_top(),
                            rect.right_top(),
                            rect.right_bottom(),
                            rect.left_bottom(),
                            rect.left_top(),
                        ],
                        SURFACE_STROKE,
                        SURFACE_DASH_LENGTH,
                        SURFACE_GAP_LENGTH,
                    );
                    painter.add(surface_line);
                }
                for node in self.manager.as_ref().tiles() {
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

                // first draw out the neighbour carets, then the maximal transform container, and then the selected area, the selected line, the selected caret, and finally the crosshair.
                if let Some(selection) = self.manager.current_selection() {
                    let caret = self.manager.to(selection.caret);
                    let caret_bounds = caret.bounds();

                    for neighbour_caret in caret.to_neighbours() {
                        let neighour_bounds = neighbour_caret.bounds();

                        painter.add(Shape::LineSegment {
                            points: Sign::ALL.map(|sign: Sign| {
                                let mut coord = Coord::new(
                                    neighour_bounds.side_location,
                                    neighour_bounds.side_location,
                                );
                                coord[!selection.caret.direction.axis] =
                                    neighour_bounds.axis_bounds[sign];
                                let Coord { x, y } = coord;
                                Pos2::new(x as f32, y as f32)
                            }),
                            stroke: NEIGHBOUR_STROKE,
                        });
                    }

                    let selected_line = selection.effective_line();
                    let surround_line = selected_line
                        .map(|line| self.manager.to(line))
                        .or_else(|| caret.variants().tile().map(GroupableQuery::to_group));

                    if let Ok(delete) = self.manager.try_to(DeleteTile::new(selection.caret, Auto))
                    {
                        let total_bounds = delete.total_bounds();

                        for sign in Sign::ALL {
                            painter.add(Shape::dashed_line(
                                &LineBounds {
                                    side: Cardinal {
                                        sign,
                                        ..delete.shape
                                    },
                                    side_location: total_bounds[delete.shape.axis][sign],
                                    axis_bounds: total_bounds[!delete.shape.axis],
                                }
                                .into_path(),
                                DELETE_PREDICTION_STROKE,
                                TRANSFORM_PREDICTION_DASH_LENGTH,
                                TRANSORM_PREDICTION_GAP_LENGTH,
                            ));
                        }
                    }

                    if let Some(surround_line) = surround_line {
                        let mut area = self
                            .manager
                            .to(surround_line)
                            .to_area(|iter| iter.last())
                            .unwrap();
                        area = area.with_side(
                            *surround_line
                                .to_siblings(surround_line.direction.sign)
                                .inclusive()
                                .last()
                                .unwrap(),
                        );

                        for sign in Sign::ALL {
                            painter.add(Shape::dashed_line(
                                &area
                                    .to_side(Cardinal::new(surround_line.direction.axis, sign))
                                    .bounds()
                                    .into_path(),
                                TRANSFORM_PREDICTION_STROKE,
                                TRANSFORM_PREDICTION_DASH_LENGTH,
                                TRANSORM_PREDICTION_GAP_LENGTH,
                            ));
                        }
                    }

                    println!("{:?}", selection);
                    match selection.zone {
                        SelectionZone::Area(area) => {
                            let area = self.manager.to(area);
                            // now paint the selection
                            let path = area.to_side(selection.caret.direction).bounds().into_path();
                            let far_path = area
                                .to_side(!selection.caret.direction)
                                .bounds()
                                .into_path();

                            painter.add(Shape::dotted_line(
                                &[path[0], far_path[0], far_path[1], path[1]],
                                SELECTED_STROKE.color,
                                SELECTED_GAP_LENGTH,
                                SELECTED_STROKE.width,
                            ));
                            painter.add(Shape::dashed_line(
                                &path,
                                SELECTED_STROKE,
                                SELECTED_LINE_DASH_LENGTH,
                                SELECTED_GAP_LENGTH,
                            ));
                        }
                        SelectionZone::Line(line) => {
                            painter.add(Shape::dashed_line(
                                &self.manager.to(line).bounds().into_path(),
                                SELECTED_STROKE,
                                SELECTED_LINE_DASH_LENGTH,
                                SELECTED_GAP_LENGTH,
                            ));
                        }
                        SelectionZone::Caret => {}
                    }

                    painter.add(Shape::LineSegment {
                        points: Sign::ALL.map(|sign: Sign| {
                            let mut coord =
                                Coord::new(caret_bounds.side_location, caret_bounds.side_location);
                            coord[!selection.caret.direction.axis] = caret_bounds.axis_bounds[sign];
                            coord.into_pos2()
                        }),
                        stroke: SELECTED_STROKE,
                    });

                    let cursor = self.manager.current_cursor().unwrap();
                    for axis in Axis::ALL {
                        painter.add(Shape::LineSegment {
                            points: Sign::ALL.map(|sign: Sign| {
                                let mut cursor = cursor;
                                cursor[axis] += sign * CROSSHAIR_EXTENT;
                                cursor.into_pos2()
                            }),
                            stroke: CROSSHAIR_STROKE,
                        });
                    }
                    painter.add(CircleShape {
                        center: cursor.into_pos2(),
                        radius: DOT_RADIUS,
                        fill: DOT_FILL,
                        stroke: CROSSHAIR_STROKE,
                    });
                }
            });
        });
    }
}

impl Playground {
    pub fn new() -> Self {
        let mut result = Playground {
            manager: TileManager::new(),
        };
        result
            .manager
            .try_execute(AddSurface(SurfaceShape::new(
                10,
                AreaBounds::new(AxisBounds::new(50, 450), AxisBounds::new(50, 450)),
            )))
            .log();

        result
    }

    fn on_input(&mut self, input: &InputState) {
        for event in input.events.iter() {
            match event {
                Event::Key {
                    key: key @ (Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown),
                    modifiers,
                    pressed: true,
                    ..
                } => {
                    let direction = match key {
                        Key::ArrowLeft => WEST,
                        Key::ArrowRight => EAST,
                        Key::ArrowUp => NORTH,
                        Key::ArrowDown => SOUTH,
                        _ => panic!("impossible"),
                    };

                    match modifiers {
                        Modifiers {
                            shift: true,
                            alt: false,
                            ..
                        } => self.manager.try_execute(Select(direction)).log(),
                        Modifiers {
                            shift: true,
                            alt: true,
                            ..
                        } => self
                            .manager
                            .try_execute(Select(Caret::new(Current::default(), direction)))
                            .log(),
                        Modifiers { alt: true, .. } => self
                            .manager
                            .try_execute(Focus(Caret::new(Current::<Node>::default(), direction)))
                            .log(),
                        _ => self.manager.try_execute(Focus(direction)).log(),
                    }

                    break;
                }
                Event::Key {
                    key: Key::Enter,
                    modifiers: _,
                    pressed: true,
                    ..
                } => {
                    self.manager
                        .try_execute(AddTile::<Current, Auto>::default())
                        .log();
                    println!("result: {:#?}", self.manager.as_ref());
                    debug_assert_integrity!(self);
                    break;
                }
                Event::Key {
                    key: Key::Delete,
                    modifiers: _,
                    pressed: true,
                    ..
                } => {
                    self.manager
                        .try_execute(DeleteTile::<Current<Caret<Tile>>, Auto>::default())
                        .log();
                    println!("result: {:#?}", self.manager.as_ref());
                    debug_assert_integrity!(self);
                    break;
                }
                Event::Key {
                    key: Key::Escape,
                    modifiers: _,
                    pressed: true,
                    ..
                } => {
                    self.manager.try_execute(Select::<Nil>::default()).log();
                    println!("result: {:#?}", self.manager.as_ref());
                    debug_assert_integrity!(self);
                    break;
                }
                Event::PointerButton {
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
    }
}
