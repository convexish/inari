//! The table's drawing and input layer on egui. Layout is in canvas units:
//! the 1840 x 960 design, letterboxed into the window. egui's points are
//! canvas units (the app sets pixels-per-point to fit the canvas), so the
//! canvas only adds an origin offset.
//!
//! Drawing goes through egui's painter in call order on one layer, so later
//! calls cover earlier ones, as a painter's canvas should. Real egui
//! widgets (text fields, selectable text, drag handles) are placed on the
//! same layer, in the same order.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, Context, CornerRadius, CursorIcon, FontData, FontDefinitions,
    FontFamily, FontId, Galley, Id, LayerId, Margin, Painter, Pos2, Response, Sense, Stroke,
    StrokeKind, TextEdit, TextureHandle, TextureId, TextureOptions, Ui, UiBuilder, pos2,
};
pub use eframe::egui::{Key, Vec2, vec2};

use super::theme::Palette;

/// The design canvas the table is laid out on.
pub const W: f32 = 1840.;
pub const H: f32 = 960.;

// ------------------------------------------------------------------ values

/// An sRGB colour with straight alpha, components 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}
impl Color {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }
}
impl From<Color> for Color32 {
    fn from(c: Color) -> Self {
        let [r, g, b, a] = [c.r, c.g, c.b, c.a].map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
        Color32::from_rgba_unmultiplied(r, g, b, a)
    }
}
pub const WHITE: Color = Color::new(1., 1., 1., 1.);
pub const BLACK: Color = Color::new(0., 0., 0., 1.);

/// A rectangle by corner and size, in canvas units. Edges count as inside,
/// as the table's hit tests have always assumed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub const fn right(&self) -> f32 {
        self.x + self.w
    }
    pub const fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn center(&self) -> Vec2 {
        vec2(self.x + self.w * 0.5, self.y + self.h * 0.5)
    }
    pub fn contains(&self, p: Vec2) -> bool {
        p.x >= self.x && p.x <= self.right() && p.y >= self.y && p.y <= self.bottom()
    }
    #[cfg(test)]
    pub fn overlaps(&self, other: &Rect) -> bool {
        self.x <= other.right()
            && self.right() >= other.x
            && self.y <= other.bottom()
            && self.bottom() >= other.y
    }
}

// ------------------------------------------------------------------- fonts

/// The design's typefaces.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Face {
    Body,
    Bold,
    /// Cinzel capitals for titles, names and numerals.
    Title,
}
impl Face {
    const fn name(self) -> &'static str {
        match self {
            Face::Body => "body",
            Face::Bold => "bold",
            Face::Title => "title",
        }
    }
    pub fn font(self, size: f32) -> FontId {
        FontId::new(size, FontFamily::Name(self.name().into()))
    }
}

/// The design's fonts ship with the app (SIL Open Font License), so text
/// looks the same on every platform. They cover every character the app
/// writes; the titling face falls back to the body face for anything else.
pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::empty();
    let files: [(Face, &'static [u8]); 3] = [
        (
            Face::Body,
            include_bytes!("../assets/fonts/AlegreyaSans-Medium.ttf"),
        ),
        (
            Face::Bold,
            include_bytes!("../assets/fonts/AlegreyaSans-Bold.ttf"),
        ),
        (
            Face::Title,
            include_bytes!("../assets/fonts/Cinzel-Bold.ttf"),
        ),
    ];
    let body = Face::Body.name().to_owned();
    for (face, bytes) in files {
        let name = face.name().to_owned();
        fonts
            .font_data
            .insert(name.clone(), Arc::new(FontData::from_static(bytes)));
        let mut family = vec![name.clone()];
        if name != body {
            family.push(body.clone());
        }
        fonts.families.insert(FontFamily::Name(name.into()), family);
    }
    // egui's own widgets (text fields) write in the body face.
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec![body.clone()]);
    }
    ctx.set_fonts(fonts);
}

/// egui's widgets in the theme's colours: text field selection and caret.
pub fn apply_theme(ctx: &Context, pal: &Palette) {
    ctx.all_styles_mut(|s| {
        let v = &mut s.visuals;
        v.dark_mode = pal.dark;
        v.selection.bg_fill = pal.selection.into();
        v.selection.stroke = Stroke::new(1., Color32::from(pal.ink));
        v.text_cursor.stroke = Stroke::new(2., Color32::from(pal.accent));
        v.extreme_bg_color = Color32::TRANSPARENT;
        v.override_text_color = Some(pal.ink.into());
    });
}

// ------------------------------------------------------------------ canvas

struct Canvas {
    painter: Painter,
    ui: Ui,
    /// The canvas's top left corner, in points.
    origin: Vec2,
    time: f64,
    /// Something on screen moves by itself: paint again soon.
    animating: bool,
    touch: TouchFrame,
    suppress_touch: bool,
    touch_drag_claimed: bool,
}
impl Canvas {
    fn pos(&self, x: f32, y: f32) -> Pos2 {
        pos2(x, y) + self.origin
    }
    fn rect(&self, r: Rect) -> egui::Rect {
        egui::Rect::from_min_size(self.pos(r.x, r.y), vec2(r.w, r.h))
    }
}

thread_local! {
    static CANVAS: RefCell<Option<Canvas>> = const { RefCell::new(None) };
    static TOUCH_POINTER: Cell<bool> = const { Cell::new(false) };
}

pub fn set_touch_pointer(touch: bool) {
    TOUCH_POINTER.set(touch);
}

pub fn is_touch_pointer() -> bool {
    TOUCH_POINTER.get()
}

fn with<R>(f: impl FnOnce(&mut Canvas) -> R) -> R {
    CANVAS.with(|c| f(c.borrow_mut().as_mut().expect("drawing outside a frame")))
}

/// Starts a frame whose canvas sits at `origin` (points) in the window.
pub fn begin(ctx: &Context, origin: Vec2, touch: TouchFrame, suppress_touch: bool) {
    let screen = ctx.content_rect();
    let ui = Ui::new(
        ctx.clone(),
        Id::unique("inari-canvas"),
        UiBuilder::new()
            .layer_id(LayerId::background())
            .max_rect(screen),
    );
    let canvas = Canvas {
        painter: ctx.layer_painter(LayerId::background()),
        ui,
        origin,
        time: ctx.input(|i| i.time),
        animating: false,
        touch,
        suppress_touch,
        touch_drag_claimed: false,
    };
    CANVAS.with(|c| *c.borrow_mut() = Some(canvas));
}

/// Ends the frame; returns `(animating, touch_drag_claimed)`.
pub fn end() -> (bool, bool) {
    CANVAS
        .with(|c| c.borrow_mut().take())
        .map_or((false, false), |c| (c.animating, c.touch_drag_claimed))
}

/// Marks the active single-finger touch drag as consumed by a UI control
/// (slider, scrollbar, scrollable panel, or popup bar) so the camera won't pan.
pub fn claim_touch_drag() {
    with(|c| c.touch_drag_claimed = true);
}

pub fn is_multitouch() -> bool {
    with(|c| c.touch.multitouch)
}

pub fn ctx() -> Context {
    with(|c| c.ui.ctx().clone())
}

/// Seconds since the app started, for animations; marks the frame animated.
pub fn time() -> f64 {
    with(|c| {
        c.animating = true;
        c.time
    })
}

/// Seconds since the app started, without asking for more frames.
pub fn clock() -> f64 {
    with(|c| c.time)
}

pub fn cursor(icon: CursorIcon) {
    with(|c| c.ui.ctx().set_cursor_icon(icon));
}

// ----------------------------------------------------------------- shapes

pub fn draw_rectangle(x: f32, y: f32, w: f32, h: f32, color: Color) {
    with(|c| {
        let r = c.rect(Rect::new(x, y, w, h));
        c.painter.rect_filled(r, 0., color);
    });
}

/// An outline inside the rectangle, half `thickness` wide: the weight every
/// outline on the table was designed with.
pub fn draw_rectangle_lines(x: f32, y: f32, w: f32, h: f32, thickness: f32, color: Color) {
    with(|c| {
        let r = c.rect(Rect::new(x, y, w, h));
        let stroke = Stroke::new(thickness / 2., color);
        c.painter.rect_stroke(r, 0., stroke, StrokeKind::Inside);
    });
}

pub fn draw_line(x1: f32, y1: f32, x2: f32, y2: f32, thickness: f32, color: Color) {
    with(|c| {
        let points = [c.pos(x1, y1), c.pos(x2, y2)];
        c.painter
            .line_segment(points, Stroke::new(thickness, color));
    });
}

pub fn draw_circle(x: f32, y: f32, r: f32, color: Color) {
    with(|c| {
        c.painter.circle_filled(c.pos(x, y), r, color);
    });
}

/// A rectangle shading evenly from `left` to `right`.
pub fn draw_gradient(r: Rect, left: Color, right: Color) {
    with(|c| {
        let rect = c.rect(r);
        let (left, right) = (Color32::from(left), Color32::from(right));
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(rect.left_top(), left);
        mesh.colored_vertex(rect.right_top(), right);
        mesh.colored_vertex(rect.right_bottom(), right);
        mesh.colored_vertex(rect.left_bottom(), left);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        c.painter.add(mesh);
    });
}

/// A filled rounded rectangle.
pub fn rrect(r: Rect, radius: f32, color: Color) {
    with(|c| {
        let radius = radius.min(r.w / 2.).min(r.h / 2.).max(0.);
        c.painter
            .rect_filled(c.rect(r), CornerRadius::from(radius), color);
    });
}

pub fn load_texture(name: &str, w: usize, h: usize, rgba: &[u8]) -> TextureHandle {
    let image = egui::ColorImage::from_rgba_unmultiplied([w, h], rgba);
    ctx().load_texture(name, image, TextureOptions::LINEAR)
}

pub fn draw_texture(texture: TextureId, r: Rect) {
    with(|c| {
        let uv = egui::Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        c.painter.image(texture, c.rect(r), uv, Color32::WHITE);
    });
}

// ------------------------------------------------------------------- text

fn layout(c: &Canvas, text: &str, size: f32, face: Face, color: Color) -> Arc<Galley> {
    c.painter
        .layout_no_wrap(text.to_owned(), face.font(size), color.into())
}

/// The distance from a line's top to its baseline.
fn ascent(galley: &Galley, size: f32) -> f32 {
    galley
        .rows
        .first()
        .and_then(|row| row.glyphs.first())
        .map_or(size * 0.8, |g| g.pos.y)
}

pub fn measure(text: &str, size: f32, face: Face) -> f32 {
    if text.is_empty() {
        return 0.;
    }
    with(|c| layout(c, text, size, face, WHITE).size().x)
}

/// Text whose baseline starts at (x, y).
pub fn draw_text(text: &str, x: f32, y: f32, size: f32, color: Color, face: Face) {
    if text.is_empty() {
        return;
    }
    with(|c| {
        let galley = layout(c, text, size, face, color);
        let top = c.pos(x, y - ascent(&galley, size));
        c.painter.galley(top, galley, color.into());
    });
}

/// Text that can be selected and copied with the mouse, along with every
/// other selectable text on the canvas. Placed as `draw_text` places it.
/// Under touch input, drawn as plain text so swipe-scrolling never triggers
/// accidental selection (the "Copy log" button copies the log on mobile).
pub fn selectable_text(text: &str, x: f32, y: f32, size: f32, color: Color, face: Face) {
    if text.is_empty() {
        return;
    }
    if is_touch_pointer() {
        draw_text(text, x, y, size, color, face);
        return;
    }
    with(|c| {
        let galley = layout(c, text, size, face, color);
        let top = c.pos(x, y - ascent(&galley, size));
        let rect = egui::Rect::from_min_size(top, galley.size());
        let label = egui::Label::new(galley)
            .selectable(true)
            .wrap_mode(egui::TextWrapMode::Extend);
        c.ui.put(rect, label);
    });
}

/// Invisible selectable text squeezed to `width`, over a picture such as an
/// icon: selecting across the picture copies `text`, its name.
pub fn selectable_stand_in(text: &str, x: f32, y: f32, width: f32, size: f32, face: Face) {
    if text.is_empty() || is_touch_pointer() {
        return;
    }
    with(|c| {
        let natural = layout(c, text, size, face, WHITE).size().x;
        let gaps = text.chars().count().saturating_sub(1).max(1) as f32;
        let mut job = egui::text::LayoutJob::single_section(
            text.to_owned(),
            egui::TextFormat {
                font_id: face.font(size),
                color: Color32::TRANSPARENT,
                extra_letter_spacing: (width - natural) / gaps,
                ..Default::default()
            },
        );
        job.wrap.max_width = f32::INFINITY;
        let galley = c.painter.layout_job(job);
        let top = c.pos(x, y - ascent(&galley, size));
        let rect = egui::Rect::from_min_size(top, galley.size());
        let label = egui::Label::new(galley)
            .selectable(true)
            .wrap_mode(egui::TextWrapMode::Extend);
        // Selected text is recoloured with the selection stroke: keep it
        // invisible, so only the highlight shows over the picture.
        let mut ui = c.ui.new_child(egui::UiBuilder::new().max_rect(rect));
        ui.visuals_mut().selection.stroke.color = Color32::TRANSPARENT;
        ui.put(rect, label);
    });
}

/// An editable single-line text field filling `r`, with a caret, mouse
/// selection and the clipboard. Returns whether it has keyboard focus.
pub fn text_field(id: &str, text: &mut String, r: Rect, size: f32, ink: Color) -> bool {
    with(|c| {
        // The text keeps 10 units clear of the field's edges.
        let rect = c.rect(r).shrink2(vec2(10., 0.));
        let edit = TextEdit::singleline(text)
            .id(c.ui.make_persistent_id(id))
            .font(Face::Body.font(size))
            .text_color(ink.into())
            .frame(egui::Frame::NONE)
            .margin(Margin::ZERO)
            .align(Align2::LEFT_CENTER)
            .min_size(rect.size())
            .desired_width(rect.width());
        let response = c.ui.put(rect, edit);
        response.has_focus()
    })
}

/// Whether the text field `id` has keyboard focus (as of the last frame).
pub fn has_focus(id: &str) -> bool {
    with(|c| {
        let id = c.ui.make_persistent_id(id);
        c.ui.ctx().memory(|m| m.has_focus(id))
    })
}

/// Takes keyboard focus away from every text field.
pub fn drop_focus() {
    with(|c| c.ui.ctx().memory_mut(|m| m.stop_text_input()));
}

/// Covers `r` so egui widgets drawn earlier (selectable text) take no pointer
/// input through it; it reports drags for moving windows.
pub fn cover(id: &str, r: Rect) -> Response {
    with(|c| {
        let rect = c.rect(r);
        let id = c.ui.scope_id().with(id);
        c.ui.interact(rect, id, Sense::click_and_drag())
    })
}

// ------------------------------------------------------------------ input

/// Maximum movement in CSS pixels before a touch stops being a tap/long-press
/// and becomes a drag.
const TAP_SLOP_CSS: f32 = 12.;
/// Hold duration in seconds before a stationary touch becomes a long-press
/// (equivalent to a right-click to enlarge a card).
const LONG_PRESS_SECS: f64 = 0.35;

/// Gestures recognized from touch and trackpad zoom events this frame.
/// Positions and deltas are in physical pixels (invariant to `zoom_factor`).
#[derive(Clone, Copy, Debug, Default)]
pub struct TouchFrame {
    /// Two-or-more finger pinch or trackpad zoom: `(center_px, pan_px, scale)`.
    pub pinch: Option<(Vec2, Vec2, f32)>,
    /// True while two or more fingers are touching the screen.
    pub multitouch: bool,
    /// A clean single-finger tap released this frame.
    pub tap_px: Option<Vec2>,
    /// A single-finger long-press triggered this frame.
    pub long_press_px: Option<Vec2>,
    /// A single-finger touch started this frame.
    pub press_px: Option<Vec2>,
    /// Active single-finger position while held (cleared during multi-touch).
    pub active_px: Option<Vec2>,
    /// Active single-finger drag: `(start_px, delta_px)` once past tap slop.
    pub drag: Option<(Vec2, Vec2)>,
    /// Seconds until a stationary finger reaches the long-press threshold.
    pub repaint_in: Option<f64>,
    /// A tap or long-press fired: paint one more frame to clear hover highlights.
    pub clear_hover_next: bool,
}

#[derive(Clone, Copy, Debug)]
struct SingleTouch {
    id: egui::TouchId,
    start_px: Vec2,
    cur_px: Vec2,
    prev_px: Vec2,
    start_time: f64,
    moved: bool,
    long_pressed: bool,
}

/// Tracks raw touch events in physical pixels so pinch/pan never suffers from
/// `egui`'s one-frame `zoom_factor` lag on incoming touch positions.
#[derive(Default)]
pub struct TouchTracker {
    active: Vec<(egui::TouchId, Vec2)>,
    single: Option<SingleTouch>,
    pinch_prev: Option<(Vec2, f32)>,
    /// Suppresses single-finger taps/drags after a multi-touch until all fingers lift.
    suppress_until_all_up: bool,
    /// `pixels_per_point` active when eframe scaled the DOM events arriving in this frame.
    last_density: Option<f32>,
}

impl TouchTracker {
    pub fn step(&mut self, ctx: &Context, px_size: Vec2) -> TouchFrame {
        let cur_density = ctx.pixels_per_point();
        let dpr = ctx.native_pixels_per_point().unwrap_or(1.0);
        let event_density = self.last_density.unwrap_or(cur_density);
        self.last_density = Some(cur_density);
        let (time, events, pointer_pos) =
            ctx.input(|i| (i.time, i.events.clone(), i.pointer.latest_pos()));
        self.process_events(&events, time, event_density, dpr, px_size, pointer_pos)
    }

    pub fn process_events(
        &mut self,
        events: &[egui::Event],
        time: f64,
        event_density: f32,
        dpr: f32,
        px_size: Vec2,
        pointer_pos: Option<Pos2>,
    ) -> TouchFrame {
        let mut frame = TouchFrame::default();
        let slop_px = TAP_SLOP_CSS * dpr.max(1.0);
        let mut zoom_events = 1.0f32;
        let (mut touched, mut moused) = (false, false);

        for event in events {
            match *event {
                egui::Event::WindowFocused(false) => {
                    self.active.clear();
                    self.single = None;
                    self.pinch_prev = None;
                    self.suppress_until_all_up = false;
                }
                egui::Event::Zoom(scale) if scale.is_finite() && scale > 0. => {
                    zoom_events *= scale;
                }
                egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. } => moused = true,
                egui::Event::Touch { id, phase, pos, .. } => {
                    touched = true;
                    set_touch_pointer(true);
                    let px = pos.to_vec2() * event_density;
                    match phase {
                        egui::TouchPhase::Start => {
                            if let Some((_, p)) = self.active.iter_mut().find(|(tid, _)| *tid == id)
                            {
                                *p = px;
                            } else {
                                self.active.push((id, px));
                            }
                            if self.active.len() == 1 && !self.suppress_until_all_up {
                                self.single = Some(SingleTouch {
                                    id,
                                    start_px: px,
                                    cur_px: px,
                                    prev_px: px,
                                    start_time: time,
                                    moved: false,
                                    long_pressed: false,
                                });
                                frame.press_px = Some(px);
                            } else if self.active.len() >= 2 {
                                self.single = None;
                                self.suppress_until_all_up = true;
                                self.pinch_prev = None;
                                frame.press_px = None;
                                frame.tap_px = None;
                            }
                        }
                        egui::TouchPhase::Move => {
                            if let Some((_, p)) = self.active.iter_mut().find(|(tid, _)| *tid == id)
                            {
                                *p = px;
                            }
                            if let Some(s) = &mut self.single
                                && s.id == id
                            {
                                s.cur_px = px;
                                if !s.moved && (px - s.start_px).length() >= slop_px {
                                    s.moved = true;
                                }
                            }
                        }
                        egui::TouchPhase::End | egui::TouchPhase::Cancel => {
                            self.active.retain(|(tid, _)| *tid != id);
                            if let Some(s) = self.single
                                && s.id == id
                            {
                                if phase == egui::TouchPhase::End
                                    && !s.moved
                                    && !s.long_pressed
                                    && !self.suppress_until_all_up
                                {
                                    frame.tap_px = Some(px);
                                    frame.clear_hover_next = true;
                                }
                                self.single = None;
                            }
                            if self.active.len() < 2 {
                                self.pinch_prev = None;
                            }
                            if self.active.is_empty() {
                                self.suppress_until_all_up = false;
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        // The desktop app goes back to the mouse when it moves. egui reports a
        // touch as pointer events too, but always with the touch events of the
        // same frame. The web app follows the browser's pointer type instead
        // (`install_pointer_type_listener`).
        if cfg!(not(target_arch = "wasm32")) && moused && !touched {
            set_touch_pointer(false);
        }

        if self.active.len() >= 2 {
            let n = self.active.len() as f32;
            let center = self.active.iter().fold(Vec2::ZERO, |acc, (_, p)| acc + *p) / n;
            let avg_dist = self
                .active
                .iter()
                .map(|(_, p)| (*p - center).length())
                .sum::<f32>()
                / n;
            if let Some((prev_center, prev_dist)) = self.pinch_prev {
                let pan = center - prev_center;
                let min_span = 8.0 * dpr.max(1.0);
                let scale = if prev_dist > min_span && avg_dist > min_span {
                    (avg_dist / prev_dist).clamp(0.5, 2.0)
                } else {
                    1.0
                };
                frame.pinch = Some((center, pan, scale));
            }
            self.pinch_prev = Some((center, avg_dist));
            frame.multitouch = true;
        } else if self.active.is_empty() && (zoom_events - 1.0).abs() > 1e-4 {
            let center = pointer_pos.map_or(px_size / 2., |p| p.to_vec2() * event_density);
            frame.pinch = Some((center, Vec2::ZERO, zoom_events.clamp(0.5, 2.0)));
        } else if let Some(s) = &mut self.single {
            frame.active_px = Some(s.cur_px);
            if s.moved {
                let delta = s.cur_px - s.prev_px;
                s.prev_px = s.cur_px;
                frame.drag = Some((s.start_px, delta));
            } else if !s.long_pressed {
                let elapsed = time - s.start_time;
                if elapsed >= LONG_PRESS_SECS {
                    s.long_pressed = true;
                    frame.long_press_px = Some(s.cur_px);
                    frame.clear_hover_next = true;
                } else {
                    frame.repaint_in = Some((LONG_PRESS_SECS - elapsed).max(0.016));
                }
            }
        }

        frame
    }
}

/// The pointer this frame, in canvas units.
pub struct Pointer {
    pub pos: Vec2,
    /// Mouse: left button went down. Touch: clean single-finger tap released.
    pub click: bool,
    /// Immediate press (mouse down, or touch start): used for sliders/scrollbars.
    pub press: bool,
    /// Mouse: left button is down. Touch: single finger is down.
    pub held: bool,
    /// Mouse: right click. Touch: long-press (~350 ms).
    pub right_click: bool,
    /// Whole wheel notches: positive moves the content down (scrolls up).
    pub scroll: f32,
    /// True when the active input device is a touchscreen.
    pub touch: bool,
    /// Single-finger touch drag: `(start_canvas_pos, delta_canvas)` once past tap slop.
    pub touch_drag: Option<(Vec2, Vec2)>,
}

thread_local! {
    /// Wheel movement short of a whole notch, carried to the next frame.
    static WHEEL: Cell<f32> = const { Cell::new(0.) };
}

pub fn pointer() -> Pointer {
    with(|c| {
        let origin = c.origin;
        let touch_mode = is_touch_pointer();
        if touch_mode {
            if c.suppress_touch || c.touch.multitouch {
                return Pointer {
                    pos: vec2(-1e5, -1e5),
                    click: false,
                    press: false,
                    held: false,
                    right_click: false,
                    scroll: 0.,
                    touch: true,
                    touch_drag: None,
                };
            }
            let density = c.ui.ctx().pixels_per_point().max(0.01);
            let to_canvas = |px: Vec2| px / density - origin;
            let pos = c
                .touch
                .tap_px
                .or(c.touch.long_press_px)
                .or(c.touch.active_px)
                .or(c.touch.press_px)
                .map_or(vec2(-1e5, -1e5), to_canvas);
            return Pointer {
                pos,
                click: c.touch.tap_px.is_some(),
                press: c.touch.press_px.is_some(),
                held: c.touch.active_px.is_some(),
                right_click: c.touch.long_press_px.is_some(),
                scroll: 0.,
                touch: true,
                touch_drag: c
                    .touch
                    .drag
                    .map(|(start_px, delta_px)| (to_canvas(start_px), delta_px / density)),
            };
        }
        c.ui.ctx().input(|i| {
            // A notch is a line, or 50 points of smooth scrolling.
            let wheel: f32 = i
                .events
                .iter()
                .map(|e| match e {
                    egui::Event::MouseWheel { unit, delta, .. } => match unit {
                        egui::MouseWheelUnit::Point => delta.y / 50.,
                        egui::MouseWheelUnit::Line => delta.y,
                        egui::MouseWheelUnit::Page => delta.y * 10.,
                    },
                    _ => 0.,
                })
                .sum();
            let total = WHEEL.get() + wheel;
            let notches = total.trunc();
            WHEEL.set(total - notches);
            Pointer {
                pos: i
                    .pointer
                    .latest_pos()
                    .map_or(vec2(-1e5, -1e5), |p| p.to_vec2() - origin),
                click: i.pointer.primary_pressed(),
                press: i.pointer.primary_pressed(),
                held: i.pointer.primary_down(),
                right_click: i.pointer.secondary_pressed(),
                scroll: notches,
                touch: false,
                touch_drag: None,
            }
        })
    })
}

pub fn key_pressed(key: Key) -> bool {
    with(|c| c.ui.ctx().input(|i| i.key_pressed(key)))
}

/// Ctrl, or Cmd on a Mac.
pub fn command_down() -> bool {
    with(|c| {
        c.ui.ctx()
            .input(|i| i.modifiers.command || i.modifiers.ctrl)
    })
}

// -------------------------------------------------------------------- png

/// Writes straight-alpha RGBA rows, top row first, as a PNG file.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_png(path: &std::path::Path, w: usize, h: usize, rgba: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(id: u64, phase: egui::TouchPhase, pos: Pos2) -> egui::Event {
        egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(id),
            phase,
            pos,
            force: None,
        }
    }

    #[test]
    fn tap_fires_on_release_and_not_after_drag_or_long_press() {
        let px_size = vec2(1840., 960.);
        let mut tracker = TouchTracker::default();

        // Clean tap: Start then End within slop.
        let f1 = tracker.process_events(
            &[touch(1, egui::TouchPhase::Start, pos2(100., 200.))],
            0.0,
            1.0,
            1.0,
            px_size,
            None,
        );
        assert!(f1.tap_px.is_none());
        assert_eq!(f1.press_px, Some(vec2(100., 200.)));
        assert!(f1.repaint_in.is_some());

        let f2 = tracker.process_events(
            &[touch(1, egui::TouchPhase::End, pos2(104., 203.))],
            0.1,
            1.0,
            1.0,
            px_size,
            None,
        );
        assert_eq!(f2.tap_px, Some(vec2(104., 203.)));
        assert!(f2.long_press_px.is_none());

        // Long-press: hold still past LONG_PRESS_SECS, then release without tapping.
        let _ = tracker.process_events(
            &[touch(2, egui::TouchPhase::Start, pos2(300., 300.))],
            1.0,
            1.0,
            1.0,
            px_size,
            None,
        );
        let lp = tracker.process_events(&[], 1.4, 1.0, 1.0, px_size, None);
        assert_eq!(lp.long_press_px, Some(vec2(300., 300.)));
        let end = tracker.process_events(
            &[touch(2, egui::TouchPhase::End, pos2(300., 300.))],
            1.5,
            1.0,
            1.0,
            px_size,
            None,
        );
        assert!(end.tap_px.is_none());
        assert!(end.long_press_px.is_none());

        // Drag past slop cancels tap and reports delta.
        let _ = tracker.process_events(
            &[touch(3, egui::TouchPhase::Start, pos2(50., 50.))],
            2.0,
            1.0,
            1.0,
            px_size,
            None,
        );
        let drag = tracker.process_events(
            &[touch(3, egui::TouchPhase::Move, pos2(50., 80.))],
            2.05,
            1.0,
            1.0,
            px_size,
            None,
        );
        assert_eq!(drag.drag, Some((vec2(50., 50.), vec2(0., 30.))));
        let end = tracker.process_events(
            &[touch(3, egui::TouchPhase::End, pos2(50., 80.))],
            2.1,
            1.0,
            1.0,
            px_size,
            None,
        );
        assert!(end.tap_px.is_none());
        set_touch_pointer(false);
    }

    #[test]
    fn moving_the_mouse_leaves_touch_mode() {
        let px_size = vec2(1840., 960.);
        let mut tracker = TouchTracker::default();
        // egui reports a touch with pointer events in the same frame.
        let at = pos2(100., 100.);
        let touch_frame = [
            touch(1, egui::TouchPhase::Start, at),
            egui::Event::PointerMoved(at),
        ];
        tracker.process_events(&touch_frame, 0.0, 1.0, 1.0, px_size, None);
        assert!(is_touch_pointer());
        let mouse_frame = [egui::Event::PointerMoved(pos2(120., 100.))];
        tracker.process_events(&mouse_frame, 0.1, 1.0, 1.0, px_size, None);
        assert!(!is_touch_pointer());
    }

    #[test]
    fn pinch_is_invariant_to_density_changes_and_suppresses_taps() {
        let px_size = vec2(1840., 960.);
        let mut tracker = TouchTracker::default();

        // Two fingers touch at physical (100, 100) and (200, 100) at density 1.0.
        let f1 = tracker.process_events(
            &[
                touch(1, egui::TouchPhase::Start, pos2(100., 100.)),
                touch(2, egui::TouchPhase::Start, pos2(200., 100.)),
            ],
            0.0,
            1.0,
            1.0,
            px_size,
            None,
        );
        assert!(f1.multitouch);
        assert!(f1.pinch.is_none());
        assert!(f1.press_px.is_none());

        // Spread to physical (50, 100) and (250, 100) (2x scale) while event_density
        // changed to 2.0 (so logical positions are halved to 25 and 125).
        // Also pass a Safari Event::Zoom in the same frame to verify no double-zoom.
        let f2 = tracker.process_events(
            &[
                touch(1, egui::TouchPhase::Move, pos2(25., 50.)),
                touch(2, egui::TouchPhase::Move, pos2(125., 50.)),
                egui::Event::Zoom(1.5),
            ],
            0.02,
            2.0,
            1.0,
            px_size,
            None,
        );
        let (center, pan, scale) = f2.pinch.expect("pinch expected");
        assert!((center - vec2(150., 100.)).length() < 1e-3);
        assert!(pan.length() < 1e-3);
        assert!((scale - 2.0).abs() < 1e-3);

        // Lifting fingers one by one must not fire a tap.
        let f3 = tracker.process_events(
            &[touch(2, egui::TouchPhase::End, pos2(125., 50.))],
            0.05,
            2.0,
            1.0,
            px_size,
            None,
        );
        assert!(f3.tap_px.is_none());
        let f4 = tracker.process_events(
            &[touch(1, egui::TouchPhase::End, pos2(25., 50.))],
            0.08,
            2.0,
            1.0,
            px_size,
            None,
        );
        assert!(f4.tap_px.is_none());

        // Trackpad Zoom works when no touch fingers are active.
        let f5 = tracker.process_events(
            &[egui::Event::Zoom(1.25)],
            0.2,
            1.0,
            1.0,
            px_size,
            Some(pos2(400., 300.)),
        );
        let (center, pan, scale) = f5.pinch.expect("trackpad zoom expected");
        assert_eq!(center, vec2(400., 300.));
        assert_eq!(pan, Vec2::ZERO);
        assert!((scale - 1.25).abs() < 1e-3);
        set_touch_pointer(false);
    }
}
