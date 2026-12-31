//! The table: procedurally drawn enamel cards, player summaries of zone
//! counts, an icon comparison and a natural-order game log.
//! The layout adapts to the window before applying camera zoom.
//! Colours come from the current theme (see theme.rs).
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

#[cfg(not(target_arch = "wasm32"))]
use eframe::egui::ViewportCommand;
use eframe::egui::{self, CursorIcon, TextureHandle};
use inno_engine::{Color as CardColor, Icon, Special, Splay};

use super::faces::{
    COLORS, CityIcon, FaceId, ICONS, Lead, Set, backs, face, faces, icon_named, names, paragraphs,
    stack_index,
};
use super::gfx::{
    self, BLACK, Color, Face, H, Key as KeyCode, Rect, Vec2, W, draw_circle, draw_line,
    draw_rectangle, draw_rectangle_lines, rrect, vec2,
};
#[cfg(not(target_arch = "wasm32"))]
use super::session::DATA_DIR;
use super::session::{Game, Hint, Options, Settings, fresh_seed, parse_optional_seed};
use super::sprites::{self, Glyph, Pixmap};
use super::strength;
use super::table::{
    Claimable, DecisionView, DeckKnowledge, DeckRow, Entry, Held, Outcome, Pile, Seg, StackView,
    TrackedCard, TrackedPile, decree_text, name, plain, title_case,
};
use super::theme::{Control, Palette, Theme, rgba};

/// The theme drawn this frame; `run` sets it from the settings.
fn pal() -> &'static Palette {
    THEME.get().palette()
}

mod layout;
mod mobile;
use layout::{HandGrid, Layout};

const MAIN_X: f32 = 10.;
const CARD_W: f32 = 210.;
const CARD_H: f32 = 150.;
const OPP_Y: f32 = 52.;
const STRIP_GAP: f32 = 10.;
const HAND_GAP: f32 = 8.;

thread_local! {
    /// Physical pixels per layout unit: sprites are rasterized at this density.
    static PX: Cell<f32> = const { Cell::new(1.) };
    static THEME: Cell<Theme> = const { Cell::new(Theme::Cloisonne) };
}

fn face_of(bold: bool) -> Face {
    if bold { Face::Bold } else { Face::Body }
}
fn measure(text: &str, size: f32, bold: bool) -> f32 {
    gfx::measure(text, size, face_of(bold))
}
fn measure_face(text: &str, size: f32, face: Face) -> f32 {
    gfx::measure(text, size, face)
}
fn draw_str(text: &str, x: f32, y: f32, size: f32, color: Color, bold: bool) {
    draw_face(text, x, y, size, color, face_of(bold));
}
/// Cinzel capitals for titles, names and numerals.
fn title(text: &str, x: f32, y: f32, size: f32, color: Color) {
    draw_face(text, x, y, size, color, Face::Title);
}
fn centered_title(text: &str, cx: f32, y: f32, size: f32, color: Color) {
    title(
        text,
        cx - measure_face(text, size, Face::Title) / 2.,
        y,
        size,
        color,
    );
}
/// A centred numeral in a chip; selectable ones are copied with the text
/// around them.
fn chip_numeral(text: &str, cx: f32, y: f32, size: f32, color: Color, selectable: bool) {
    if selectable {
        let x = cx - measure_face(text, size, Face::Title) / 2.;
        gfx::selectable_text(text, x, y, size, color, Face::Title);
    } else {
        centered_title(text, cx, y, size, color);
    }
}
/// Text with its baseline at `y`.
fn draw_face(text: &str, x: f32, y: f32, size: f32, color: Color, face: Face) {
    gfx::draw_text(text, x, y, size, color, face);
}
fn label(text: &str, x: f32, y: f32, size: f32, color: Color) {
    draw_str(text, x, y, size, color, false);
}
fn heading(text: &str, x: f32, y: f32, size: f32, color: Color) {
    draw_str(text, x, y, size, color, true);
}
fn centered(text: &str, cx: f32, y: f32, size: f32, color: Color, bold: bool) {
    draw_str(
        text,
        cx - measure(text, size, bold) / 2.,
        y,
        size,
        color,
        bold,
    );
}
fn shorten(text: &str, width: f32, size: f32) -> String {
    if measure(text, size, false) <= width {
        return text.into();
    }
    let mut s = text.to_owned();
    while !s.is_empty() && measure(&format!("{s}..."), size, false) > width {
        s.pop();
    }
    format!("{s}...")
}
fn lines(text: &str, width: f32, size: f32) -> Vec<String> {
    let mut out = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let next = if line.is_empty() {
                word.into()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && measure(&next, size, false) > width {
                out.push(line);
                line = word.into();
            } else {
                line = next;
            }
        }
        out.push(line);
    }
    out
}
fn wrapped(text: &str, r: Rect, size: f32, color: Color) -> f32 {
    let mut y = r.y;
    for line in lines(text, r.w, size) {
        if y + size > r.bottom() {
            break;
        }
        label(&line, r.x, y + size, size, color);
        y += size * 1.3;
    }
    y - r.y
}
// ------------------------------------------------------------------ shapes

fn inset(r: Rect, d: f32) -> Rect {
    Rect::new(r.x + d, r.y + d, r.w - 2. * d, r.h - 2. * d)
}
fn boxed(r: Rect, radius: f32, fill: Color, edge: Color) {
    rrect(r, radius, edge);
    rrect(inset(r, 1.), radius - 1., fill);
}
fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        1.,
    )
}
/// Card colour names as readable text.
fn hue(c: CardColor) -> Color {
    pal().hue(c)
}
/// The card's deep enamel band.
fn band(c: CardColor) -> Color {
    pal().card(c)[1]
}
/// The card's darkest enamel, for age numerals.
fn shade(c: CardColor) -> Color {
    pal().card(c)[2]
}
/// The card's pale enamel body.
fn tint(c: CardColor) -> Color {
    pal().card(c)[3]
}
fn splay_glyph(splay: Splay) -> Option<Glyph> {
    match splay {
        Splay::None => None,
        Splay::Left => Some(Glyph::Splay(1)),
        Splay::Right => Some(Glyph::Splay(2)),
        Splay::Up => Some(Glyph::Splay(3)),
        Splay::Aslant => Some(Glyph::Splay(4)),
    }
}
/// A panel with a wire rim and a faint inner hairline, as in the prototype.
fn panel(r: Rect) {
    draw_rectangle(r.x + 2., r.y + 4., r.w, r.h, pal().panel_shadow);
    boxed(r, 6., pal().paper, pal().line);
    draw_rectangle_lines(r.x + 3., r.y + 3., r.w - 6., r.h - 6., 0.8, pal().wire);
}
/// The theme's table: its colour, a repeating pattern and an optional wash.
fn table_background(art: &Art, size: Vec2) {
    let p = pal();
    draw_rectangle(0., 0., size.x, size.y, p.table);
    let (tw, th) = sprites::pattern_tile_size(p.ground.pattern);
    let key = Key::Pattern(phys(tw), phys(th));
    let mut y = 0.;
    while y < size.y {
        let mut x = 0.;
        while x < size.x {
            art.sprite(key, Rect::new(x, y, tw, th));
            x += tw;
        }
        y += th;
    }
    if p.ground.wash.is_some() {
        art.sprite(Key::Wash, Rect::new(0., 0., size.x, size.y));
    }
}
/// Small capitals label in the muted gold of the prototype.
fn caps(text: &str, x: f32, y: f32, size: f32) {
    title(text, x, y, size, pal().label);
}

// ------------------------------------------------------------------- input

#[derive(Clone, Copy)]
enum Style {
    Primary,
    Secondary,
    Bar,
}

#[derive(Clone, Copy)]
struct Input {
    mouse: Vec2,
    click: bool,
    /// Immediate press (mouse down or touch start), for sliders and scrollbars.
    press: bool,
    /// The left button or a single finger is down (dragging).
    held: bool,
    /// Right button or touch long-press: opens a card full size.
    right_click: bool,
    scroll: f32,
    keys: bool,
    touch: bool,
    /// Active single-finger drag in canvas units: `(start_pos, delta)`.
    touch_drag: Option<(Vec2, Vec2)>,
    /// True when the camera is zoomed past 1x.
    zoomed: bool,
}
impl Input {
    /// This frame's pointer, in canvas units.
    fn read(zoomed: bool) -> Self {
        let p = gfx::pointer();
        Self {
            mouse: p.pos,
            click: p.click,
            press: p.press,
            held: p.held,
            right_click: p.right_click,
            scroll: p.scroll,
            keys: true,
            touch: p.touch,
            touch_drag: p.touch_drag,
            zoomed,
        }
    }
    /// Stands in for the real input under a modal dialog.
    fn blocked() -> Self {
        Self {
            mouse: vec2(-1e5, -1e5),
            click: false,
            press: false,
            held: false,
            right_click: false,
            scroll: 0.,
            keys: false,
            touch: gfx::is_touch_pointer(),
            touch_drag: None,
            zoomed: false,
        }
    }
    fn button(&self, text: &str, r: Rect, enabled: bool, style: Style) -> bool {
        let size = if r.h < 34. { 14. } else { 16. };
        self.button_sized(text, r, enabled, style, size)
    }
    fn button_sized(&self, text: &str, r: Rect, enabled: bool, style: Style, size: f32) -> bool {
        let hover = enabled && r.contains(self.mouse);
        let p = pal();
        let Control { fill, edge, ink } = match (enabled, style, hover) {
            (false, Style::Primary, _) => p.primary_off,
            (false, Style::Secondary, _) => p.secondary_off,
            (false, Style::Bar, _) => p.bar_off,
            (true, Style::Primary, true) => Control {
                fill: p.primary_hover,
                ..p.primary
            },
            (true, Style::Primary, false) => p.primary,
            (true, Style::Secondary, true) => Control {
                fill: p.hover,
                edge: p.accent,
                ink: p.ink,
            },
            (true, Style::Secondary, false) => Control {
                fill: p.strip,
                edge: p.line,
                ink: p.ink,
            },
            (true, Style::Bar, true) => Control {
                fill: p.bar_button_hover,
                edge: p.bar_accent,
                ..p.bar_button
            },
            (true, Style::Bar, false) => p.bar_button,
        };
        if hover {
            gfx::cursor(CursorIcon::PointingHand);
        }
        boxed(r, 5., fill, edge);
        let bold = !matches!(style, Style::Secondary);
        let text = shorten(text, r.w - 16f32.min(size), size);
        centered(
            &text,
            r.center().x,
            r.y + r.h / 2. + size * 0.36,
            size,
            ink,
            bold,
        );
        enabled && hover && self.click
    }
}

// --------------------------------------------------------------- card art

/// Sprite cache key; sizes are physical pixels so sprites stay crisp at any
/// window scale.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Icon(Icon, u16),
    City(u8, u16),
    Echo(u16),
    Food(u16),
    Bonus(u16),
    Hex(u16),
    Age(u16),
    Glyph(Glyph, u16, [u8; 4]),
    Frame(CardColor, bool, u16, u16),
    /// One tile of the table pattern, width and height in pixels.
    Pattern(u16, u16),
    Wash,
}

fn build(key: Key) -> Pixmap {
    let e = &pal().enamel;
    match key {
        Key::Icon(icon, px) => sprites::icon_tile(icon, px.into(), e),
        Key::City(i, px) => sprites::city_tile(CityIcon::ALL[usize::from(i)], px.into(), e),
        Key::Echo(px) => sprites::echo_tile(px.into(), e),
        Key::Food(px) => sprites::food_tile(px.into(), e),
        Key::Bonus(px) => sprites::bonus_tile(px.into(), e),
        Key::Hex(px) => sprites::hex_tile(px.into(), e),
        Key::Age(px) => sprites::age_disc(px.into(), e),
        Key::Glyph(g, px, c) => sprites::glyph(g, px.into(), c.map(|v| f32::from(v) / 255.)),
        Key::Frame(color, city, w, h) => sprites::card_frame(color, city, w.into(), h.into(), e),
        Key::Pattern(w, h) => sprites::pattern_tile(&pal().ground, w.into(), h.into()),
        Key::Wash => match &pal().ground.wash {
            Some(wash) => sprites::wash(wash, 96),
            None => Pixmap::new(1, 1),
        },
    }
}

/// Physical pixels for a length in layout units.
fn phys(units: f32) -> u16 {
    (units * PX.get()).round().clamp(2., 2400.) as u16
}

/// One laid-out run of card text. Colours are looked up when drawn, so
/// cached layouts follow the theme.
#[derive(Clone)]
enum Fx {
    Word(String),
    /// The I DEMAND or I COMPEL lead, in capitals and the demand colour.
    Demand(String),
    Icon(Icon),
    Age(u8),
    Hex,
    Echo,
    /// Food, the Age 0 icon.
    Food,
    /// A boxed value with no number: "every [ ] value" (Archimedes).
    Box,
    /// A paragraph mark such as a karma or Decree.
    Mark(Glyph),
}

/// A card's effect text wrapped for one card size.
struct FxLayout {
    size: f32,
    items: Vec<(f32, f32, Fx)>,
}

/// Procedural card and icon art, rasterized on demand and cached.
#[derive(Default)]
struct Art {
    density: f32,
    theme: Theme,
    /// Martian Internet's text follows the rule the match plays.
    martian_internet_printed: bool,
    sprites: RefCell<HashMap<Key, TextureHandle>>,
    /// Layout coordinates and font sizes are in logical units, not pixels.
    layouts: RefCell<HashMap<(FaceId, u32), FxLayout>>,
    titles: RefCell<HashMap<(FaceId, u32), TitleLayout>>,
}

/// A card title's lines and font size for one card width, in logical units.
struct TitleLayout {
    lines: Vec<String>,
    size: f32,
}

/// Slot origins in card units: top left, bottom left, centre and right, then
/// the Cities top centre and top right.
const SLOTS: [(f32, f32); 6] = [
    (7., 7.),
    (7., 107.),
    (87., 107.),
    (167., 107.),
    (87., 7.),
    (167., 7.),
];
const SLOT: f32 = 36.;
/// Title sizes in card units: full size, the size below which a title
/// breaks onto two lines, and the largest size two lines fit in the band.
const TITLE_SIZE: f32 = 12.5;
const TITLE_SPLIT_BELOW: f32 = 8.;
const TITLE_TWO_LINE_MAX: f32 = 9.;
/// The effect box sits right of the left icon column, as on real cards.
const FX_BOX: Rect = Rect {
    x: 49.,
    y: 33.,
    w: 154.,
    h: 70.,
};

impl Art {
    fn clear_cache(&mut self) {
        self.sprites.get_mut().clear();
        self.layouts.get_mut().clear();
        self.titles.get_mut().clear();
    }

    /// Drop obsolete textures before drawing the next frame. Keeping only the
    /// current density also invalidates layouts measured with the old fonts;
    /// a new theme repaints every sprite.
    fn begin_frame(&mut self, density: f32, martian_internet_printed: bool) {
        if self.density != density {
            self.clear_cache();
            self.density = density;
        }
        if self.martian_internet_printed != martian_internet_printed {
            self.layouts.get_mut().clear();
            self.martian_internet_printed = martian_internet_printed;
        }
        if self.theme != THEME.get() {
            self.sprites.get_mut().clear();
            self.theme = THEME.get();
        }
        PX.set(density);
    }

    fn sprite(&self, key: Key, r: Rect) {
        let mut cache = self.sprites.borrow_mut();
        let t = cache.entry(key).or_insert_with(|| {
            let pm = build(key);
            gfx::load_texture("sprite", pm.w, pm.h, &pm.bytes())
        });
        gfx::draw_texture(t.id(), r);
    }
    fn icon(&self, icon: Icon, x: f32, y: f32, s: f32) {
        self.sprite(Key::Icon(icon, phys(s)), Rect::new(x, y, s, s));
    }
    fn glyph(&self, g: Glyph, x: f32, y: f32, s: f32, color: Color) {
        let c = [color.r, color.g, color.b, color.a].map(|v| (v * 255.).round() as u8);
        self.sprite(Key::Glyph(g, phys(s), c), Rect::new(x, y, s, s));
    }
    fn tile(&self, key: fn(u16) -> Key, x: f32, y: f32, s: f32) {
        self.sprite(key(phys(s)), Rect::new(x, y, s, s));
    }
    /// The Cities Search mark: a magnifier on a dark rimmed disc, centred on
    /// (x, y) like the badge on the printed card.
    fn search_badge(&self, x: f32, y: f32, radius: f32) {
        let e = &pal().enamel;
        draw_circle(x, y, radius + 1., rgba(e.disc_rim));
        draw_circle(x, y, radius, rgba(e.disc));
        let g = radius * 1.5;
        self.glyph(
            Glyph::city(CityIcon::Search),
            x - g / 2.,
            y - g / 2.,
            g,
            rgba(e.disc_ink),
        );
    }
    /// An age numeral on an ivory enamel disc.
    fn age(&self, age: u8, x: f32, y: f32, s: f32, ink: Color) {
        self.tile(Key::Age, x, y, s);
        centered_title(&age.to_string(), x + s / 2., y + s * 0.69, s * 0.52, ink);
    }
    fn draw(&self, id: FaceId, r: Rect) {
        let c = face(id);
        let s = r.w / CARD_W;
        let city = c.set == Set::Cities;
        self.sprite(Key::Frame(c.color, city, phys(r.w), phys(r.h)), r);
        let at = |x: f32, y: f32, w: f32| Rect::new(r.x + x * s, r.y + y * s, w * s, w * s);
        let image = c.image_slot;
        for (slot, &(x, y)) in SLOTS.iter().enumerate().take(c.icons.len()) {
            let tile = at(x, y, SLOT);
            let px = phys(tile.w);
            if c.food_slots.contains(&slot) {
                self.sprite(Key::Food(px), tile);
            } else if let Some(icon) = c.icons[slot] {
                self.sprite(Key::Icon(icon, px), tile);
                // A Search shares its slot with a standard icon: badge its corner.
                if c.city_icons.get(slot).copied().flatten() == Some(CityIcon::Search) {
                    self.search_badge(tile.right() - 3. * s, tile.y + 3. * s, 9.5 * s);
                }
            } else if let Some(city_icon) = c.city_icons.get(slot).copied().flatten() {
                let i = CityIcon::ALL
                    .iter()
                    .position(|&x| x == city_icon)
                    .unwrap_or(0);
                self.sprite(Key::City(i as u8, px), tile);
            } else if let Some(bonus) = c.bonuses.get(slot).copied().flatten() {
                self.sprite(Key::Bonus(px), tile);
                centered_title(
                    &bonus.to_string(),
                    tile.center().x,
                    tile.center().y + 5.4 * s,
                    15. * s,
                    rgba(pal().enamel.disc_ink),
                );
            } else if c.echo_slots.contains(&slot) {
                self.sprite(Key::Echo(px), tile);
            } else if slot == image {
                self.sprite(Key::Hex(px), tile);
            }
        }
        let name = title_case(&c.title);
        let dark = shade(c.color);
        if city {
            let mut size = 16. * s;
            while measure_face(&name, size, Face::Title) > 190. * s && size > 6. * s {
                size *= 0.95;
            }
            centered_title(&name, r.x + 105. * s, r.y + 68. * s, size, band(c.color));
            self.age(c.value, r.x + 92.5 * s, r.y + 79. * s, 25. * s, dark);
            return;
        }
        let mut titles = self.titles.borrow_mut();
        let layout = titles.entry((id, r.w.to_bits())).or_insert_with(|| {
            let avail = if c.set == Set::Base { 122. } else { 104. };
            let reference = TITLE_SIZE * s;
            let (lines, units) = title_lines(&name, avail, |t| {
                measure_face(t, reference, Face::Title) / reference
            });
            // Font sizes snap to whole pixels; shrink until every line fits.
            let mut size = units * s;
            while lines
                .iter()
                .any(|l| measure_face(l, size, Face::Title) > avail * s)
                && size > 5. * s
            {
                size *= 0.95;
            }
            TitleLayout { lines, size }
        });
        let TitleLayout { lines, size } = layout;
        let size = *size;
        // One line sits on the band's usual baseline; two are centred in it.
        let pitch = 0.98 * size;
        let cap = 0.7 * size;
        let first = if lines.len() == 1 {
            r.y + 24. * s
        } else {
            r.y + 19.5 * s - (cap + pitch) / 2. + cap
        };
        for (i, line) in lines.iter().enumerate() {
            let y = first + i as f32 * pitch;
            title(line, r.x + 49.7 * s, y + 0.9 * s, size, pal().title_shadow);
            title(line, r.x + 49. * s, y, size, pal().title_ink);
        }
        self.age(c.value, r.x + 179. * s, r.y + 7. * s, 25. * s, dark);
        if let Some(g) = set_glyph(c.set) {
            self.glyph(g, r.x + 158. * s, r.y + 11. * s, 16. * s, pal().title_ink);
        }
        self.effects(id, r, s);
    }
    fn draw_full(&self, id: FaceId, r: Rect) {
        self.draw(id, r);
    }
    fn effects(&self, id: FaceId, r: Rect, s: f32) {
        let mut layouts = self.layouts.borrow_mut();
        let layout = layouts
            .entry((id, r.w.to_bits()))
            .or_insert_with(|| layout_effects(id, s, self.martian_internet_printed));
        let (bx, by) = (r.x + FX_BOX.x * s, r.y + FX_BOX.y * s);
        let size = layout.size;
        let line = size * 1.16;
        let inline = size * 1.22;
        for (x, y, fx) in &layout.items {
            let (x, y) = (bx + x, by + y);
            let top = y + (line - inline) / 2. - size * 0.04;
            match fx {
                Fx::Word(text) => {
                    draw_face(text, x, y + size * 0.86, size, pal().card_ink, Face::Body);
                }
                Fx::Demand(text) => {
                    draw_face(text, x, y + size * 0.86, size, pal().demand, Face::Title);
                }
                Fx::Icon(icon) => self.icon(*icon, x, top, inline),
                Fx::Age(age) => self.age(*age, x, top, inline, pal().card_ink),
                Fx::Hex => self.tile(Key::Hex, x, top, inline),
                Fx::Echo => self.glyph(Glyph::Echo, x, top, inline, pal().card_ink),
                Fx::Food => self.tile(Key::Food, x, top, inline),
                Fx::Box => self.tile(Key::Age, x, top, inline),
                Fx::Mark(g) => self.glyph(*g, x, top, inline, pal().card_ink),
            }
        }
    }
}

/// Echo effects first (marked with the ripple), then the dogma effects, each
/// led by its featured icon, or a Figure's karmas. Text tokens like `[5]`
/// and `{[CONCEPT]}` become age discs and icon tiles.
fn effect_runs(id: FaceId, martian_internet_printed: bool) -> Vec<Vec<(Fx, bool)>> {
    paragraphs(id, martian_internet_printed)
        .iter()
        .map(|p| {
            let mut runs = match p.lead {
                Lead::Echo => vec![(Fx::Echo, false)],
                Lead::Icon(icon) => vec![(Fx::Icon(icon), false)],
                Lead::Food => vec![(Fx::Food, false)],
                Lead::Karma => vec![(Fx::Mark(Glyph::Karma), false)],
                Lead::Decree => vec![(Fx::Mark(Glyph::Decree), false)],
            };
            text_runs(&p.text, &mut runs);
            runs
        })
        .collect()
}

/// Appends words and inline symbols; `true` glues a run to the previous one.
fn text_runs(text: &str, out: &mut Vec<(Fx, bool)>) {
    // An empty box would otherwise split into two words.
    let text = text.replace("[ ]", "[BOX]");
    let mut text = text.trim();
    for lead in ["I DEMAND", "I COMPEL"] {
        if let Some(rest) = text.strip_prefix(lead) {
            out.push((Fx::Demand(lead.into()), false));
            text = rest;
        }
    }
    let word = |t: &str| Fx::Word(t.into());
    for chunk in text.split_whitespace() {
        let mut rest = chunk;
        let mut glue = matches!(chunk, "." | "!" | "," | ";");
        while !rest.is_empty() {
            let Some(open) = rest.find('[') else {
                out.push((word(rest.trim_matches(['{', '}'])), glue));
                break;
            };
            let before = rest[..open].trim_end_matches('{');
            if !before.is_empty() {
                out.push((word(before), glue));
                glue = true;
            }
            let Some(close) = rest[open..].find(']') else {
                out.push((word(&rest[open..]), glue));
                break;
            };
            let token = &rest[open + 1..open + close];
            let fx = if token == "IMAGE" || token == "HEX" {
                Fx::Hex
            } else if token == "FOOD" {
                Fx::Food
            } else if token == "BOX" {
                Fx::Box
            } else if let Ok(age) = token.parse() {
                Fx::Age(age)
            } else if let Some(icon) = icon_named(token) {
                Fx::Icon(icon)
            } else {
                word(token)
            };
            out.push((fx, glue));
            glue = true;
            rest = rest[open + close + 1..].trim_start_matches('}');
        }
    }
}

/// Lays out a card title in a band `avail` card units wide; `width` gives a
/// text's width at size 1. A title that would shrink below
/// TITLE_SPLIT_BELOW on one line breaks at the space that allows the largest
/// size, the most balanced break among equals, as on the printed cards.
/// Returns the lines and their size in card units.
fn title_lines(name: &str, avail: f32, width: impl Fn(&str) -> f32) -> (Vec<String>, f32) {
    let fit = |w: f32, max: f32| if w > 0. { (avail / w).min(max) } else { max };
    let one = fit(width(name), TITLE_SIZE).max(5.);
    if one >= TITLE_SPLIT_BELOW {
        return (vec![name.to_owned()], one);
    }
    let best = name
        .match_indices(' ')
        .map(|(i, _)| {
            let (a, b) = (&name[..i], &name[i + 1..]);
            let (wa, wb) = (width(a), width(b));
            (fit(wa.max(wb), TITLE_TWO_LINE_MAX), (wa - wb).abs(), a, b)
        })
        .max_by(|x, y| x.0.total_cmp(&y.0).then(y.1.total_cmp(&x.1)));
    match best {
        Some((size, _, a, b)) if size > one => (vec![a.to_owned(), b.to_owned()], size),
        _ => (vec![name.to_owned()], one),
    }
}

/// Wraps a card's effects into the effect box at the largest size that fits.
fn layout_effects(id: FaceId, s: f32, martian_internet_printed: bool) -> FxLayout {
    let paragraphs = effect_runs(id, martian_internet_printed);
    let (box_w, box_h) = (FX_BOX.w * s, FX_BOX.h * s);
    let mut best = FxLayout {
        size: 5. * s,
        items: Vec::new(),
    };
    for units in [
        8.8, 8.5, 8.2, 7.9, 7.6, 7.3, 7., 6.8, 6.6, 6.4, 6.2, 6., 5.8, 5.6, 5.4,
    ] {
        let size = units * s;
        let line = size * 1.16;
        let space = size * 0.26;
        let mut items = Vec::new();
        let mut y = 0.;
        for runs in &paragraphs {
            let mut x = 0.;
            for (fx, glue) in runs {
                let w = match fx {
                    Fx::Word(t) => measure_face(t, size, Face::Body),
                    Fx::Demand(t) => measure_face(t, size, Face::Title),
                    Fx::Icon(_)
                    | Fx::Age(_)
                    | Fx::Hex
                    | Fx::Echo
                    | Fx::Food
                    | Fx::Box
                    | Fx::Mark(_) => size * 1.22,
                };
                let gap = if *glue || x == 0. { 0. } else { space };
                if x > 0. && x + gap + w > box_w && !glue {
                    x = 0.;
                    y += line;
                } else {
                    x += gap;
                }
                items.push((x, y, fx.clone()));
                x += w;
            }
            y += line + 2.4 * s;
        }
        best = FxLayout { size, items };
        if y - 2.4 * s <= box_h {
            break;
        }
    }
    best
}

// --------------------------------------------------------------- view state

#[derive(Default)]
struct View {
    /// Card shown enlarged this frame (a hovered card name, here or in the log).
    zoom: Option<FaceId>,
    tooltip: Option<String>,
    tooltip_icons: TooltipIcons,
    /// Card named by the hovered choice button.
    highlight: Option<FaceId>,
    suggested_card: Option<FaceId>,
    clicked_card: Option<FaceId>,
    /// A clicked card with several options: the choice bar shows only those.
    card_options: Option<FaceId>,
    /// Card opened full size by a right click; the next click closes it.
    pinned: Option<PinnedCard>,
    clicked_achievement: Option<usize>,
    /// Stays open while the pointer moves from a Safe stat into its card backs.
    safe: Option<(usize, Rect)>,
    /// Safe popup was opened by a tap on touch and stays open until dismissed.
    safe_pinned: bool,
    /// A tapped tooltip or clicked splay arrow stays open until dismissed.
    pinned_tooltip: Option<(String, TooltipIcons, Vec2)>,
    popup: Option<Popup>,
    deck_tab: DeckTab,
    deck_set: usize,
    focus_hint: bool,
    /// How far the popup's title bar has been dragged from the centre.
    popup_offset: Vec2,
    /// Where the popup was last drawn, and whether its title bar is being
    /// dragged: the choice panel beneath must not take that pointer.
    popup_rect: Option<Rect>,
    popup_dragged: bool,
    /// The step and layout whose initial popup has already been handled.
    auto_popup: Option<(usize, bool)>,
    choice_open: bool,
    /// First visible hand row.
    hand_scroll: usize,
    /// While the hand's scrollbar is dragged: where on the thumb it was grabbed.
    hand_drag: Option<f32>,
    /// Vertical touch-drag accumulator for stepping through hand rows.
    hand_touch_drag: f32,
    copied_at: Option<f64>,
    #[cfg(not(target_arch = "wasm32"))]
    copying: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    #[cfg(not(target_arch = "wasm32"))]
    copy_error: Option<String>,
    choices_page: usize,
    tab: usize,
    expanded: bool,
    /// None follows the newest log entry.
    log_scroll: Option<f32>,
    /// While the log's scrollbar is dragged: where on the thumb it was grabbed.
    log_drag: Option<f32>,
    help_scroll: f32,
    log: Option<LogCache>,
}

/// Windows over the table; the choice panel stays usable beneath them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Popup {
    Stack(usize, CardColor),
    Museums(usize),
    Pile(usize, Pile),
    /// A player's achievements: standard cards (tracked when enabled), then
    /// the tokens and issued Decrees.
    Achievements(usize),
    /// Available standard achievements in the supply.
    AvailableAchievements,
    /// The junk: fronts for a seat the engine lets look (von Braun), tracked
    /// cards when enabled, else backs.
    Junk,
    Specials,
    /// Reference catalogue, or the remaining cards in draw order and unlocated
    /// cards with this back.
    Deck(Set, u8),
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum DeckTab {
    #[default]
    Tracking,
    Reference,
}

impl DeckTab {
    const TABS: [(Self, &'static str); 2] = [
        (Self::Tracking, "Tracking"),
        (Self::Reference, "Card reference"),
    ];
}

fn legal_card(game: &Game, id: FaceId) -> bool {
    game.human_turn() && game.view.option_cards().any(|c| c == id)
}

// -------------------------------------------------------------- rich text

/// A text colour role, looked up when drawn so cached log rows follow the
/// theme.
#[derive(Clone, Copy)]
enum Tone {
    Text,
    You,
    Rival,
    Hue(CardColor),
}
impl Tone {
    fn color(self) -> Color {
        match self {
            Tone::Text => pal().ink,
            Tone::You => pal().you,
            Tone::Rival => pal().rival,
            Tone::Hue(c) => hue(c),
        }
    }
}

#[derive(Clone)]
enum Piece {
    Word(String, bool, Tone),
    Card(FaceId, String),
    Back(Set, u8),
    Icon(Icon),
}

fn pieces(segs: &[Seg], human: usize, two_player: bool) -> Vec<Piece> {
    fn words(out: &mut Vec<Piece>, text: &str, bold: bool, tone: Tone) {
        for word in text.split_inclusive(' ') {
            out.push(Piece::Word(word.into(), bold, tone));
        }
    }
    let mut out = Vec::new();
    for seg in segs {
        match seg {
            Seg::Text(t) => words(&mut out, t, false, Tone::Text),
            Seg::Strong(t) => words(&mut out, t, true, Tone::Text),
            Seg::Name(p) => words(
                &mut out,
                name(*p, human, two_player),
                true,
                if *p == human { Tone::You } else { Tone::Rival },
            ),
            Seg::Hue(c) => words(&mut out, &c.name().to_lowercase(), true, Tone::Hue(*c)),
            Seg::Card(id) => out.push(Piece::Card(*id, title_case(&face(*id).title))),
            Seg::Back(set, age) => out.push(Piece::Back(*set, *age)),
            Seg::Icon(icon) => out.push(Piece::Icon(*icon)),
        }
    }
    out
}

fn piece_width(p: &Piece, size: f32) -> f32 {
    match p {
        Piece::Word(t, bold, _) => measure(t, size, *bold),
        Piece::Card(_, title) => measure(title, size * 0.93, false) + size + 12.,
        Piece::Back(..) | Piece::Icon(_) => size + 6.,
    }
}

/// Wraps pieces into rows of (x, piece) no wider than `width`.
fn flow(pieces: Vec<Piece>, width: f32, size: f32) -> Vec<Vec<(f32, Piece)>> {
    let mut rows = vec![Vec::new()];
    let mut x = 0.;
    for p in pieces {
        let w = piece_width(&p, size);
        if x + w > width && x > 0. {
            rows.push(Vec::new());
            x = 0.;
        }
        rows.last_mut().unwrap().push((x, p));
        x += w;
    }
    rows
}

/// Draws one piece whose row starts at `at`; hovering a card chip zooms it.
/// Selectable pieces (the log's) can be highlighted and copied as text.
fn draw_piece(
    p: &Piece,
    at: Vec2,
    size: f32,
    selectable: bool,
    input: &Input,
    art: &Art,
    view: &mut View,
) {
    let (x, top) = (at.x, at.y);
    let h = size + 5.;
    let base = top + size * 1.02;
    let text = |t: &str, x: f32, size: f32, color: Color, bold: bool| {
        if selectable {
            gfx::selectable_text(t, x, base, size, color, face_of(bold));
        } else {
            draw_str(t, x, base, size, color, bold);
        }
    };
    match p {
        Piece::Word(t, bold, tone) => text(t, x, size, tone.color(), *bold),
        Piece::Card(id, title) => {
            let c = face(*id);
            let tw = measure(title, size * 0.93, false);
            let r = Rect::new(x + 1., top, tw + size + 8., h);
            rrect(r, 3., band(c.color));
            text(title, r.x + 4., size * 0.93, pal().title_ink, true);
            let age = Rect::new(r.right() - size - 1., r.y + 1., size, h - 2.);
            rrect(age, 2., shade(c.color));
            chip_numeral(
                &c.age.to_string(),
                age.center().x,
                base - 0.5,
                size * 0.8,
                pal().title_ink,
                selectable,
            );
            if r.contains(input.mouse) {
                if !input.touch {
                    view.zoom = Some(*id);
                }
                draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.5, pal().glow);
                if input.right_click || (input.touch && input.click) {
                    view.pinned = Some(PinnedCard::new(*id, input.touch));
                }
            }
        }
        Piece::Back(set, age) => {
            let r = Rect::new(x + 2., top, size + 2., h);
            back_chip(*set, *age, r, selectable);
            if r.contains(input.mouse) {
                view.tooltip = Some(format!("A hidden {} {age} card", set.name()));
            }
        }
        Piece::Icon(icon) => {
            // Copied as its name; drawn over the name's selection highlight.
            if selectable {
                let name = title_case(icon.name());
                gfx::selectable_stand_in(&name, x + 2., base, size + 2., size, Face::Body);
            }
            art.icon(*icon, x + 2., top + 1., size + 2.);
        }
    }
}

// --------------------------------------------------------------------- log

/// The viewer's log as plain text for the clipboard.
fn log_text(game: &Game) -> String {
    let mut out = String::new();
    for entry in &game.view.log {
        match entry {
            Entry::Header(text, _) => out.push_str(&format!("\n{text}\n")),
            Entry::Gap => {}
            Entry::Line(level, segs, count) => {
                out.push_str(&"  ".repeat(usize::from(*level) + 1));
                out.push_str(&plain(segs, game.human, game.two_player));
                if *count > 1 {
                    out.push_str(&format!(" ×{count}"));
                }
                out.push('\n');
            }
        }
    }
    out.trim_start().to_owned()
}

/// The quick reference the help screen prints.
const RULES: &str = "Two actions per turn; the starting player takes one action on the first turn.\n\
Draw from your highest top-card value. With Echoes, a unique highest top card draws Echoes.\n\
Empty base ages are skipped; an empty expansion deck falls back to Base.\n\
With Echoes, a Meld action promotes one eligible Forecast card for a separate free Dogma.\n\
Choose Dogma on a top card to execute its visible echoes and dogma effects.\n\
Achievements need a top card of at least that value and 5 × value points.\n\
Each achievement already owned of that value adds another 5 × value to the cost.\n\
Six achievements plus one per expansion win at the end of an action. A draw above 11 ends by score.\n\
Self-executing or super-executing a card inside a card effect first draws and achieves an 11 (the Chain rule).\n\
With Figures, Figure cards carry karmas (Would, When and Each clauses) and Decree permissions instead of dogmas.\n\
With Cities, a new-color Meld action or a splay draws a City unless you have one in hand.\n\
City icons trigger only on Meld actions; Cities cannot be chosen for Dogma.\n\
Once per turn, a qualifying top City lets you junk a hand card to endorse a Dogma (including a promoted Dogma).\n\
Endorse doubles your non-demand effects and demands, including echoes; sharing still executes once.\n\
Visible fountains count as achievements; flags count if no opponent has more visible cards of that color.\n\
With Artifacts, a Meld action digs when the covered card has at least the new card's value or the image positions match.\n\
Dig at the covered value; you may instead seize an opponent's Museum holding that value.\n\
At turn start, optionally take your display's free Dogma, then store that Artifact in a Museum (or hand if none remain).\n\
When the last Museum fills, return all stored Artifacts; the sole player with most Museums claims one as an achievement.\n\
Martian Internet starts its printed subgame.\n\
Special achievements (or claim via the named card):\n\
  Monument: 4 top demands / Masonry. Empire: 3 of each non-Avatar standard icon / Construction.\n\
  World: 12 Efficiency / Translation. Wonder: 5 colors splayed right or better / Invention.\n\
  Universe: 5 top cards of value 8+ / Astronomy.\n\
  Supremacy: 3 of one icon type in each of 4 colors / Novel. Destiny: 5 Forecast cards / Barometer.\n\
  Wealth: 8 bonuses / Palampore. Heritage: 8 visible images in one color / Loom.\n\
  History: 4 visible echo effects in one color / Photography.\n";

/// Larger type in the expanded log and the full-width portrait panel.
fn log_size(width: f32) -> f32 {
    (width / 40.).clamp(if width >= 490. { 17. } else { 14. }, 24.)
}

enum Row {
    Header(String, bool),
    Items(f32, Vec<(f32, Piece)>),
}
struct LogCache {
    /// The view version and width it was laid out for.
    key: (u64, u32),
    rows: Vec<(f32, Row)>,
    height: f32,
}

fn build_log(game: &Game, width: f32) -> LogCache {
    let size = log_size(width);
    let mut rows = Vec::new();
    let mut y = 4.;
    for entry in &game.view.log {
        match entry {
            Entry::Header(text, current) => {
                y += 6.;
                rows.push((y, Row::Header(text.clone(), *current)));
                y += size + 12.;
            }
            Entry::Gap => y += 6.,
            Entry::Line(level, segs, count) => {
                let mut segs = segs.clone();
                if *count > 1 {
                    segs.push(Seg::Strong(format!("  ×{count}")));
                }
                let indent = 8. + f32::from(*level) * 16.;
                for (i, row) in flow(
                    pieces(&segs, game.human, game.two_player),
                    width - indent - 12.,
                    size,
                )
                .into_iter()
                .enumerate()
                {
                    let x = indent + if i > 0 { 12. } else { 0. };
                    rows.push((y, Row::Items(x, row)));
                    y += size + 6.;
                }
            }
        }
    }
    LogCache {
        key: (game.version, width.to_bits()),
        rows,
        height: y + 6.,
    }
}

fn log_panel(game: &Game, r: Rect, input: &Input, art: &Art, view: &mut View) {
    let key_matches = view
        .log
        .as_ref()
        .is_some_and(|log| log.key == (game.version, r.w.to_bits()));
    if !key_matches {
        view.log = Some(build_log(game, r.w));
    }
    let log = view.log.take().unwrap();
    panel(r);
    let max = (log.height - r.h).max(0.);
    if r.contains(input.mouse) && input.scroll != 0. {
        let current = view.log_scroll.unwrap_or(max);
        let next = (current - input.scroll.signum() * 60.).clamp(0., max);
        view.log_scroll = (next < max - 1.).then_some(next);
    }
    // The scrollbar: drag the thumb, or click the track to jump there.
    let bar = (r.h * r.h / log.height).max(24.);
    let travel = r.h - bar - 6.;
    let track = Rect::new(r.right() - 14., r.y + 3., 14., r.h - 6.);
    if max > 0. && input.press && track.contains(input.mouse) {
        let top = track.y + travel * view.log_scroll.unwrap_or(max).min(max) / max;
        let grab = input.mouse.y - top;
        view.log_drag = Some(if (0. ..=bar).contains(&grab) {
            grab
        } else {
            bar / 2.
        });
    }
    if let Some(grab) = view.log_drag {
        if input.held && max > 0. {
            let t = ((input.mouse.y - grab - track.y) / travel).clamp(0., 1.);
            let next = t * max;
            view.log_scroll = (next < max - 1.).then_some(next);
            gfx::claim_touch_drag();
        } else {
            view.log_drag = None;
        }
    } else if max > 0.
        && let Some((start, delta)) = input.touch_drag
        && r.contains(start)
        && delta.y != 0.
        && (!input.zoomed || delta.y.abs() >= delta.x.abs())
    {
        let current = view.log_scroll.unwrap_or(max);
        let next = (current - delta.y).clamp(0., max);
        if !input.zoomed || (next - current).abs() > 0.01 {
            view.log_scroll = (next < max - 1.).then_some(next);
            gfx::claim_touch_drag();
        }
    }
    let size = log_size(r.w);
    let offset = view.log_scroll.unwrap_or(max).min(max);
    for (y, row) in &log.rows {
        let top = r.y + y - offset;
        let h = if matches!(row, Row::Header(..)) {
            size + 8.
        } else {
            size + 6.
        };
        if top < r.y + 2. || top + h > r.bottom() - 2. {
            continue;
        }
        match row {
            Row::Header(text, current) => {
                let band = Rect::new(r.x + 6., top, r.w - 12., h);
                // A wash fading to the right, stronger for the current turn.
                let wash = pal().log_wash;
                let strength = wash.a * if *current { 1. } else { 0.52 };
                gfx::draw_gradient(
                    band,
                    Color {
                        a: strength,
                        ..wash
                    },
                    Color { a: 0., ..wash },
                );
                draw_rectangle(band.x, band.y, 2., band.h, pal().accent);
                gfx::selectable_text(
                    text,
                    band.x + 9.,
                    band.y + size + 2.,
                    size - 1.,
                    if *current {
                        pal().log_head_now
                    } else {
                        pal().log_head
                    },
                    Face::Title,
                );
            }
            Row::Items(x, items) => {
                for (px, piece) in items {
                    draw_piece(piece, vec2(r.x + x + px, top), size, true, input, art, view);
                }
            }
        }
    }
    if max > 0. {
        let active = view.log_drag.is_some() || track.contains(input.mouse);
        let (x, w) = if active {
            (r.right() - 9., 6.)
        } else {
            (r.right() - 7., 4.)
        };
        rrect(
            Rect::new(x, track.y + travel * offset / max, w, bar),
            w / 2.,
            if active { pal().accent } else { pal().line },
        );
    }
    let jump = Rect::new(r.center().x - 70., r.bottom() - 40., 140., 30.);
    if view.log_scroll.is_some() {
        gfx::cover("jump-to-latest", jump);
    }
    if view.log_scroll.is_some() && input.button("Jump to latest", jump, true, Style::Primary) {
        view.log_scroll = None;
    }
    view.log = Some(log);
}

fn help_panel(r: Rect, input: &Input, view: &mut View) {
    panel(r);
    let text = format!(
        "HOW TO PLAY\n\nWhen it is your move, legal cards glow. Tap a card to play it. On small screens, use Draw to draw a card. Other decisions open a list of options. Close the list to study the board and tap Choose to reopen it. On larger screens, the list stays below your hand. Keys 1-9 select numbered options.\n\nClick a glowing supply achievement to claim it, or click Achieve (the trophy on phones) to see available achievements. Hover (or tap on touch) a player's Safe to see its ordered secrets; click a glowing secret to choose it. Safe numbers show count/capacity. Unknown fronts stay hidden, even in your own Safe.\n\nRight-click a card, or a card name in the log, to see it full size; click again to close it. Hovering a name in the log also previews it. Copy log puts the whole log on the clipboard. On touchscreens, pinch to zoom, drag to pan or scroll, and long-press a card to read it full size (a tap works on any card you can't play, or a card name in the log). Pinch the open card to zoom, drag to pan, and tap to return to the table.\n\nScroll over your hand, or drag the bar at its right edge, to see more rows. Each player's summary counts every zone: achievements, score, hand, forecast, Safe and Museums, with the limit after a slash. Issued Decrees sit with the achievements. Hover a count for details and click it to see the cards: fronts for your own hand and forecast, backs for the opponent's unless a rule lets you look (Emperor Meiji's borrowed hand, a Hitchhiking controller's inspection). Click the junk count to see the junk; with Wernher von Braun it shows its fronts. The forecast opens by itself when you promote.\n\nUnder each stack, click its size to see the cards. Tap the splay arrow to check what buried cards add. On phones, Game log opens the log and Help. Choose a set above the decks to see its counts. Specials opens the special achievements and available Decrees. With Artifacts, the sixth column is the artifact on display.\n\nYou can turn on hints and card tracking in Setup. Card tracking shows every uniquely known face-down card — in decks, opponent private piles, achievements, the junk and Safes. Tap a deck to switch between its remaining cards in draw order and the complete card reference. Hint searches up to 4,096 simulations and marks its suggested option. You still choose the move.\n\nIn 2-player mode, Switch seats changes your view. Autoswitch follows the next actual choice, including shared effects and demands; forced choices and shortcuts resolve first.\n\nUndo (Ctrl+Z) restores your previous choice (either player's in 2-player mode). Esc opens setup. F11 toggles fullscreen. F12 saves a screenshot.\n\nQUICK REFERENCE\n\n{RULES}\n\nInari plays Innovation, a game by Carl Chudyk. Fonts: Cinzel and Alegreya Sans (SIL Open Font License)."
    );
    let size = log_size(r.w) + 1.;
    let all = lines(&text, r.w - 28., size);
    let row = size * 1.35;
    let visible = ((r.h - 24.) / row).floor() as usize;
    let max = all.len().saturating_sub(visible) as f32;
    if r.contains(input.mouse) && input.scroll != 0. {
        view.help_scroll -= input.scroll.signum() * 3.;
    }
    if max > 0.
        && let Some((start, delta)) = input.touch_drag
        && r.contains(start)
        && delta.y != 0.
        && (!input.zoomed || delta.y.abs() >= delta.x.abs())
    {
        let next = (view.help_scroll - delta.y / row).clamp(0., max);
        if !input.zoomed || (next - view.help_scroll).abs() > 1e-4 {
            view.help_scroll = next;
            gfx::claim_touch_drag();
        }
    }
    view.help_scroll = view.help_scroll.clamp(0., max);
    for (i, line) in all
        .iter()
        .skip(view.help_scroll as usize)
        .take(visible)
        .enumerate()
    {
        let caps = !line.is_empty() && line.chars().all(|c| !c.is_lowercase());
        gfx::selectable_text(
            line,
            r.x + 14.,
            r.y + 14. + size + i as f32 * row,
            size,
            if caps { pal().accent } else { pal().ink },
            face_of(caps),
        );
    }
}

// ------------------------------------------------------------------- table

struct Stats {
    achievements: usize,
    score: i64,
    icons: [usize; 7],
    food: usize,
}
fn stats(game: &Game, player: usize) -> Stats {
    let p = &game.view.players[player];
    Stats {
        achievements: p.achievement_count,
        score: p.score_total,
        icons: p.icons,
        food: p.food,
    }
}
/// A card's code, title, face-up value and color on one line.
fn face_line(id: FaceId) -> String {
    let f = face(id);
    format!("{} {} [{} {}]", f.code, f.title, f.value, f.color.name())
}
/// A card's public back, such as "Echoes 3".
fn back(id: FaceId) -> String {
    let f = face(id);
    format!("{} {}", f.set.name(), f.age)
}

/// A zone counted in a player's summary.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Zone {
    Achievements,
    Score,
    Hand,
    Forecast,
    Safe,
    Museums,
}

impl Zone {
    fn glyph(self) -> Glyph {
        match self {
            Zone::Achievements => Glyph::Achievement,
            Zone::Score => Glyph::Score,
            Zone::Hand => Glyph::Hand,
            Zone::Forecast => Glyph::Forecast,
            Zone::Safe => Glyph::Safe,
            Zone::Museums => Glyph::Museum,
        }
    }

    /// The zones a summary shows: achievements, score and hand always, the
    /// others when their expansion is in play or the zone holds something.
    fn shown(game: &Game, player: usize) -> Vec<Zone> {
        let v = &game.view;
        let p = &v.players[player];
        let mut zones = vec![Zone::Achievements, Zone::Score, Zone::Hand];
        if v.echoes || !p.forecast.is_empty() {
            zones.push(Zone::Forecast);
        }
        if v.unseen || !p.safe.is_empty() {
            zones.push(Zone::Safe);
        }
        if v.artifacts || !p.museums.is_empty() {
            zones.push(Zone::Museums);
        }
        zones
    }

    /// The count shown and, after it in small type, a zone's limit
    /// ("/9") or the score pile's card count ("(17)").
    fn numbers(self, game: &Game, player: usize) -> (String, Option<String>) {
        let v = &game.view;
        let p = &v.players[player];
        match self {
            Zone::Achievements => (
                p.achievement_count.to_string(),
                Some(format!("/{}", v.achievements_needed)),
            ),
            Zone::Score => (
                p.score_total.to_string(),
                Some(format!("({})", p.score.len())),
            ),
            Zone::Hand => (p.hand.len().to_string(), None),
            Zone::Forecast => (
                p.forecast.len().to_string(),
                Some(format!("/{}", p.forecast_limit)),
            ),
            Zone::Safe => (p.safe.len().to_string(), Some(format!("/{}", p.safe_limit))),
            Zone::Museums => (p.museums.len().to_string(), None),
        }
    }

    /// Whether a legal choice names a card in this zone. Your own hand glows
    /// in the hand strip itself; an opponent's borrowed hand glows here.
    fn has_legal(self, game: &Game, player: usize) -> bool {
        let p = &game.view.players[player];
        match self {
            Zone::Score => p.score.iter().any(|&id| legal_card(game, id)),
            Zone::Forecast => p.forecast.iter().any(|&id| legal_card(game, id)),
            Zone::Hand if player != private_owner(game) => {
                p.hand.iter().any(|&id| legal_card(game, id))
            }
            Zone::Museums => p.museums.iter().any(|&(_, id)| legal_card(game, id)),
            Zone::Safe => game.human_turn() && p.safe.iter().any(|c| c.legal),
            _ => false,
        }
    }

    /// Whether the suggested card lives inside this zone's popup.
    fn has_hint(self, game: &Game, player: usize, suggested: FaceId) -> bool {
        let p = &game.view.players[player];
        match self {
            Zone::Score => p.score.contains(&suggested),
            Zone::Forecast => p.forecast.contains(&suggested),
            Zone::Hand if player != private_owner(game) => p.hand.contains(&suggested),
            Zone::Museums => p.museums.iter().any(|&(_, id)| id == suggested),
            _ => false,
        }
    }

    /// The window a click opens; the Safe opens on hover instead.
    fn popup(self, player: usize) -> Option<Popup> {
        match self {
            Zone::Achievements => Some(Popup::Achievements(player)),
            Zone::Score => Some(Popup::Pile(player, Pile::Score)),
            Zone::Hand => Some(Popup::Pile(player, Pile::Hand)),
            Zone::Forecast => Some(Popup::Pile(player, Pile::Forecast)),
            Zone::Museums => Some(Popup::Museums(player)),
            Zone::Safe => None,
        }
    }
}

fn zone_tip(zone: Zone, game: &Game, player: usize) -> String {
    let v = &game.view;
    let p = &v.players[player];
    match zone {
        Zone::Achievements => {
            let held = p
                .achievements
                .iter()
                .map(|a| match a {
                    Held::Card(c) => back(*c),
                    Held::Special(s) => title_case(s.name()),
                    Held::Museum(id) => format!("Museum {}", id + 1),
                })
                .chain(p.decrees.iter().map(|(d, _)| format!("{d} Decree")))
                .collect::<Vec<_>>();
            format!(
                "Achievements: {} of {} needed to win{}{}",
                p.achievement_count,
                v.achievements_needed,
                if v.cities {
                    " (includes active flags and fountains)"
                } else {
                    ""
                },
                if held.is_empty() {
                    String::new()
                } else {
                    format!("\n{}", held.join(", "))
                }
            )
        }
        Zone::Score => {
            let mut values: Vec<u8> = p.score.iter().map(|&id| face(id).value).collect();
            values.sort_unstable_by(|a, b| b.cmp(a));
            let cards: i64 = values.iter().map(|&v| i64::from(v)).sum();
            format!(
                "Score {} ({} cards in the score pile, {} from bonuses){}{}",
                p.score_total,
                p.score.len(),
                p.bonus_score,
                if p.score_visible && !values.is_empty() {
                    format!(
                        "\nCard values: {} (total {cards})",
                        values
                            .iter()
                            .map(u8::to_string)
                            .collect::<Vec<_>>()
                            .join(" ")
                    )
                } else if !p.score_visible {
                    format!("\nBacks: {}", backs(&p.score))
                } else {
                    String::new()
                },
                if p.bonuses.is_empty() {
                    String::new()
                } else {
                    "\nBonus icons: the highest scores its value, each other one point:".to_string()
                },
            )
        }
        Zone::Hand => format!(
            "Hand: {} cards{}",
            p.hand.len(),
            if !p.hand_visible {
                format!("\nBacks: {}", backs(&p.hand))
            } else {
                String::new()
            }
        ),
        Zone::Forecast => format!(
            "Forecast: {} cards, limit {}{}",
            p.forecast.len(),
            p.forecast_limit,
            if !p.forecast_visible {
                format!("\nBacks: {}", backs(&p.forecast))
            } else {
                String::new()
            }
        ),
        Zone::Safe => format!("Safe: {} secrets / {} capacity", p.safe.len(), p.safe_limit),
        Zone::Museums => format!(
            "{} Museum{}. {} available; {} junked.",
            p.museums.len(),
            if p.museums.len() == 1 { "" } else { "s" },
            v.supply.museums_available,
            v.supply.museums_junked
        ),
    }
}

fn safe_popup_rect(anchor: Rect, count: usize, width_limit: f32) -> Rect {
    let width = (count.max(1) as f32 * 118. + 24.).clamp(330., width_limit - 16.);
    Rect::new(
        anchor.x.clamp(8., (width_limit - width - 8.).max(8.)),
        anchor.bottom(),
        width,
        152.,
    )
}

/// The pulsing glow around a legal choice.
fn glow(r: Rect) {
    let pulse = (gfx::time() * 3.).sin() as f32 * 0.5 + 0.5;
    for i in 1..=6 {
        let d = i as f32 * 1.6 + 1.;
        let a = (0.3 - i as f32 * 0.045).max(0.) * (0.65 + 0.35 * pulse);
        draw_rectangle_lines(
            r.x - d,
            r.y - d,
            r.w + 2. * d,
            r.h + 2. * d,
            1.8,
            Color {
                a,
                ..pal().glow_halo
            },
        );
    }
    draw_rectangle_lines(r.x - 2., r.y - 2., r.w + 4., r.h + 4., 4., pal().glow);
}

/// Back-only rendering cannot accidentally reveal a hidden card's face.
/// Backs show what is public: the set (its emblem and name) and the age.
fn card_back(art: &Art, set: Set, age: u8, r: Rect, legal: bool) {
    if legal {
        glow(r);
    }
    let ink = set_on_back(set);
    boxed(r, 5., set_color(set), rgba(pal().enamel.rim));
    let wire = Color {
        a: 0.5,
        ..rgba(pal().enamel.rim)
    };
    draw_rectangle_lines(r.x + 4., r.y + 4., r.w - 8., r.h - 8., 1., wire);
    // Laid out for the 77-unit Safe tile; larger backs scale up.
    let s = r.h / 77.;
    let band = Rect::new(r.x + 4., r.y + 46. * s, r.w - 8., 1.);
    draw_rectangle(band.x, band.y, band.w, 1., wire);
    let emblem = 24. * s;
    let (ex, ey) = (r.x + 9. * s, r.y + 10. * s);
    match set_glyph(set) {
        Some(g) => art.glyph(g, ex, ey, emblem, ink),
        None => brand(ex, ey, emblem),
    }
    let name_x = ex + emblem + 6. * s;
    let avail = (r.right() - name_x - 5. * s).max(1.);
    let base = 12. * s;
    let name_size = base.min(base * avail / measure_face(set.name(), base, Face::Title).max(1.));
    title(set.name(), name_x, ey + emblem * 0.68, name_size, ink);
    centered_title(&age.to_string(), r.center().x, r.y + 70. * s, 22. * s, ink);
}

/// A small face-down card: its set colour and age are public.
fn back_chip(set: Set, age: u8, r: Rect, selectable: bool) {
    rrect(r, 2., set_color(set));
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 1., pal().back_edge);
    chip_numeral(
        &age.to_string(),
        r.center().x,
        r.y + r.h * 0.73,
        r.h * 0.6,
        set_on_back(set),
        selectable,
    );
}

fn safe_popup(
    game: &mut Game,
    input: &Input,
    art: &Art,
    view: &mut View,
    was_pinned: bool,
    width: f32,
) {
    let Some((player, anchor)) = view.safe else {
        return;
    };
    let cards = game.view.players[player].safe.clone();
    let r = safe_popup_rect(anchor, cards.len(), width);
    if view.safe_pinned {
        if was_pinned && input.click && !r.contains(input.mouse) {
            view.safe = None;
            view.safe_pinned = false;
            return;
        }
    } else if !anchor.contains(input.mouse) && !r.contains(input.mouse) {
        view.safe = None;
        return;
    }
    view.tooltip = None;
    view.tooltip_icons = TooltipIcons::None;
    view.zoom = None;
    panel(r);
    title(
        &format!(
            "{} Safe · {}/{} · oldest to newest",
            if player == game.human {
                "Your"
            } else {
                "Opponent's"
            },
            cards.len(),
            game.view.players[player].safe_limit
        ),
        r.x + 12.,
        r.y + 23.,
        13.,
        pal().accent,
    );
    if cards.is_empty() {
        label("No secrets", r.x + 12., r.y + 66., 16., pal().muted);
    }
    let mut picked = None;
    for (i, card) in cards.iter().enumerate() {
        let step = ((r.w - 24.) / cards.len() as f32).min(118.);
        let w = step - 10.;
        let tile = Rect::new(r.x + 12. + i as f32 * step, r.y + 34., w, w * 77. / 108.);
        let legal = card.legal && game.human_turn();
        let hover = tile.contains(input.mouse);
        if game.tracking
            && let Some(id) = card.known
        {
            let s = tile.w / CARD_W;
            rrect(
                Rect::new(tile.x + 2., tile.y + 4., tile.w, tile.h),
                7. * s,
                pal().card_shadow,
            );
            if legal {
                glow(tile);
            }
            art.draw(id, tile);
            if legal && hover {
                draw_rectangle_lines(
                    tile.x - 3.,
                    tile.y - 3.,
                    tile.w + 6.,
                    tile.h + 6.,
                    10.,
                    pal().accent,
                );
                draw_rectangle(tile.x, tile.y, tile.w, tile.h, Color::new(1., 1., 1., 0.12));
            } else if legal {
                draw_rectangle_lines(
                    tile.x - 3.,
                    tile.y - 3.,
                    tile.w + 6.,
                    tile.h + 6.,
                    6.,
                    pal().you,
                );
            }
            centered(
                &format!("#{}", i + 1),
                tile.center().x,
                tile.bottom() + 17.,
                12.,
                pal().muted,
                false,
            );
            if hover {
                if legal {
                    gfx::cursor(CursorIcon::PointingHand);
                }
                if input.right_click || (input.touch && !legal && input.click) {
                    view.pinned = Some(PinnedCard::new(id, input.touch));
                } else if !input.touch {
                    view.zoom = Some(id);
                }
                if legal && input.click {
                    picked = Some(i);
                }
            }
        } else {
            card_back(art, card.set, card.age, tile, legal);
            centered(
                &format!(
                    "#{}{}",
                    i + 1,
                    if card.known.is_some() {
                        " · known"
                    } else {
                        ""
                    }
                ),
                tile.center().x,
                tile.bottom() + 17.,
                12.,
                pal().muted,
                false,
            );
            if hover {
                if legal {
                    gfx::cursor(CursorIcon::PointingHand);
                }
                view.tooltip =
                    Some(card.known.map(face_line).unwrap_or_else(|| {
                        "Unknown secret; its front cannot be inspected.".into()
                    }));
                if legal && input.click {
                    picked = Some(i);
                }
            }
        }
    }
    label(
        "Click a glowing secret to select it.",
        r.x + 12.,
        r.bottom() - 8.,
        11.,
        pal().muted,
    );
    if let Some(position) = picked {
        game.choose_secret(player, position);
        view.safe = None;
        view.safe_pinned = false;
        view.choices_page = 0;
    }
}

/// Card-back colours by set, as printed: Base tan, Echoes blue, Figures
/// green, Cities red, Artifacts purple, Unseen gray.
fn set_color(set: Set) -> Color {
    pal().set(set).back
}

/// The age, name and emblem printed on a back of the set.
fn set_on_back(set: Set) -> Color {
    pal().set(set).on_back
}

/// The same hues, readable for numbers on the panels.
fn set_ink(set: Set) -> Color {
    pal().set(set).ink
}

/// The set whose supply a special achievement comes from.
fn special_set(sp: Special) -> Set {
    if Special::ECHOES.contains(&sp) {
        Set::Echoes
    } else if Special::CITIES.contains(&sp) {
        Set::Cities
    } else if Special::UNSEEN.contains(&sp) {
        Set::Unseen
    } else {
        Set::Base
    }
}

/// Each expansion's emblem; Base cards carry the Inari mark instead.
fn set_glyph(set: Set) -> Option<Glyph> {
    match set {
        Set::Base => None,
        Set::Echoes => Some(Glyph::Echoes),
        Set::Cities => Some(Glyph::Cities),
        Set::Unseen => Some(Glyph::Unseen),
        Set::Artifacts => Some(Glyph::Artifacts),
        Set::Figures => Some(Glyph::Figures),
    }
}

/// How a special achievement is won, in the words of its card.
fn special_summary(sp: Special) -> String {
    const END: &str = "Claim at the end of any action if you have";
    const NOW: &str = "Claim immediately when you";
    let (when, how, via): (&str, &str, Option<(&str, u8)>) = match sp {
        Special::Monument => (
            END,
            "at least four top cards with a demand effect",
            Some(("Masonry", 1)),
        ),
        Special::Empire => (
            END,
            "at least three of each of the six standard icons (Authority, Concept, Health, Prosperity, Industry, Efficiency) on your board",
            Some(("Construction", 2)),
        ),
        Special::World => (
            END,
            "at least twelve Efficiency icons on your board",
            Some(("Translation", 3)),
        ),
        Special::Wonder => (
            END,
            "five colors splayed, each right, up or aslant",
            Some(("Invention", 4)),
        ),
        Special::Universe => (
            END,
            "five top cards, each of value 8 or higher",
            Some(("Astronomy", 5)),
        ),
        Special::Supremacy => (
            END,
            "at least three icons of one type in each of four different colors (the same type in every color)",
            Some(("Novel", 3)),
        ),
        Special::Destiny => (END, "five cards in your forecast", Some(("Barometer", 4))),
        Special::Wealth => (
            END,
            "at least eight bonuses on your board",
            Some(("Palampore", 5)),
        ),
        Special::Heritage => (
            END,
            "at least eight visible hexes in one color",
            Some(("Loom", 6)),
        ),
        Special::History => (
            END,
            "a color with at least four visible echo effects",
            Some(("Photography", 7)),
        ),
        Special::Tradition => (
            NOW,
            "meld a City with a left arrow onto a color already splayed left",
            None,
        ),
        Special::Repute => (
            NOW,
            "meld a City with a right arrow onto a color already splayed right",
            None,
        ),
        Special::Fame => (
            NOW,
            "meld a City with an up arrow onto a color already splayed up",
            None,
        ),
        Special::Glory => (NOW, "junk a City with a flag from your hand", None),
        Special::Victory => (NOW, "junk a City with a fountain from your hand", None),
        Special::Confidence => (
            END,
            "a top card of value 5 or higher and four or more secrets",
            Some(("Assassination", 1)),
        ),
        Special::Zen => (
            END,
            "a top card of value 6 or higher and no top card of odd value",
            Some(("Meteorology", 2)),
        ),
        Special::Anonymity => (
            END,
            "a top card of value 7 or higher and no standard achievements",
            Some(("Masquerade", 3)),
        ),
        Special::Folklore => (
            END,
            "a top card of value 8 or higher and no Industry icons on your board",
            Some(("April Fool's Day", 4)),
        ),
        Special::Mystery => (
            END,
            "a top card of value 9 or higher and fewer than five colors on your board",
            Some(("Secret History", 5)),
        ),
    };
    let mut text = format!("{}\n{when} {how}.", title_case(sp.name()));
    if let Some((card, age)) = via {
        text.push_str(&format!("\nAlso claimable via {card} (age {age})."));
    }
    text
}

// The same check and contrasting colours link a hint to its card.
const HINT_FILL: Color = Color::new(0.24, 0.96, 0.73, 1.);
const HINT_INK: Color = Color::new(0.02, 0.15, 0.14, 1.);

fn hint_badge(at: Vec2, radius: f32) {
    draw_circle(at.x, at.y, radius, HINT_INK);
    let point = |x, y| at + vec2(x, y) * radius;
    let (a, b, c) = (point(-0.51, 0.), point(-0.13, 0.38), point(0.56, -0.37));
    draw_line(a.x, a.y, b.x, b.y, radius * 0.25, HINT_FILL);
    draw_line(b.x, b.y, c.x, c.y, radius * 0.25, HINT_FILL);
}

/// Outline playable cards and mark the suggested one. A right click
/// opens the card full size.
fn table_card(input: &Input, art: &Art, view: &mut View, id: FaceId, r: Rect, legal: bool) {
    let hover = r.contains(input.mouse);
    let s = r.w / CARD_W;
    rrect(
        Rect::new(r.x + 2., r.y + 4., r.w, r.h),
        7. * s,
        pal().card_shadow,
    );
    if legal {
        glow(r);
    }
    art.draw(id, r);
    if legal && view.suggested_card == Some(id) {
        draw_rectangle_lines(r.x - 3., r.y - 3., r.w + 6., r.h + 6., 12., HINT_INK);
        draw_rectangle_lines(r.x - 2., r.y - 2., r.w + 4., r.h + 4., 8., HINT_FILL);
        let radius = (r.w * 0.11).clamp(8., 16.);
        let at = vec2(r.right() - radius, r.center().y);
        draw_circle(at.x, at.y, radius + 2., HINT_FILL);
        hint_badge(at, radius);
    } else if legal && (view.highlight == Some(id) || view.card_options == Some(id) || hover) {
        draw_rectangle_lines(r.x - 3., r.y - 3., r.w + 6., r.h + 6., 10., pal().accent);
    } else if legal {
        draw_rectangle_lines(r.x - 3., r.y - 3., r.w + 6., r.h + 6., 6., pal().you);
    }
    if hover && (input.right_click || (input.touch && !legal && input.click)) {
        view.pinned = Some(PinnedCard::new(id, input.touch));
    }
    if hover && legal {
        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(1., 1., 1., 0.12));
        if input.click {
            view.clicked_card = Some(id);
        }
    }
}

/// Buried cards peek out on the side their splay reveals.
fn peeks(st: &StackView, r: Rect, color: CardColor) {
    let (dx, dy, most) = match st.splay {
        Splay::Right => (-5., 0., 3),
        Splay::Left => (5., 0., 3),
        Splay::Up => (0., 4., 3),
        Splay::Aslant => (-4., 3., 3),
        Splay::None => (2., 2., 2),
    };
    let layers = st.cards.len().saturating_sub(1).min(most);
    for k in (1..=layers).rev() {
        let peek = Rect::new(r.x + dx * k as f32, r.y + dy * k as f32, r.w, r.h);
        boxed(
            peek,
            7. * r.w / CARD_W,
            mix(tint(color), BLACK, 0.12 + 0.07 * k as f32),
            pal().peek_edge,
        );
    }
}

/// A rimmed dark tile holding a pale glyph.
fn glyph_tile(art: &Art, g: Glyph, x: f32, y: f32, s: f32) {
    let e = &pal().enamel;
    boxed(
        Rect::new(x, y, s, s),
        s * 0.2,
        rgba(e.disc),
        rgba(e.disc_rim),
    );
    art.glyph(g, x + s * 0.16, y + s * 0.16, s * 0.68, rgba(e.disc_ink));
}

#[derive(Clone, Default)]
enum TooltipIcons {
    #[default]
    None,
    Score(Vec<u8>),
    Splay(Vec<(BuriedIcon, usize)>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BuriedIcon {
    Standard(Icon),
    Bonus(u8),
    Echo,
    City(CityIcon),
    Image,
}

impl BuriedIcon {
    fn draw(self, art: &Art, x: f32, y: f32, size: f32) {
        match self {
            Self::Standard(Icon::Food) => art.tile(Key::Food, x, y, size),
            Self::Standard(icon) => art.icon(icon, x, y, size),
            Self::Bonus(value) => {
                art.tile(Key::Bonus, x, y, size);
                centered_title(
                    &value.to_string(),
                    x + size * 0.5,
                    y + size * 0.72,
                    size * 0.46,
                    rgba(pal().enamel.disc_ink),
                );
            }
            Self::Echo => art.tile(Key::Echo, x, y, size),
            Self::City(city) => {
                let index = CityIcon::ALL.iter().position(|&c| c == city).unwrap();
                art.sprite(
                    Key::City(index as u8, phys(size)),
                    Rect::new(x, y, size, size),
                );
            }
            Self::Image => art.tile(Key::Hex, x, y, size),
        }
    }
}

/// Keep the visible slots of buried cards only. A City's search mark
/// shares a slot with a standard icon, so count both.
fn buried_icons(st: &StackView) -> Vec<(BuriedIcon, usize)> {
    let mut grouped: Vec<(BuriedIcon, usize)> = Vec::new();
    let mut add = |icon| {
        if let Some((_, count)) = grouped.iter_mut().find(|(kind, _)| *kind == icon) {
            *count += 1;
        } else {
            grouped.push((icon, 1));
        }
    };
    for (depth, &id) in st
        .cards
        .iter()
        .take(st.cards.len().saturating_sub(1))
        .enumerate()
    {
        let c = face(id);
        for slot in (0..c.icons.len()).filter(|&slot| st.slot_visible(depth, slot)) {
            if let Some(city) = c.city_icons[slot] {
                add(BuriedIcon::City(city));
            }
            if c.food_slots.contains(&slot) {
                add(BuriedIcon::Standard(Icon::Food));
            } else if let Some(icon) = c.icons[slot] {
                add(BuriedIcon::Standard(icon));
            } else if let Some(bonus) = c.bonuses[slot] {
                add(BuriedIcon::Bonus(bonus));
            } else if c.echo_slots.contains(&slot) {
                add(BuriedIcon::Echo);
            } else if slot == c.image_slot {
                add(BuriedIcon::Image);
            }
        }
    }
    grouped.sort_by_key(|&(icon, _)| match icon {
        BuriedIcon::Standard(icon) => (0, icon as u8),
        BuriedIcon::Bonus(value) => (1, value),
        BuriedIcon::Echo => (2, 0),
        BuriedIcon::City(_) => (3, 0),
        BuriedIcon::Image => (4, 0),
    });
    grouped
}

fn splay_button(card: Rect, layout: &Layout) -> Rect {
    if layout.side_badges {
        Rect::new(card.right() + 5., card.y + 2., 28., 28.)
    } else if layout.mobile() {
        Rect::new(card.x, card.bottom() + 1., 42., 22.)
    } else {
        Rect::new(card.x + 2., card.bottom() + STRIP_GAP, 26., 18.)
    }
}

/// Allow a little finger overlap with the card without playing it. Keep
/// the extra space clear of the next row and the stack size button.
fn splay_hit(card: Rect, layout: &Layout, input: &Input) -> bool {
    let button = splay_button(card, layout);
    let target = if layout.side_badges {
        Rect::new(card.right() + 1., card.y, 36., 40.)
    } else if layout.mobile() {
        let above = if input.touch { 8. } else { 0. };
        Rect::new(
            card.x - 4.,
            card.bottom() - above,
            button.w + 8.,
            23. + above,
        )
    } else {
        Rect::new(button.x - 4., button.y - 4., button.w + 8., button.h + 4.)
    };
    target.contains(input.mouse)
}

/// Splay direction, what the buried cards add, and the stack size, which
/// opens the whole stack. Returns true when the size is clicked.
fn buried_strip(
    art: &Art,
    st: &StackView,
    card: Rect,
    input: &Input,
    view: &mut View,
    layout: &Layout,
) -> bool {
    let compact = layout.mobile();
    let side = layout.side_badges;
    let (x, y) = if side {
        (card.right() + 7., card.y + 4.)
    } else {
        (
            card.x + 2.,
            card.bottom() + if compact { 2. } else { STRIP_GAP },
        )
    };
    if st.cards.len() < 2 && st.splay == Splay::None {
        return false;
    }
    let n = st.cards.len();
    let text = if side {
        n.to_string()
    } else {
        format!("{n} card{}", if n == 1 { "" } else { "s" })
    };
    let size = if side {
        18.
    } else if compact {
        15.
    } else {
        12.5
    };
    let pill = if side {
        Rect::new(x - 2., card.bottom() - 32., 28., 28.)
    } else {
        let w = measure(&text, size, true) + 16.;
        Rect::new(card.right() - w, y, w, 18.)
    };
    if let Some(glyph) = splay_glyph(st.splay) {
        let button = splay_button(card, layout);
        let inline = !side
            && Rect::new(button.right(), y, pill.x - button.right(), 18.).contains(input.mouse);
        let hover = (inline || splay_hit(card, layout, input)) && !pill.contains(input.mouse);
        if hover {
            gfx::cursor(CursorIcon::PointingHand);
        }
        boxed(
            button,
            5.,
            if hover { pal().hover } else { pal().strip },
            pal().accent,
        );
        let glyph_size = button.h - 2.;
        art.glyph(
            glyph,
            button.center().x - glyph_size / 2.,
            button.y + 1.,
            glyph_size,
            pal().accent,
        );
        let clicked = hover && (input.click || input.right_click);
        let icons = if !compact || clicked {
            buried_icons(st)
        } else {
            Vec::new()
        };
        if !compact {
            let mut cx = button.right() + 5.;
            for &(icon, count) in &icons {
                let multiplier = if count > 1 {
                    format!("×{count}")
                } else {
                    String::new()
                };
                let width = 18. + measure(&multiplier, 13., true);
                if cx + width > pill.x - 3. {
                    break;
                }
                icon.draw(art, cx, y + 1., 16.);
                draw_str(&multiplier, cx + 18., y + 14., 13., pal().ink, true);
                cx += width + 5.;
            }
        }
        if clicked {
            let text = if icons.is_empty() { "—" } else { "" };
            view.pinned_tooltip = Some((text.into(), TooltipIcons::Splay(icons), button.center()));
        } else if hover && !compact && !input.touch {
            if icons.is_empty() {
                view.tooltip = Some(format!(
                    "Splayed {}: buried cards add nothing",
                    st.splay.name().to_lowercase()
                ));
            } else {
                view.tooltip = Some(String::new());
                view.tooltip_icons = TooltipIcons::Splay(icons);
            }
        }
    }
    let hover = pill.contains(input.mouse);
    boxed(
        pill,
        9.,
        if hover { pal().hover } else { pal().strip },
        if hover { pal().accent } else { pal().line },
    );
    centered(
        &text,
        pill.center().x,
        pill.center().y + size * 0.34,
        size,
        pal().ink,
        true,
    );
    if hover {
        view.tooltip = Some(format!("Show all {n} cards in this stack"));
    }
    hover && input.click
}

fn board(
    game: &Game,
    player: usize,
    y: f32,
    input: &Input,
    art: &Art,
    view: &mut View,
    layout: &Layout,
) {
    let p = &game.view.players[player];
    for (i, color) in COLORS.into_iter().enumerate() {
        let r = layout.board_rect(game.view.artifacts, i, y);
        let st = &p.stacks[i];
        if let Some(top) = st.top() {
            peeks(st, r, color);
            let card_input = if st.splay != Splay::None && splay_hit(r, layout, input) {
                &Input::blocked()
            } else {
                input
            };
            table_card(card_input, art, view, top, r, legal_card(game, top));
        } else {
            boxed(
                r,
                7.,
                mix(band(color), pal().table, 0.85),
                mix(band(color), pal().table, 0.45),
            );
        }
        if buried_strip(art, st, r, input, view, layout) {
            view.popup = Some(Popup::Stack(player, color));
        }
    }
    if game.view.artifacts {
        display_slot(
            game,
            player,
            layout.board_rect(true, 5, y),
            layout,
            input,
            art,
            view,
        );
    }
}

/// The artifact on display. Museums live in the player summaries.
fn display_slot(
    game: &Game,
    player: usize,
    r: Rect,
    layout: &Layout,
    input: &Input,
    art: &Art,
    view: &mut View,
) {
    let p = &game.view.players[player];
    if let Some(id) = p.display {
        table_card(input, art, view, id, r, legal_card(game, id));
        if layout.side_badges {
            art.glyph(Glyph::Artifacts, r.right() + 7., r.y + 4., 24., pal().ink);
            return;
        }
        let gap = if layout.mobile() { 2. } else { STRIP_GAP };
        art.glyph(
            Glyph::Artifacts,
            r.x + 2.,
            r.bottom() + gap + 1.,
            16.,
            pal().ink,
        );
        label(
            if r.w < 80. { "Display" } else { "On display" },
            r.x + 22.,
            r.bottom() + gap + 14.,
            12.5,
            pal().ink,
        );
        return;
    }
    let edge = Color {
        a: 0.45,
        ..pal().accent
    };
    let dash = |a: Vec2, b: Vec2| {
        let len = (b - a).length();
        let steps = (len / 10.) as usize;
        for k in 0..steps {
            let t0 = k as f32 / steps as f32;
            let t1 = t0 + 0.55 / steps as f32;
            let (p, q) = (a + (b - a) * t0, a + (b - a) * t1);
            draw_line(p.x, p.y, q.x, q.y, 1.5, edge);
        }
    };
    let (tl, tr) = (vec2(r.x, r.y), vec2(r.right(), r.y));
    let (bl, br) = (vec2(r.x, r.bottom()), vec2(r.right(), r.bottom()));
    dash(tl, tr);
    dash(tr, br);
    dash(br, bl);
    dash(bl, tl);
    art.glyph(
        Glyph::Artifacts,
        r.center().x - 13.,
        r.center().y - 28.,
        26.,
        Color {
            a: 0.4,
            ..pal().ink
        },
    );
    centered_title(
        "Display",
        r.center().x,
        r.center().y + 18.,
        14.,
        pal().label,
    );
    if r.contains(input.mouse) {
        view.tooltip = Some("No artifact on display".into());
    }
}

/// Name, then one cell per zone: achievements, score, hand, forecast, Safe,
/// Museums, as counts with their limits. Hovering a cell names
/// the contents; clicking opens them.
fn player_box(game: &Game, player: usize, r: Rect, input: &Input, art: &Art, view: &mut View) {
    let v = &game.view;
    let active = v.over.is_none() && v.current_player == player;
    panel(r);
    if active {
        draw_rectangle_lines(r.x - 1., r.y - 1., r.w + 2., r.h + 2., 2., pal().glow);
    }
    let color = if player == game.human {
        pal().you
    } else {
        pal().rival
    };
    let who = name(player, game.human, game.two_player);
    title(who, r.x + 12., r.y + 25., 18., color);
    label(
        &format!("Player {}", player + 1),
        r.x + 20. + measure_face(who, 18., Face::Title),
        r.y + 24.,
        13.,
        pal().muted,
    );
    if active {
        let status = if player == game.human {
            "your move"
        } else if game.thinking() {
            "thinking..."
        } else {
            "to move"
        };
        let w = measure_face(status, 10.5, Face::Title) + 18.;
        let pill = Rect::new(r.right() - w - 10., r.y + 9., w, 19.);
        rrect(pill, 9., pal().primary.fill);
        centered_title(
            status,
            pill.center().x,
            pill.y + 13.5,
            10.5,
            pal().primary.ink,
        );
    }
    let zones = Zone::shown(game, player);
    let cell_w = (r.w - 16.) / zones.len() as f32;
    for (i, &zone) in zones.iter().enumerate() {
        let cell = Rect::new(r.x + 8. + i as f32 * cell_w, r.y + 36., cell_w - 4., 54.);
        art.glyph(
            zone.glyph(),
            cell.center().x - 9.,
            cell.y + 5.,
            18.,
            pal().accent,
        );
        let (count, limit) = zone.numbers(game, player);
        let ink = if count == "0" { pal().dim } else { pal().ink };
        let baseline = cell.y + 45.;
        match limit {
            None => centered_title(&count, cell.center().x, baseline, 18., ink),
            Some(small) => {
                let cw = measure_face(&count, 18., Face::Title);
                let sw = measure_face(&small, 12., Face::Title);
                let x = cell.center().x - (cw + sw) / 2.;
                title(&count, x, baseline, 18., ink);
                title(&small, x + cw, baseline, 12., pal().muted);
            }
        }
        zone_interaction(zone, game, player, cell, input, view);
    }
}

fn zone_interaction(
    zone: Zone,
    game: &Game,
    player: usize,
    cell: Rect,
    input: &Input,
    view: &mut View,
) {
    let hover = cell.contains(input.mouse);
    if hover {
        draw_rectangle_lines(cell.x, cell.y, cell.w, cell.h, 1., pal().line);
    }
    if view
        .suggested_card
        .is_some_and(|card| zone.has_hint(game, player, card))
    {
        draw_rectangle_lines(
            cell.x - 1.,
            cell.y - 1.,
            cell.w + 2.,
            cell.h + 2.,
            6.,
            HINT_INK,
        );
        draw_rectangle_lines(cell.x, cell.y, cell.w, cell.h, 4., HINT_FILL);
    } else if zone.has_legal(game, player) {
        draw_rectangle_lines(cell.x, cell.y, cell.w, cell.h, 2., pal().glow);
    }
    if !hover {
        return;
    }
    if zone == Zone::Safe {
        if input.touch {
            if input.click {
                view.safe = Some((player, cell));
                view.safe_pinned = true;
            }
        } else {
            view.safe = Some((player, cell));
            view.safe_pinned = false;
        }
        return;
    }
    let popup = zone.popup(player);
    view.tooltip = Some(format!(
        "{}{}",
        zone_tip(zone, game, player),
        if popup.is_some() {
            "\nClick to view"
        } else {
            ""
        }
    ));
    if zone == Zone::Score {
        view.tooltip_icons = TooltipIcons::Score(game.view.players[player].bonuses.clone());
    }
    if input.click && popup.is_some() {
        view.popup = popup;
    }
}

fn deck_target(
    game: &Game,
    input: &Input,
    view: &mut View,
    set: Set,
    age: u8,
    n: usize,
    hit: Rect,
) {
    if hit.contains(input.mouse) {
        draw_rectangle_lines(hit.x, hit.y, hit.w, hit.h, 1., pal().glow);
        view.tooltip = Some(format!(
            "{} {age} deck: {n} card{} left\n{}",
            set.name(),
            if n == 1 { "" } else { "s" },
            if game.tracking {
                "Click for tracking and card reference"
            } else {
                "Click for card reference"
            },
        ));
        if input.click {
            view.popup = Some(Popup::Deck(set, age));
        }
    }
}

fn achievement_chip(
    game: &Game,
    input: &Input,
    view: &mut View,
    claimable: Claimable,
    tile: Rect,
    pitch: f32,
) {
    let (age, set) = (claimable.age, claimable.set);
    let option = claimable.option.filter(|_| game.human_turn());
    let legal = option.is_some();
    if legal {
        glow(tile);
    }
    if let Some(index) = option
        && game.hint == Hint::Ready(index)
    {
        boxed(tile, 3., HINT_FILL, HINT_INK);
        centered_title(
            &age.to_string(),
            tile.center().x,
            tile.y + tile.h * 0.73,
            tile.h * 0.6,
            HINT_INK,
        );
    } else {
        back_chip(set, age, tile, false);
        if legal {
            draw_rectangle_lines(tile.x, tile.y, tile.w, tile.h, 5., pal().you);
        }
    }
    if Rect::new(tile.x, tile.y, pitch, tile.h).contains(input.mouse) {
        view.tooltip = Some(format!(
            "{} {age} achievement{}",
            set.name(),
            if legal {
                " · click to achieve"
            } else {
                " available\nClick to see available achievements"
            }
        ));
        gfx::cursor(CursorIcon::PointingHand);
        if legal {
            if input.click {
                view.clicked_achievement = option;
            } else if input.right_click {
                view.popup = Some(Popup::AvailableAchievements);
            }
        } else if input.click {
            view.popup = Some(Popup::AvailableAchievements);
        }
    }
}

/// Decks, achievements, Museums, junk, Decrees and specials between the
/// summaries. With every expansion the rows are full: labels give way to set
/// emblems, then the achievements close up, before anything leaves the panel.
fn supply(game: &Game, r: Rect, input: &Input, art: &Art, view: &mut View) {
    /// Expansion counts per row under each Base count, and in the legend.
    const GRID: usize = 3;
    /// Room for a set emblem standing in for a label.
    const EMBLEM: f32 = 15.;
    let supply = &game.view.supply;
    panel(r);
    let x0 = r.x + 78.;
    let right = r.right() - 8.;
    // Base first; a view without decks draws empty counts rather than failing.
    let empty = DeckRow {
        set: Set::Base,
        counts: [0; 12],
    };
    let (base_row, rest) = supply.decks.split_first().unwrap_or((&empty, &[]));
    // Expansion order: Echoes, Figures, Cities, Artifacts, Unseen.
    let mut expansions: Vec<(Set, &[usize; 12])> =
        rest.iter().map(|row| (row.set, &row.counts)).collect();
    expansions.sort_by_key(|&(set, _)| {
        [
            Set::Echoes,
            Set::Figures,
            Set::Cities,
            Set::Artifacts,
            Set::Unseen,
        ]
        .iter()
        .position(|&s| s == set)
    });
    let rows = expansions.len().div_ceil(GRID);
    // Decks by value: the Base back and count, then the enabled expansions'
    // counts in their set inks, in the grid the legend under the label
    // shows. Clicking a count lists every card of that deck for reference.
    caps("Decks", r.x + 12., r.y + 24., 10.5);
    for (k, (set, _)) in expansions.iter().enumerate() {
        if let Some(g) = set_glyph(*set) {
            art.glyph(
                g,
                r.x + 12. + (k % GRID) as f32 * 14.,
                r.y + 29. + (k / GRID) as f32 * 10.,
                10.,
                set_ink(*set),
            );
        }
    }
    // The Age 0 deck appears only once Age 0 is in play.
    let first = usize::from(!game.view.age_zero);
    let step = (right - x0) / (12 - first) as f32;
    let cell = ((step - 2.) / GRID as f32).min(20.);
    for age in first..=11usize {
        let x = x0 + (age - first) as f32 * step;
        let (chip, size, baseline) = if expansions.is_empty() {
            (Rect::new(x, r.y + 9., 19., 26.), 17., r.y + 28.)
        } else {
            (Rect::new(x, r.y + 6., 16., 21.), 14., r.y + 22.)
        };
        back_chip(Set::Base, age as u8, chip, false);
        let base = base_row.counts[age];
        let base_text = base.to_string();
        title(
            &base_text,
            chip.right() + 4.,
            baseline,
            size,
            if base == 0 { pal().muted } else { pal().ink },
        );
        let mut targets = vec![(
            Set::Base,
            base,
            Rect::new(
                x - 1.,
                chip.y - 1.,
                chip.w + 6. + measure_face(&base_text, size, Face::Title),
                chip.h + 2.,
            ),
        )];
        for (k, (set, counts)) in expansions.iter().enumerate() {
            let n = counts[age];
            let (nx, ny) = (
                x + (k % GRID) as f32 * cell,
                r.y + 37. + (k / GRID) as f32 * 10.,
            );
            draw_str(
                &n.to_string(),
                nx,
                ny,
                10.5,
                if n == 0 { pal().muted } else { set_ink(*set) },
                true,
            );
            targets.push((*set, n, Rect::new(nx - 2., ny - 9., cell, 10.)));
        }
        for (set, n, hit) in targets {
            deck_target(game, input, view, set, age as u8, n, hit);
        }
    }

    // Available standard achievements (including any that effects added),
    // Museums, the junk and the Decrees share one row.
    let y = r.y + if rows < 2 { 44. } else { 51. };
    caps("Achieve", r.x + 12., y + 15., 10.5);
    let available = &supply.achievements;
    let achieve_hit = Rect::new(r.x + 8., y, x0 - r.x - 12., 21.);
    if achieve_hit.contains(input.mouse) {
        draw_rectangle_lines(
            achieve_hit.x,
            achieve_hit.y,
            achieve_hit.w,
            achieve_hit.h,
            1.,
            pal().glow,
        );
        gfx::cursor(CursorIcon::PointingHand);
        let plural = if available.len() == 1 { "" } else { "s" };
        view.tooltip = Some(format!(
            "Available achievements: {} card{plural}\nClick to see available achievements",
            available.len()
        ));
        if input.click {
            view.popup = Some(Popup::AvailableAchievements);
        }
    }
    let junked = &supply.junk;
    // Special achievements are cards, so the junk's count includes them.
    let junk_count = junked.len() + supply.junk_specials.len();
    let junk_text = junk_count.to_string();
    let none = "none available";
    let none_w = measure(none, 13., false);
    let label_w = |text: &str| measure_face(text, 10.5, Face::Title) + 8.;
    let decree_chips: Vec<(String, f32)> = supply
        .decrees
        .iter()
        .map(|(decree, _)| {
            let short: String = decree.chars().take(3).collect();
            let w = measure_face(&short, 10., Face::Title) + 12.;
            (short, w)
        })
        .collect();
    let decrees_w = if decree_chips.is_empty() {
        none_w
    } else {
        decree_chips.iter().map(|(_, w)| w + 3.).sum()
    };
    let after = |labels: bool| {
        let head = |text: &str| if labels { label_w(text) } else { EMBLEM };
        let museums = if game.view.artifacts {
            12. + head("Museums") + supply.museums_available as f32 * 23.
        } else {
            0.
        };
        let decrees = if game.view.figures {
            12. + head("Decrees") + decrees_w
        } else {
            0.
        };
        let junk = 12. + label_w("Junk") - 2. + 19. + measure_face(&junk_text, 14., Face::Title);
        museums + junk + decrees
    };
    let room = right - x0;
    let wanted = available.len() as f32 * 20.;
    let labels = available.is_empty() || wanted + after(true) <= room;
    let pitch = if available.is_empty() {
        20.
    } else {
        ((room - after(labels)) / available.len() as f32).clamp(10., 20.)
    };
    let mut x = x0;
    for claimable in available {
        achievement_chip(
            game,
            input,
            view,
            *claimable,
            Rect::new(x, y, 16., 21.),
            pitch,
        );
        x += pitch;
    }
    if available.is_empty() {
        label(none, x, y + 15., 13., pal().muted);
        x += none_w;
    } else {
        // The last chip is drawn whole.
        x += 16. - pitch.min(16.) + 4.;
    }
    // A row label, or the emblem of the set that brings the group.
    let head = |text: &str, set: Set, x: &mut f32| {
        if labels {
            caps(text, *x, y + 15., 10.5);
            *x += label_w(text);
        } else {
            if let Some(g) = set_glyph(set) {
                art.glyph(g, *x, y + 5., 11., set_ink(set));
            }
            *x += EMBLEM;
        }
    };
    if game.view.artifacts {
        x += 8.;
        head("Museums", Set::Artifacts, &mut x);
        let start = x;
        for _ in 0..supply.museums_available {
            glyph_tile(art, Glyph::Museum, x, y, 20.);
            x += 23.;
        }
        if Rect::new(start, y, (x - start).max(20.), 21.).contains(input.mouse) {
            view.tooltip = Some(format!(
                "{} Museum{} available",
                supply.museums_available,
                if supply.museums_available == 1 {
                    ""
                } else {
                    "s"
                }
            ));
        }
    }
    x += 12.;
    caps("Junk", x, y + 15., 10.5);
    x += label_w("Junk") - 2.;
    art.glyph(Glyph::Junk, x, y + 2., 16., pal().accent);
    title(&junk_text, x + 19., y + 15., 14., pal().ink);
    let hit = Rect::new(x - 40., y, 80., 21.);
    if hit.contains(input.mouse) {
        draw_rectangle_lines(hit.x, hit.y, hit.w, hit.h, 1., pal().glow);
        gfx::cursor(CursorIcon::PointingHand);
        let specials = supply
            .junk_specials
            .iter()
            .map(|&sp| title_case(sp.name()))
            .collect::<Vec<_>>();
        let plural = if junk_count == 1 { "" } else { "s" };
        view.tooltip = Some(format!(
            "Junk: {junk_count} card{plural}\n{}: {}\nSpecial achievements: {}\nClick to see the junk",
            if supply.junk_visible {
                "Cards"
            } else {
                "Backs"
            },
            if supply.junk_visible {
                names(junked)
            } else {
                backs(junked)
            },
            if specials.is_empty() {
                "none".into()
            } else {
                specials.join(", ")
            }
        ));
        if input.click {
            view.popup = Some(Popup::Junk);
        }
    }
    x += 19. + measure_face(&junk_text, 14., Face::Title);
    // Decrees are achievements too: the ones still available to issue.
    if game.view.figures {
        x += 12.;
        head("Decrees", Set::Figures, &mut x);
        for ((decree, color), (short, w)) in supply.decrees.iter().zip(&decree_chips) {
            // A Decree's box carries the tint of the Figures that issue it.
            let chip = Rect::new(x, y + 1., *w, 19.);
            let [_, band, _, tint] = pal().card(*color);
            boxed(chip, 3., tint, band);
            centered_title(short, chip.center().x, y + 15., 10., pal().card_ink);
            if chip.contains(input.mouse) {
                view.tooltip = Some(format!(
                    "{decree} Decree, available\n{}",
                    decree_text(decree)
                ));
            }
            x += w + 3.;
        }
        if supply.decrees.is_empty() {
            label(none, x, y + 15., 13., pal().muted);
        }
    }

    // Available special achievements, one group per set; claimed ones leave
    // the supply. Several groups abbreviate, and each expansion's group
    // carries its emblem and set colour.
    let y = y + 26.;
    caps("Specials", r.x + 12., y + 13., 10.5);
    let groups = &supply.specials;
    let compact = groups.len() > 1;
    let mut x = x0;
    for group in groups {
        let set = group.first().map_or(Set::Base, |&sp| special_set(sp));
        let edge = if set == Set::Base {
            pal().line
        } else {
            set_ink(set)
        };
        if compact && let Some(g) = set_glyph(set) {
            art.glyph(g, x, y + 3., 12., set_ink(set));
            x += EMBLEM;
        }
        for &sp in group {
            let name = title_case(sp.name());
            let short: String = if compact {
                name.chars().take(3).collect()
            } else {
                name.clone()
            };
            let w = if compact {
                27.
            } else {
                measure_face(&short, 10.5, Face::Title) + 14.
            };
            let chip = Rect::new(x, y, w, 18.);
            boxed(chip, 3., pal().strip, edge);
            centered_title(&short, chip.center().x, y + 13., 10., pal().chip_ink);
            if chip.contains(input.mouse) {
                view.tooltip = Some(format!("{}\nAvailable.", special_summary(sp)));
            }
            x += w + if compact { 1. } else { 5. };
        }
        x += 8.;
    }
    if groups.is_empty() {
        label(none, x0, y + 13., 13., pal().muted);
    }
}

fn middle(game: &Game, input: &Input, art: &Art, view: &mut View, r: Rect) {
    let box_w = 320.;
    let rival = 1 - game.human;
    player_box(
        game,
        game.human,
        Rect::new(MAIN_X, r.y, box_w, r.h),
        input,
        art,
        view,
    );
    player_box(
        game,
        rival,
        Rect::new(MAIN_X + r.w - box_w, r.y, box_w, r.h),
        input,
        art,
        view,
    );
    supply(
        game,
        Rect::new(MAIN_X + box_w + 8., r.y, r.w - 2. * box_w - 16., r.h),
        input,
        art,
        view,
    );
}

/// The player whose private piles the human sees: themselves, or the
/// opponent whose execution they control.
fn private_owner(game: &Game) -> usize {
    game.view.private_owner
}

/// A player's hand, forecast or score pile, in the view's sorted order.
fn pile_cards(game: &Game, player: usize, pile: Pile) -> Vec<FaceId> {
    let p = &game.view.players[player];
    match pile {
        Pile::Hand => p.hand.clone(),
        Pile::Forecast => p.forecast.clone(),
        Pile::Score => p.score.clone(),
    }
}

/// Scroll a row at a time, keeping the whole hand area available for dragging.
fn hand(
    game: &Game,
    input: &Input,
    art: &Art,
    view: &mut View,
    area: Rect,
    grid: HandGrid,
    focus: bool,
) {
    let player = private_owner(game);
    let cards = &game.view.players[player].hand;
    let HandGrid {
        rows: visible,
        columns: per_row,
        card,
    } = grid;
    let rows = cards.len().div_ceil(per_row);
    let max_scroll = rows.saturating_sub(visible);
    if area.contains(input.mouse) && input.scroll != 0. {
        view.hand_scroll = if input.scroll > 0. {
            view.hand_scroll.saturating_sub(1)
        } else {
            view.hand_scroll + 1
        };
    }
    if focus
        && let Some(id) = view.suggested_card
        && let Some(position) = cards.iter().position(|&card| card == id)
    {
        let row = position / per_row;
        view.hand_scroll = view
            .hand_scroll
            .clamp((row + 1).saturating_sub(visible), row);
    }
    view.hand_scroll = view.hand_scroll.min(max_scroll);
    let height = visible as f32 * (card.y + HAND_GAP) - HAND_GAP;
    let top = area.y + (area.h - height) / 2.;
    // The scrollbar: drag the thumb, or click the track to jump there.
    let track = Rect::new(area.right() - 16., top, 16., height);
    let thumb = track.h * visible as f32 / rows.max(1) as f32;
    let travel = track.h - thumb;
    let thumb_y = |scroll: usize| track.y + travel * scroll as f32 / max_scroll.max(1) as f32;
    if max_scroll > 0 && input.press && track.contains(input.mouse) {
        let grab = input.mouse.y - thumb_y(view.hand_scroll);
        view.hand_drag = Some(if (0. ..=thumb).contains(&grab) {
            grab
        } else {
            thumb / 2.
        });
    }
    if let Some(grab) = view.hand_drag {
        if input.held && max_scroll > 0 {
            let t = ((input.mouse.y - grab - track.y) / travel).clamp(0., 1.);
            view.hand_scroll = (t * max_scroll as f32).round() as usize;
            gfx::claim_touch_drag();
        } else {
            view.hand_drag = None;
        }
    } else if max_scroll > 0
        && let Some((start, delta)) = input.touch_drag
        && area.contains(start)
        && delta.y != 0.
        && (!input.zoomed || delta.y.abs() >= delta.x.abs())
    {
        view.hand_touch_drag -= delta.y;
        let step = 64.;
        let before = view.hand_scroll;
        while view.hand_touch_drag >= step && view.hand_scroll < max_scroll {
            view.hand_scroll += 1;
            view.hand_touch_drag -= step;
        }
        while view.hand_touch_drag <= -step && view.hand_scroll > 0 {
            view.hand_scroll -= 1;
            view.hand_touch_drag += step;
        }
        let can_scroll = (delta.y < 0. && before < max_scroll)
            || (delta.y > 0. && before > 0)
            || view.hand_scroll != before;
        if !input.zoomed || can_scroll {
            gfx::claim_touch_drag();
        }
    } else if input.touch_drag.is_none() {
        view.hand_touch_drag = 0.;
    }
    if cards.is_empty() {
        let slot = Rect::new(area.x, top, card.x, card.y);
        draw_rectangle_lines(slot.x, slot.y, slot.w, slot.h, 1.5, pal().line);
        centered_title(
            "Empty hand",
            slot.center().x,
            slot.center().y + 5.,
            12.,
            pal().label,
        );
        return;
    }
    let first = view.hand_scroll * per_row;
    let step = if visible > 1 && per_row > 1 {
        (area.w - 16. - card.x) / (per_row - 1) as f32
    } else {
        card.x + HAND_GAP
    };
    for (k, &id) in cards.iter().skip(first).take(visible * per_row).enumerate() {
        let r = Rect::new(
            area.x + (k % per_row) as f32 * step,
            top + (k / per_row) as f32 * (card.y + HAND_GAP),
            card.x,
            card.y,
        );
        table_card(input, art, view, id, r, legal_card(game, id));
    }
    let mut notes = Vec::new();
    if player != game.human {
        notes.push("Opponent's hand · you control their turn".to_string());
    }
    if max_scroll > 0 {
        let active = view.hand_drag.is_some() || track.contains(input.mouse);
        let w = if active { 8. } else { 6. };
        let x = track.right() - 4. - w;
        rrect(Rect::new(x, track.y, w, track.h), w / 2., pal().strip);
        rrect(
            Rect::new(x, thumb_y(view.hand_scroll), w, thumb),
            w / 2.,
            pal().accent,
        );
        // Keep card titles clear. Show row numbers while using the scrollbar.
        if active {
            notes.push(format!(
                "Rows {}–{} of {rows}",
                view.hand_scroll + 1,
                view.hand_scroll + visible
            ));
        }
    }
    let mut x = area.right() - 14.;
    for note in notes.iter().rev() {
        let w = measure(note, 12.5, true) + 18.;
        x -= w;
        let pill = Rect::new(x, top + 2., w, 20.);
        boxed(pill, 10., pal().primary.fill, pal().primary.edge);
        centered(
            note,
            pill.center().x,
            pill.y + 14.5,
            12.5,
            pal().primary.ink,
            true,
        );
        x -= 6.;
    }
}

const CHOICE_HEADER_H: f32 = 34.;
const OPTION_H: f32 = 30.;

fn choice_option_rect(panel: Rect, row: usize, x: f32, width: f32) -> Rect {
    Rect::new(
        x,
        panel.y + 1. + CHOICE_HEADER_H + 10. + row as f32 * (OPTION_H + 8.),
        width,
        OPTION_H,
    )
}

fn choice_page_rows(panel: Rect) -> usize {
    if choice_option_rect(panel, 2, panel.x, panel.w).bottom() <= panel.bottom() {
        3
    } else {
        2
    }
}

/// Pagination owns the right end of the header, above every action row.
fn choice_pager_rects(panel: Rect) -> [Rect; 2] {
    [
        Rect::new(panel.right() - 150., panel.y + 3., 36., 30.),
        Rect::new(panel.right() - 68., panel.y + 3., 36., 30.),
    ]
}

/// "All options", left of the pager, while one card's options are shown.
fn all_options_rect(panel: Rect) -> Rect {
    Rect::new(panel.right() - 290., panel.y + 3., 128., 30.)
}

const OPTION_KEYS: [KeyCode; 9] = [
    KeyCode::Num1,
    KeyCode::Num2,
    KeyCode::Num3,
    KeyCode::Num4,
    KeyCode::Num5,
    KeyCode::Num6,
    KeyCode::Num7,
    KeyCode::Num8,
    KeyCode::Num9,
];

impl View {
    /// Use the unblocked input for every panel. A touch selects on release,
    /// so keep the same targets under the finger through the tap frame.
    fn take_hint_focus(&mut self, hint: Hint, input: &Input) -> Option<usize> {
        let Hint::Ready(index) = hint else {
            return None;
        };
        if !self.focus_hint
            || input.press
            || input.held
            || input.click
            || input.right_click
            || input.scroll != 0.
            || gfx::is_multitouch()
            || (input.keys && OPTION_KEYS.into_iter().any(gfx::key_pressed))
        {
            return None;
        }
        self.focus_hint = false;
        self.card_options = None;
        Some(index)
    }
}

fn hint_button(game: &mut Game, view: &mut View, input: &Input, r: Rect, size: f32) {
    let text = match game.hint {
        Hint::Idle => "Hint",
        Hint::Searching => "Searching…",
        Hint::Ready(_) => "Hide hint",
        Hint::Unavailable => "No hint",
    };
    if input.button_sized(text, r, true, Style::Primary, size) {
        if game.hint == Hint::Idle {
            game.request_hint();
            view.focus_hint = true;
        } else {
            game.clear_hint();
            view.focus_hint = false;
        }
    }
}

/// A card can have several actions, e.g. Dogma with or without Auspice.
fn clicked_option(choice: &DecisionView, view: &mut View) -> Option<usize> {
    let id = view.clicked_card.take()?;
    let mut matching = choice
        .options
        .iter()
        .enumerate()
        .filter(|(_, option)| option.card == Some(id));
    let (index, _) = matching.next()?;
    if matching.next().is_none() {
        return Some(index);
    }
    view.card_options = Some(id);
    view.choices_page = 0;
    None
}

fn play_option(game: &mut Game, view: &mut View, index: usize) {
    game.choose_option(index);
    view.choices_page = 0;
    view.card_options = None;
    view.popup = None;
    view.choice_open = false;
}

fn outcome_headline(game: &Game, outcome: Outcome) -> (String, Color) {
    match outcome {
        Outcome::Draw => ("Draw".to_owned(), pal().ink),
        Outcome::Winner(winner) if game.two_player => (
            format!("Player {} wins!", winner + 1),
            if winner == game.human {
                pal().you
            } else {
                pal().rival
            },
        ),
        Outcome::Winner(winner) if winner == game.human => ("You win!".to_owned(), pal().you),
        Outcome::Winner(_) => ("The AI wins".to_owned(), pal().rival),
    }
}

fn choices(
    game: &mut Game,
    input: &Input,
    art: &Art,
    view: &mut View,
    r: Rect,
    focus: Option<usize>,
) {
    panel(r);
    let band = Rect::new(r.x + 4., r.y + 4., r.w - 8., CHOICE_HEADER_H - 3.);
    draw_rectangle(band.x, band.y, band.w, band.h, pal().strip);
    draw_line(
        band.x,
        band.bottom(),
        band.right(),
        band.bottom(),
        1.,
        pal().line,
    );
    if let Some(error) = game.error.clone() {
        heading(
            "Something went wrong",
            r.x + 16.,
            band.y + 23.,
            16.,
            pal().error,
        );
        wrapped(
            &error,
            Rect::new(r.x + 16., band.bottom() + 12., r.w - 200., r.h - 48.),
            16.,
            pal().error,
        );
        if input.button(
            "Retry",
            Rect::new(r.right() - 150., r.bottom() - 54., 130., 38.),
            true,
            Style::Primary,
        ) {
            game.save();
        }
        return;
    }
    if let Some((outcome, reason)) = game.view.over.clone() {
        let (headline, color) = outcome_headline(game, outcome);
        heading("Game over", r.x + 16., band.y + 23., 16., pal().ink);
        heading(&headline, r.x + 16., band.bottom() + 34., 30., color);
        wrapped(
            &reason,
            Rect::new(r.x + 18., band.bottom() + 38., r.w - 36., 42.),
            16.,
            pal().muted,
        );
        if r.h >= 158. {
            label(
                "Open Setup to start a new game.",
                r.x + 18.,
                band.bottom() + 111.,
                15.,
                pal().muted,
            );
        }
        return;
    }
    let Some(choice) = game.view.decision.clone() else {
        return;
    };
    if game.two_player && choice.player != game.human {
        heading(
            &format!("Player {} has a choice", choice.player + 1),
            r.x + 16.,
            band.y + 23.,
            16.,
            pal().rival,
        );
        label(
            &format!(
                "You are viewing Player {}. Switch seats to continue.",
                game.human + 1
            ),
            r.x + 16.,
            band.bottom() + 34.,
            16.,
            pal().ink,
        );
        if input.button(
            "Switch seats",
            Rect::new(r.x + 16., band.bottom() + 40., 170., 38.),
            true,
            Style::Primary,
        ) {
            game.switch_seats();
        }
        return;
    }
    if choice.player != game.human || game.thinking() {
        let dots = ".".repeat((gfx::time() * 2.) as usize % 4);
        let text = if choice.player == game.human {
            "Stopping the previous search".to_string()
        } else {
            "The AI is thinking".to_string()
        };
        heading(
            &format!("{text}{dots}"),
            r.x + 16.,
            band.y + 23.,
            16.,
            pal().rival,
        );
        label(
            game.ai_activity(),
            r.x + 16.,
            band.bottom() + 34.,
            16.,
            pal().ink,
        );
        label(
            if input.touch {
                "Long-press a card to study it while you wait."
            } else {
                "Right-click any card to study it full size while you wait."
            },
            r.x + 16.,
            band.bottom() + 62.,
            15.,
            pal().muted,
        );
        return;
    }
    // Prompt: effect card chip, then the question.
    let prompt = &choice.prompt;
    let pill = Rect::new(band.x + 10., band.y + 5., 96., 21.);
    if game.hints {
        hint_button(
            game,
            view,
            input,
            Rect::new(pill.x, band.y, pill.w, 30.),
            14.,
        );
    } else {
        rrect(pill, 10., pal().primary.fill);
        centered_title(
            "Your move",
            pill.center().x,
            pill.y + 15.,
            11.,
            pal().primary.ink,
        );
    }
    let [previous_page, next_page] = choice_pager_rects(r);
    let mut picked = clicked_option(&choice, view);
    let narrowed = view
        .card_options
        .filter(|&id| choice.options.iter().any(|o| o.card == Some(id)));
    // A shorter choice panel leaves more height for a two-row hand.
    let page_rows = choice_page_rows(r);
    let size = 14.;
    const MARGIN: f32 = 12.;
    const GAP: f32 = 7.;
    const BADGE_SPACE: f32 = 28.;
    let max_w = r.w - 2. * MARGIN;
    let mut rows: Vec<Vec<(usize, f32, Vec<Piece>)>> = vec![Vec::new()];
    let mut x = 0.;
    let hand = &game.view.players[private_owner(game)].hand;
    for i in choice.display_order(hand) {
        let option = &choice.options[i];
        if narrowed.is_some_and(|id| option.card != Some(id)) {
            continue;
        }
        let items = pieces(&option.segs, game.human, game.two_player);
        let w =
            (items.iter().map(|p| piece_width(p, size)).sum::<f32>() + BADGE_SPACE + 6.).min(max_w);
        if x + w > max_w && x > 0. {
            rows.push(Vec::new());
            x = 0.;
        }
        rows.last_mut().unwrap().push((i, w, items));
        x += w + GAP;
    }
    let pages = rows.len().div_ceil(page_rows).max(1);
    let mut all_options = all_options_rect(r);
    let prompt_x = pill.right() + 12.;
    let mut prompt_right = if pages > 1 {
        previous_page.x
    } else {
        band.right()
    };
    if narrowed.is_some() {
        all_options.x = prompt_right - all_options.w - 6.;
        prompt_right = all_options.x;
    }
    let prompt_w = prompt_right - prompt_x - 12.;
    let font = 15.;
    let items = pieces(prompt, game.human, game.two_player);
    if items.iter().map(|p| piece_width(p, font)).sum::<f32>() <= prompt_w {
        let mut x = prompt_x;
        for piece in items {
            draw_piece(&piece, vec2(x, band.y + 6.), font, true, input, art, view);
            x += piece_width(&piece, font);
        }
    } else {
        let text = plain(prompt, game.human, game.two_player);
        label(
            &shorten(&text, prompt_w, font),
            prompt_x,
            band.y + 22.,
            font,
            pal().ink,
        );
        if Rect::new(prompt_x, band.y, prompt_w, band.h).contains(input.mouse) {
            view.tooltip = Some(text);
        }
    }
    if let Some(index) = focus
        && let Some(row) = rows
            .iter()
            .position(|row| row.iter().any(|&(i, _, _)| i == index))
    {
        view.choices_page = row / page_rows;
    }
    view.choices_page = view.choices_page.min(pages - 1);
    let mut shown = 0;
    for (row_i, row) in rows
        .iter()
        .skip(view.choices_page * page_rows)
        .take(page_rows)
        .enumerate()
    {
        let mut x = r.x + MARGIN;
        for (i, w, items) in row {
            let b = choice_option_rect(r, row_i, x, *w);
            let hover = b.contains(input.mouse);
            let suggested = game.hint == Hint::Ready(*i);
            let badge = vec2(b.x + 14., b.center().y);
            if suggested {
                let fill = if hover {
                    mix(HINT_FILL, pal().paper, 0.18)
                } else {
                    HINT_FILL
                };
                boxed(
                    Rect::new(b.x - 2., b.y - 2., b.w + 4., b.h + 4.),
                    6.,
                    fill,
                    HINT_INK,
                );
                hint_badge(badge, 11.);
            } else {
                boxed(
                    b,
                    5.,
                    if hover { pal().hover } else { pal().strip },
                    if hover { pal().you } else { pal().line },
                );
                if hover {
                    draw_rectangle_lines(b.x, b.y, b.w, b.h, 6., pal().you);
                }
                draw_circle(badge.x, badge.y, 10., pal().primary.fill);
            }
            if !suggested && shown < OPTION_KEYS.len() {
                centered_title(
                    &(shown + 1).to_string(),
                    badge.x,
                    badge.y + 4.5,
                    11.,
                    pal().primary.ink,
                );
            }
            let mut px = b.x + BADGE_SPACE;
            for p in items {
                let pw = piece_width(p, size);
                if px + pw > b.right() - 5. {
                    break;
                }
                // A tap picks the option; only a long-press opens a named card.
                let chip_input = Input {
                    click: false,
                    ..*input
                };
                if suggested && let Piece::Word(word, bold, _) = p {
                    draw_str(word, px, b.y + 6. + size * 1.02, size, HINT_INK, *bold);
                } else {
                    draw_piece(p, vec2(px, b.y + 6.), size, false, &chip_input, art, view);
                }
                px += pw;
            }
            if hover {
                view.highlight = choice.options[*i].card;
                if input.click {
                    picked = Some(*i);
                }
            }
            if input.keys && shown < OPTION_KEYS.len() && gfx::key_pressed(OPTION_KEYS[shown]) {
                picked = Some(*i);
            }
            shown += 1;
            x += w + GAP;
        }
    }
    if pages > 1 {
        if input.button("<", previous_page, view.choices_page > 0, Style::Secondary) {
            view.choices_page -= 1;
        }
        centered(
            &format!("{}/{}", view.choices_page + 1, pages),
            r.right() - 91.,
            previous_page.y + 20.,
            14.,
            pal().muted,
            false,
        );
        if input.button(
            ">",
            next_page,
            view.choices_page + 1 < pages,
            Style::Secondary,
        ) {
            view.choices_page += 1;
        }
    }
    if narrowed.is_some() && input.button("All options", all_options, true, Style::Secondary) {
        view.card_options = None;
        view.choices_page = 0;
    }
    if let Some(index) = picked {
        play_option(game, view, index);
    }
}

/// Icon comparison: one column per icon, the leader's count highlighted.
/// Side-by-side comparison: achievements and score, then the seven icons,
/// each column's leader highlighted.
fn player_table(game: &Game, input: &Input, art: &Art, view: &mut View, r: Rect) {
    panel(r);
    let players = [game.human, 1 - game.human];
    let stats = players.map(|p| stats(game, p));
    // Signed: a Figures score can be negative.
    let value = |column: usize, row: usize| match column {
        0 => stats[row].achievements as i64,
        1 => stats[row].score,
        9 => stats[row].food as i64,
        i => stats[row].icons[i - 2] as i64,
    };
    // Food is an icon only once Age 0 is in play.
    let columns = if game.view.age_zero { 10 } else { 9 };
    let x0 = r.x + 58.;
    let col = (r.right() - 8. - x0) / columns as f32;
    let divider = x0 + 2. * col;
    draw_line(
        divider,
        r.y + 10.,
        divider,
        r.bottom() - 10.,
        1.,
        pal().line,
    );
    for column in 0..columns {
        let cx = x0 + column as f32 * col;
        let header = match column {
            0 => {
                art.glyph(
                    Glyph::Achievement,
                    cx + (col - 22.) / 2.,
                    r.y + 13.,
                    22.,
                    pal().accent,
                );
                format!("Achievements ({} needed)", game.view.achievements_needed)
            }
            1 => {
                art.glyph(
                    Glyph::Score,
                    cx + (col - 22.) / 2.,
                    r.y + 13.,
                    22.,
                    pal().accent,
                );
                "Score".to_string()
            }
            9 => {
                art.tile(Key::Food, cx + (col - 27.) / 2., r.y + 11., 27.);
                "Food".to_string()
            }
            i => {
                let icon = ICONS[i - 2];
                art.icon(icon, cx + (col - 27.) / 2., r.y + 11., 27.);
                title_case(icon.name())
            }
        };
        let mut opened = None;
        for (row, &player) in players.iter().enumerate() {
            let n = value(column, row);
            let cell = Rect::new(cx + 2., r.y + 50. + row as f32 * 36., col - 4., 30.);
            // Achievement and score cells open that player's cards.
            if column < 2 && cell.contains(input.mouse) {
                draw_rectangle_lines(cell.x, cell.y, cell.w, cell.h, 1.5, pal().glow);
                if input.click {
                    opened = Some(if column == 0 {
                        Popup::Achievements(player)
                    } else {
                        Popup::Pile(player, Pile::Score)
                    });
                }
            }
            let lead = n > value(column, 1 - row);
            if lead {
                boxed(cell, 4., pal().lead.fill, pal().lead.edge);
            }
            let text = n.to_string();
            let size =
                (19f32).min(19. * (col - 6.) / measure_face(&text, 19., Face::Title).max(1.));
            centered_title(
                &text,
                cell.center().x,
                cell.y + 22.,
                size,
                if n == 0 {
                    pal().dim
                } else if lead {
                    pal().lead.ink
                } else {
                    pal().ink
                },
            );
        }
        if Rect::new(cx, r.y + 8., col, 114.).contains(input.mouse) {
            view.tooltip = Some(format!(
                "{header}: {} {}, {} {}{}",
                name(players[0], game.human, game.two_player),
                value(column, 0),
                name(players[1], game.human, game.two_player),
                value(column, 1),
                if column < 2 {
                    "\nClick a number to see those cards"
                } else {
                    ""
                },
            ));
        }
        if opened.is_some() {
            view.popup = opened;
        }
    }
    for (row, &player) in players.iter().enumerate() {
        title(
            name(player, game.human, game.two_player),
            r.x + 14.,
            r.y + 72. + row as f32 * 36.,
            16.,
            if player == game.human {
                pal().you
            } else {
                pal().rival
            },
        );
        if game.view.over.is_none() && game.view.current_player == player {
            draw_circle(r.x + 8., r.y + 66. + row as f32 * 36., 2.5, pal().glow);
        }
    }
}

fn side(game: &Game, input: &Input, art: &Art, view: &mut View, layout: &Layout) {
    let blocked = Input::blocked();
    if let Some(comparison) = layout.comparison {
        player_table(
            game,
            if view.expanded { &blocked } else { input },
            art,
            view,
            comparison,
        );
    }
    let expanded = view.expanded;
    if !expanded && layout.log.h == 0. {
        return;
    }
    let (tabs, r) = if expanded {
        let size = layout.size;
        draw_rectangle(0., 0., size.x, size.y, pal().scrim);
        if layout.mobile() && size.y > size.x && layout.opp_y < 80. {
            draw_rectangle(0., 0., size.x, 42., pal().bar);
            let info = format!(
                "Seed {}  ·  {}  ·  {}",
                game.seed,
                game.ai_label(),
                if game.saved { "Saved" } else { "NOT SAVED" }
            );
            label(
                &shorten(&info, size.x - 24., 17.),
                12.,
                27.,
                17.,
                pal().bar_ink,
            );
        }
        let w = (size.x - 24.).min(720.);
        let tabs = Rect::new((size.x - w) / 2., layout.opp_y, w, layout.tabs.h.max(36.));
        rrect(
            Rect::new(tabs.x - 6., tabs.y - 6., tabs.w + 12., size.y - tabs.y),
            8.,
            pal().bar,
        );
        (
            tabs,
            Rect::new(
                tabs.x,
                tabs.bottom() + 6.,
                tabs.w,
                size.y - tabs.bottom() - 18.,
            ),
        )
    } else {
        (layout.tabs, layout.log)
    };
    if expanded || (r.h < 360. && tabs.w >= 380.) {
        let button = Rect::new(tabs.x + 208., tabs.y, 76., tabs.h);
        if input.button(
            if expanded { "Close" } else { "Expand" },
            button,
            true,
            Style::Secondary,
        ) || (expanded && input.click && !tabs.contains(input.mouse) && !r.contains(input.mouse))
        {
            view.expanded = !expanded;
            view.log_drag = None;
        }
    }
    for (i, tab) in ["Game log", "Help"].into_iter().enumerate() {
        let r = Rect::new(tabs.x + i as f32 * 104., tabs.y, 100., tabs.h);
        let current = view.tab == i;
        if input.button(tab, r, !current, Style::Secondary) {
            view.tab = i;
        }
        if current {
            boxed(r, 5., pal().primary.fill, pal().primary.edge);
            centered(
                tab,
                r.center().x,
                r.center().y + 5.,
                if layout.mobile() { 16. } else { 14. },
                pal().primary.ink,
                true,
            );
        }
    }
    if view.tab == 0 {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(pending) = &view.copying {
            let result = match pending.try_recv() {
                Ok(result) => Some(result),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Some(Err("Clipboard worker stopped. Try copying again.".into()))
                }
            };
            if let Some(result) = result {
                view.copying = None;
                match result {
                    Ok(()) => view.copied_at = Some(gfx::clock()),
                    Err(error) => view.copy_error = Some(error),
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let (copying, copy_failed) = (view.copying.is_some(), view.copy_error.is_some());
        #[cfg(target_arch = "wasm32")]
        let (copying, copy_failed) = (false, false);
        // "Copied" shows for a moment: keep painting until it goes.
        let copied = view.copied_at.is_some_and(|t| gfx::clock() - t < 1.5);
        if copied || copying {
            gfx::time();
        }
        let copy_rect = Rect::new(tabs.right() - 100., tabs.y, 100., tabs.h);
        if input.button(
            if copying {
                "Copying..."
            } else if copy_failed {
                "Copy failed"
            } else if copied {
                "Copied"
            } else {
                "Copy log"
            },
            copy_rect,
            !copying,
            Style::Secondary,
        ) {
            view.copied_at = None;
            #[cfg(not(target_arch = "wasm32"))]
            {
                view.copy_error = None;
            }
            let text = log_text(game);
            #[cfg(not(target_arch = "wasm32"))]
            if super::clipboard::is_wsl() {
                let (sender, receiver) = std::sync::mpsc::channel();
                view.copying = Some(receiver);
                std::thread::spawn(move || {
                    let _ = sender.send(super::clipboard::copy_windows(&text));
                });
            } else {
                gfx::ctx().copy_text(text);
                view.copied_at = Some(gfx::clock());
            }
            #[cfg(target_arch = "wasm32")]
            {
                gfx::ctx().copy_text(text);
                view.copied_at = Some(gfx::clock());
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if copy_rect.contains(input.mouse)
            && let Some(error) = &view.copy_error
        {
            view.tooltip = Some(format!("Could not copy log: {error}"));
        }
    }
    if view.tab == 0 {
        log_panel(game, r, input, art, view);
    } else {
        help_panel(r, input, view);
    }
}

enum Tile {
    Face(FaceId),
    Back(Set, u8),
    /// A special achievement or Museum: its glyph, name and, when hovered,
    /// a summary.
    Token(Glyph, String, Option<String>),
    /// An issued Decree: its name in a box tinted with its issuing color.
    Decree(String, CardColor),
}

fn tracked_tile(card: TrackedCard) -> Tile {
    card.known
        .map_or(Tile::Back(card.set, card.age), Tile::Face)
}

fn position_captions(n: usize) -> Vec<String> {
    (0..n)
        .map(|i| match i {
            0 => "Top".into(),
            _ if i + 1 == n => format!("{n} · bottom"),
            _ => (i + 1).to_string(),
        })
        .collect()
}

/// A grid's size includes the space after each row for captions or padding.
struct PopupGrid {
    cols: usize,
    rows: usize,
    card: Vec2,
    gap_y: f32,
}

impl PopupGrid {
    fn cards(n: usize, room: Vec2, gap_y: f32, max_width: f32) -> Self {
        // Maximize the card width, preferring more columns on ties.
        let (cols, w) = (1..=n).fold((1, 0.), |best, cols| {
            let rows = n.div_ceil(cols) as f32;
            let w = max_width
                .min((room.y / rows - gap_y) * CARD_W / CARD_H)
                .min(room.x / cols as f32 - 14.);
            if w >= best.1 { (cols, w) } else { best }
        });
        Self {
            cols,
            rows: n.div_ceil(cols),
            card: vec2(w, w * CARD_H / CARD_W),
            gap_y,
        }
    }

    fn width(&self) -> f32 {
        self.cols as f32 * (self.card.x + 14.)
    }

    fn height(&self) -> f32 {
        self.rows as f32 * (self.card.y + self.gap_y)
    }

    fn tile(&self, x: f32, y: f32, i: usize) -> Rect {
        Rect::new(
            x + 7. + (i % self.cols) as f32 * (self.card.x + 14.),
            y + (i / self.cols) as f32 * (self.card.y + self.gap_y),
            self.card.x,
            self.card.y,
        )
    }
}

struct TrackingPanel {
    cards: DeckKnowledge,
    deck: PopupGrid,
    unknown: PopupGrid,
}

impl TrackingPanel {
    const HEADER: f32 = 32.;

    fn new(cards: DeckKnowledge, room: Vec2) -> Self {
        let h = room.y - 2. * Self::HEADER;
        // Prefer a single row above the unknown cards when each position
        // has space for a readable thumbnail. Otherwise let the deck wrap.
        let n = cards.order.len();
        let deck = if cards.unknown.is_empty() {
            PopupGrid::cards(n, vec2(room.x, h), 30., 250.)
        } else if n > 0 && room.x >= n as f32 * 120. {
            let width = (room.x / n as f32 - 14.).min(164.);
            PopupGrid::cards(n, vec2(room.x, h / 2.), 30., width)
        } else {
            PopupGrid::cards(n, vec2(room.x, h / 2.), 30., 164.)
        };
        let unknown = PopupGrid::cards(
            cards.unknown.len(),
            vec2(room.x, h - deck.height()),
            12.,
            250.,
        );
        Self {
            cards,
            deck,
            unknown,
        }
    }

    fn height(&self) -> f32 {
        self.deck.height() + self.unknown.height() + 2. * Self::HEADER
    }

    fn draw(&self, input: &Input, art: &Art, view: &mut View, body: Rect) {
        let x = body.x;
        let y = body.center().y - self.height() / 2.;
        let n = self.cards.order.len();
        heading(&format!("Deck · {n}"), x + 7., y + 20., 18., pal().ink);
        for (i, card) in self.cards.order.iter().enumerate() {
            let r = self.deck.tile(x, y + Self::HEADER, i);
            if let Some(id) = card.known {
                table_card(input, art, view, id, r, false);
            } else {
                card_back(art, card.set, card.age, r, false);
            }
            let position = match i {
                0 => "Top".into(),
                _ if i + 1 == n => "Bottom".into(),
                _ => (i + 1).to_string(),
            };
            centered(
                &position,
                r.center().x,
                r.bottom() + 19.,
                15.,
                pal().muted,
                false,
            );
        }
        let y = y + Self::HEADER + self.deck.height();
        let unknown = &self.cards.unknown;
        heading(
            &format!("Unknown · {}", unknown.len()),
            x + 7.,
            y + 20.,
            18.,
            pal().ink,
        );
        for (i, &id) in unknown.iter().enumerate() {
            table_card(
                input,
                art,
                view,
                id,
                self.unknown.tile(x, y + Self::HEADER, i),
                false,
            );
        }
    }
}

fn popup_window(game: &Game, input: &Input, art: &Art, view: &mut View, layout: &Layout) {
    let area = layout.popup;
    let Some(popup) = view.popup else {
        return;
    };
    let owner = if popup_player(popup) == Some(game.human) {
        "Your"
    } else {
        "Opponent's"
    };
    let mut tracking = None;
    let (tiles, captions, title): (Vec<Tile>, Vec<String>, String) = match popup {
        Popup::Deck(set, age) => {
            let mut roster: Vec<_> = faces()
                .iter()
                .enumerate()
                .filter(|(_, c)| c.set == set && c.age == age)
                .map(|(id, _)| id as FaceId)
                .collect();
            let by_color = |&id: &FaceId| (stack_index(face(id).color), &face(id).title);
            roster.sort_by_key(by_color);
            let title = if game.tracking {
                let mut cards = game.deck_knowledge(set, age);
                cards.unknown.sort_by_key(by_color);
                tracking = Some(cards);
                format!("{} {age}", set.name())
            } else {
                format!(
                    "{} {age} · all {} cards · reference",
                    set.name(),
                    roster.len()
                )
            };
            (
                roster.into_iter().map(Tile::Face).collect(),
                Vec::new(),
                title,
            )
        }
        Popup::Stack(player, color) => {
            let st = &game.view.players[player].stacks[stack_index(color)];
            let n = st.cards.len();
            let splay = match st.splay {
                Splay::None => "not splayed".to_string(),
                s => format!("splayed {}", s.name().to_lowercase()),
            };
            (
                st.cards.iter().rev().map(|&id| Tile::Face(id)).collect(),
                position_captions(n),
                format!("{owner} {} stack · {splay}", color.name().to_lowercase()),
            )
        }
        Popup::Museums(player) => {
            let p = &game.view.players[player];
            (
                p.museums.iter().map(|&(_, id)| Tile::Face(id)).collect(),
                p.museums
                    .iter()
                    .map(|&(museum, _)| format!("Museum {}", museum + 1))
                    .collect(),
                format!("{owner} Museums"),
            )
        }
        Popup::Achievements(player) => {
            let p = &game.view.players[player];
            let mut tiles: Vec<Tile> = if game.tracking {
                game.tracked_cards(TrackedPile::Achievements(player))
                    .into_iter()
                    .map(tracked_tile)
                    .collect()
            } else {
                p.achievements
                    .iter()
                    .filter_map(|held| match *held {
                        Held::Card(id) => Some(Tile::Back(face(id).set, face(id).age)),
                        _ => None,
                    })
                    .collect()
            };
            tiles.extend(p.achievements.iter().filter_map(|held| match *held {
                Held::Card(_) => None,
                Held::Special(sp) => Some(Tile::Token(
                    Glyph::Achievement,
                    title_case(sp.name()),
                    Some(special_summary(sp)),
                )),
                Held::Museum(n) => Some(Tile::Token(
                    Glyph::Museum,
                    format!("Museum {}", n + 1),
                    None,
                )),
            }));
            tiles.extend(
                p.decrees
                    .iter()
                    .map(|(d, color)| Tile::Decree(format!("{d} Decree"), *color)),
            );
            (
                tiles,
                Vec::new(),
                format!(
                    "{owner} achievements · {} of {} needed",
                    p.achievement_count, game.view.achievements_needed
                ),
            )
        }
        Popup::AvailableAchievements => {
            let available = &game.view.supply.achievements;
            let tiles: Vec<Tile> = if game.tracking {
                game.tracked_cards(TrackedPile::AvailableAchievements)
                    .into_iter()
                    .map(tracked_tile)
                    .collect()
            } else {
                available.iter().map(|c| Tile::Back(c.set, c.age)).collect()
            };
            let n = tiles.len();
            let title = format!(
                "Available achievements · {n} card{}",
                if n == 1 { "" } else { "s" }
            );
            (tiles, Vec::new(), title)
        }
        Popup::Specials => {
            let supply = &game.view.supply;
            let tiles = supply
                .specials
                .iter()
                .flatten()
                .map(|&sp| {
                    Tile::Token(
                        set_glyph(special_set(sp)).unwrap_or(Glyph::Achievement),
                        title_case(sp.name()),
                        Some(special_summary(sp)),
                    )
                })
                .chain(
                    supply
                        .decrees
                        .iter()
                        .map(|(d, color)| Tile::Decree(d.clone(), *color)),
                )
                .collect();
            let mut title = "Specials".to_owned();
            if game.view.figures {
                title += " & decrees";
            }
            if game.view.artifacts {
                title += &format!(" · {} Museums", supply.museums_available);
            }
            (tiles, Vec::new(), title)
        }
        Popup::Junk => {
            let supply = &game.view.supply;
            let (junk, specials) = (&supply.junk, &supply.junk_specials);
            // Junked special achievements follow the other cards, drawn as
            // in an achievements popup.
            let mut tiles: Vec<Tile> = if supply.junk_visible {
                junk.iter().map(|&id| Tile::Face(id)).collect()
            } else if game.tracking {
                game.tracked_cards(TrackedPile::Junk)
                    .into_iter()
                    .map(tracked_tile)
                    .collect()
            } else {
                junk.iter()
                    .map(|&id| Tile::Back(face(id).set, face(id).age))
                    .collect()
            };
            tiles.extend(specials.iter().map(|&sp| {
                Tile::Token(
                    Glyph::Achievement,
                    title_case(sp.name()),
                    Some(special_summary(sp)),
                )
            }));
            let n = junk.len() + specials.len();
            let title = format!("Junk · {n} card{}", if n == 1 { "" } else { "s" });
            (tiles, Vec::new(), title)
        }
        Popup::Pile(player, pile) => {
            let cards = pile_cards(game, player, pile);
            let p = &game.view.players[player];
            // The engine says whose fronts this seat may see: its own, a hand
            // Meiji lends, or an executor's piles a Hitchhiking controller
            // inspects.
            let faces = match pile {
                Pile::Hand => p.hand_visible,
                Pile::Score => p.score_visible,
                Pile::Forecast => p.forecast_visible,
            };
            let title = match pile {
                Pile::Hand => format!(
                    "{owner} hand · {} card{}",
                    cards.len(),
                    if cards.len() == 1 { "" } else { "s" }
                ),
                Pile::Forecast => {
                    format!("{owner} forecast · {}/{}", cards.len(), p.forecast_limit)
                }
                Pile::Score => format!(
                    "{owner} score pile · {} card{} · {} points",
                    cards.len(),
                    if cards.len() == 1 { "" } else { "s" },
                    p.score_total
                ),
            };
            let tiles = if faces {
                cards.into_iter().map(Tile::Face).collect()
            } else if game.tracking {
                game.tracked_cards(TrackedPile::Private(player, pile))
                    .into_iter()
                    .map(tracked_tile)
                    .collect()
            } else {
                cards
                    .into_iter()
                    .map(|id| Tile::Back(face(id).set, face(id).age))
                    .collect()
            };
            (tiles, Vec::new(), title)
        }
    };
    if tiles.is_empty() && matches!(popup, Popup::Stack(..)) {
        view.popup = None;
        return;
    }
    let tabs_h = if tracking.is_some() { 42. } else { 0. };
    let room = vec2(area.w - 48., area.h - 80. - tabs_h);
    let n = tiles.len().max(1);
    let gap_y = if captions.is_empty() { 12. } else { 34. };
    let grid = if popup == Popup::Specials {
        // Names need more horizontal space than playing cards. Lay the
        // tokens out as rows with the set emblem beside each label.
        let cols = if room.y < 500. { 3 } else { 2 };
        let rows = n.div_ceil(cols);
        PopupGrid {
            cols,
            rows,
            card: vec2(
                (room.x / cols as f32 - 14.).min(240.),
                (room.y / rows as f32 - gap_y).min(54.),
            ),
            gap_y,
        }
    } else {
        PopupGrid::cards(n, room, gap_y, 250.)
    };
    // Size the window for both tabs so switching preserves the title bar,
    // close button and drag offset, even for a depleted deck.
    let tracking = tracking.map(|cards| TrackingPanel::new(cards, vec2(grid.width(), room.y)));
    let tracking_h = tracking.as_ref().map_or(0., TrackingPanel::height);
    let min_width = if tracking.is_some() {
        340.
    } else {
        measure_face(&title, 16., Face::Title) + 76.
    };
    let pw = (grid.width() + 34.).max(min_width).min(area.w);
    let ph = tabs_h + 70. + grid.height().max(tracking_h);
    // Centred over the table, then wherever its title bar was dragged; the
    // title bar always stays on the table so it can be dragged back.
    let x = area.x + (area.w - pw) / 2. + view.popup_offset.x;
    let y = area.y + (area.h - ph) / 2. + view.popup_offset.y;
    let r = Rect::new(
        x.clamp(120. - pw, layout.size.x - 120.),
        y.clamp(area.y, layout.size.y - 40.),
        pw,
        ph,
    );
    view.popup_offset += vec2(r.x - x, r.y - y);
    view.popup_rect = Some(r);
    draw_rectangle(r.x + 4., r.y + 6., r.w, r.h, pal().shadow);
    panel(r);
    draw_rectangle(r.x + 4., r.y + 4., r.w - 8., 36., pal().strip);
    draw_line(
        r.x + 4.,
        r.y + 40.,
        r.right() - 4.,
        r.y + 40.,
        1.,
        pal().line,
    );
    let font = 16f32.min(16. * (r.w - 68.) / measure_face(&title, 16., Face::Title).max(1.));
    draw_face(
        &title,
        r.x + 16.,
        r.y + 28.,
        font,
        pal().accent,
        Face::Title,
    );
    if tracking.is_some() {
        let w = (r.w - 32. - 6.) / DeckTab::TABS.len() as f32;
        for (i, (kind, text)) in DeckTab::TABS.into_iter().enumerate() {
            let tab = Rect::new(r.x + 16. + i as f32 * (w + 6.), r.y + 46., w, 36.);
            if input.button(
                text,
                tab,
                true,
                if view.deck_tab == kind {
                    Style::Primary
                } else {
                    Style::Secondary
                },
            ) {
                view.deck_tab = kind;
            }
        }
    }
    let close = Rect::new(r.right() - 38., r.y + 8., 28., 28.);
    let close_hover = close.contains(input.mouse);
    if close_hover {
        gfx::cursor(CursorIcon::PointingHand);
    }
    // Selectable text beneath stays out of reach; the title bar drags.
    gfx::cover("popup", r);
    let bar = gfx::cover("popup-title", Rect::new(r.x, r.y, r.w - 46., 40.));
    view.popup_dragged = !gfx::is_multitouch() && bar.dragged();
    if view.popup_dragged {
        view.popup_offset += bar.drag_delta();
        gfx::claim_touch_drag();
        gfx::cursor(CursorIcon::Grabbing);
    } else if bar.hovered() {
        gfx::cursor(CursorIcon::Grab);
    }
    boxed(
        close,
        5.,
        if close_hover {
            pal().hover
        } else {
            pal().paper
        },
        pal().line,
    );
    centered("×", close.center().x, close.y + 21., 20., pal().ink, true);
    let choice_panel = layout.choices;
    if input.click
        && (close_hover || (!r.contains(input.mouse) && !choice_panel.contains(input.mouse)))
    {
        view.popup = None;
    }
    let body = Rect::new(r.x + 17., r.y + tabs_h + 58., r.w - 34., r.h - tabs_h - 70.);
    if let Some(tracking) = tracking
        && view.deck_tab == DeckTab::Tracking
    {
        tracking.draw(input, art, view, body);
        return;
    }
    if tiles.is_empty() {
        centered(
            "Empty",
            body.center().x,
            body.center().y,
            16.,
            pal().muted,
            false,
        );
    }
    let left = body.center().x - grid.width() / 2.;
    let top = body.center().y - grid.height() / 2.;
    for (i, tile) in tiles.iter().enumerate() {
        let cr = grid.tile(left, top, i);
        match *tile {
            Tile::Face(id) => {
                // The reference includes cards that might currently be
                // playable elsewhere. Tapping here is for inspection.
                let legal = !matches!(popup, Popup::Deck(..)) && legal_card(game, id);
                table_card(input, art, view, id, cr, legal);
            }
            Tile::Back(set, age) => card_back(art, set, age, cr, false),
            Tile::Token(glyph, ref text, ref tip) => {
                boxed(cr, 7., pal().strip, pal().accent);
                if popup == Popup::Specials {
                    art.glyph(glyph, cr.x + 6., cr.center().y - 10., 20., pal().accent);
                    heading(text, cr.x + 30., cr.center().y + 6., 18., pal().ink);
                } else {
                    let size = 26f32.min(cr.h * 0.32);
                    art.glyph(
                        glyph,
                        cr.center().x - size / 2.,
                        cr.y + cr.h * 0.18,
                        size,
                        pal().accent,
                    );
                    let font =
                        16f32.min(16. * (cr.w - 6.) / measure_face(text, 16., Face::Title).max(1.));
                    centered_title(text, cr.center().x, cr.y + cr.h * 0.74, font, pal().ink);
                }
                if let Some(tip) = tip
                    && cr.contains(input.mouse)
                {
                    view.tooltip = Some(tip.clone());
                }
            }
            Tile::Decree(ref text, color) => {
                let [_, band, _, tint] = pal().card(color);
                boxed(cr, 7., tint, band);
                if popup == Popup::Specials {
                    centered(
                        text,
                        cr.center().x,
                        cr.center().y + 6.,
                        18.,
                        pal().card_ink,
                        true,
                    );
                } else {
                    let font =
                        16f32.min(16. * (cr.w - 6.) / measure_face(text, 16., Face::Title).max(1.));
                    centered_title(
                        text,
                        cr.center().x,
                        cr.center().y + 6.,
                        font,
                        pal().card_ink,
                    );
                }
                if cr.contains(input.mouse) {
                    let name = text.strip_suffix(" Decree").unwrap_or(text);
                    let status = if popup == Popup::Specials {
                        format!("{name} Decree, available")
                    } else {
                        format!("{text}, issued")
                    };
                    view.tooltip = Some(format!("{status}\n{}", decree_text(name)));
                }
            }
        }
        if let Some(caption) = captions.get(i) {
            label(
                caption,
                cr.x + 2.,
                cr.bottom() + 20.,
                if layout.mobile() { 16. } else { 13. },
                pal().muted,
            );
        }
    }
}

fn popup_player(popup: Popup) -> Option<usize> {
    match popup {
        Popup::Stack(player, _)
        | Popup::Museums(player)
        | Popup::Pile(player, _)
        | Popup::Achievements(player) => Some(player),
        Popup::AvailableAchievements | Popup::Junk | Popup::Specials | Popup::Deck(..) => None,
    }
}

/// Open a decision once, so closing it leaves the board available for study.
fn auto_popup(game: &Game, view: &mut View, mobile: bool) {
    let decision = (game.steps(), mobile);
    if !game.human_turn() || game.view.decision.is_none() {
        view.choice_open = false;
        return;
    }
    if view.auto_popup == Some(decision) {
        return;
    }
    view.auto_popup = Some(decision);
    view.choice_open = mobile && game.view.decision.as_ref().is_some_and(|d| !d.direct_only);
    if mobile {
        if view.choice_open {
            view.popup = None;
            view.safe = None;
            view.safe_pinned = false;
        }
        return;
    }
    // On desktop show the pile alongside the always-visible choices.
    let cards: Vec<FaceId> = game.view.option_cards().collect();
    let player = private_owner(game);
    let p = &game.view.players[player];
    for (pile, held) in [(Pile::Forecast, &p.forecast), (Pile::Score, &p.score)] {
        if !cards.is_empty() && cards.iter().all(|c| held.contains(c)) {
            if view.popup.is_none() {
                view.popup = Some(Popup::Pile(player, pile));
            }
            return;
        }
    }
}

fn zoom_overlay(art: &Art, view: &View, input: &Input, size: Vec2) {
    let Some(id) = view.zoom else {
        return;
    };
    let w = 525f32.min(size.x - 16.);
    let h = w * CARD_H / CARD_W;
    let x = if input.mouse.x < size.x / 2. {
        input.mouse.x + 30.
    } else {
        input.mouse.x - 30. - w
    }
    .clamp(8., size.x - w - 8.);
    let y = (input.mouse.y - h / 2.).clamp(8., size.y - h - 8.);
    rrect(Rect::new(x + 5., y + 8., w, h), 17., pal().card_shadow);
    art.draw_full(id, Rect::new(x, y, w, h));
}

fn draw_tooltip_box(
    art: &Art,
    text: &str,
    icons: &TooltipIcons,
    anchor: Vec2,
    vis: Rect,
    zoom: f32,
) {
    let inv = 1. / zoom.max(1.);
    let font = 14. * inv;
    let line_h = 19. * inv;
    let rows = lines(text, 340. * inv, font);
    let bonuses = match icons {
        TooltipIcons::Score(bonuses) => bonuses.as_slice(),
        _ => &[],
    };
    let bonus_row = if bonuses.is_empty() { 0. } else { 26. * inv };
    let w = rows
        .iter()
        .map(|l| measure(l, font, false))
        .fold(bonuses.len() as f32 * 24. * inv, f32::max)
        + 20. * inv;
    let mut tiles = Vec::new();
    let mut tile_width = 0f32;
    let mut tile_height = 0.;
    let size = 34. * inv;
    let count_size = 22. * inv;
    if let TooltipIcons::Splay(grouped) = icons {
        let limit = (vis.w - 36. * inv).min(440. * inv);
        let mut x = 0.;
        let mut y = 0.;
        for &(icon, count) in grouped {
            let multiplier = if count > 1 {
                format!("×{count}")
            } else {
                String::new()
            };
            let width = size
                + if count > 1 {
                    4. * inv + measure(&multiplier, count_size, true)
                } else {
                    0.
                };
            if x > 0. && x + width > limit {
                x = 0.;
                y += size + 10. * inv;
            }
            tiles.push((icon, multiplier, x, y));
            tile_width = tile_width.max(x + width);
            tile_height = y + size;
            x += width + 14. * inv;
        }
    }
    let w = w.max(tile_width + 20. * inv);
    let h = rows.len() as f32 * line_h + 12. * inv + bonus_row + tile_height;
    let bounds = vis;
    let pad = 6. * inv;
    let x = (anchor.x + 16. * inv).clamp(
        bounds.x + pad,
        (bounds.right() - w - pad).max(bounds.x + pad),
    );
    let y = if matches!(icons, TooltipIcons::Splay(_)) && anchor.y - h - 24. * inv >= bounds.y + pad
    {
        anchor.y - h - 24. * inv
    } else if anchor.y + 24. * inv + h > bounds.bottom() - pad {
        (anchor.y - h - 8. * inv).max(bounds.y + pad)
    } else {
        anchor.y + 24. * inv
    };
    let r = Rect::new(x, y, w, h);
    draw_rectangle(r.x + 2. * inv, r.y + 3. * inv, r.w, r.h, pal().shadow);
    boxed(r, 4. * inv, pal().strip, pal().accent);
    for (i, line) in rows.iter().enumerate() {
        label(
            line,
            r.x + 10. * inv,
            r.y + 20. * inv + i as f32 * line_h,
            font,
            pal().ink,
        );
    }
    for (icon, multiplier, dx, dy) in tiles {
        let x = r.x + dx + 10. * inv;
        let y = r.y + dy + 6. * inv;
        icon.draw(art, x, y, size);
        draw_str(
            &multiplier,
            x + size + 4. * inv,
            y + 25. * inv,
            count_size,
            pal().ink,
            true,
        );
    }
    // The laurels, as the stack footers draw them: the highest counts in
    // full, the rest in muted ink.
    let y = r.y + rows.len() as f32 * line_h + 10. * inv;
    for (i, bonus) in bonuses.iter().enumerate() {
        let x = r.x + 10. * inv + i as f32 * 24. * inv;
        art.tile(Key::Bonus, x, y, 20. * inv);
        centered_title(
            &bonus.to_string(),
            x + 10. * inv,
            y + 14.5 * inv,
            9. * inv,
            if i == 0 {
                rgba(pal().enamel.disc_ink)
            } else {
                pal().muted
            },
        );
    }
}

/// Block the table while a tooltip is pinned, including on the click that
/// dismisses it. Splay buttons work with either a mouse or a touchscreen.
fn tooltip_blocks_input(view: &mut View, input: &Input) -> bool {
    let Some((_, icons, _)) = &view.pinned_tooltip else {
        return false;
    };
    if !input.touch && !matches!(icons, TooltipIcons::Splay(_)) {
        view.pinned_tooltip = None;
        return false;
    }
    if input.click || input.right_click {
        view.pinned_tooltip = None;
    }
    true
}

fn tooltip(art: &Art, view: &View, input: &Input, vis: Rect, zoom: f32) {
    if let Some((text, icons, anchor)) = &view.pinned_tooltip {
        draw_tooltip_box(art, text, icons, *anchor, vis, zoom);
        return;
    }
    if input.touch {
        return;
    }
    let Some(text) = &view.tooltip else {
        return;
    };
    draw_tooltip_box(art, text, &view.tooltip_icons, input.mouse, vis, zoom);
}

/// The Inari mark: one dot per icon colour around a pale centre.
fn brand(x: f32, y: f32, size: f32) {
    for ((dx, dy), r, color) in sprites::brand_dots(pal().enamel.age[1]) {
        draw_circle(x + dx * size, y + dy * size, r * size, rgba(color));
    }
}

fn top_bar(game: &mut Game, input: &Input, menu: &mut bool, width: f32) -> bool {
    let p = pal();
    draw_rectangle(0., 0., width, 40., p.bar);
    draw_rectangle(0., 39.5, width, p.bar_rule, p.bar_line);
    let v = &game.view;
    let status = if v.over.is_some() {
        "Game over".to_string()
    } else if game.two_player {
        format!(
            "Turn {} · P{} · action {}/{}",
            v.turn,
            v.current_player + 1,
            v.action,
            v.actions
        )
    } else {
        format!(
            "Turn {}   ·   {} · action {} of {}",
            v.turn,
            if v.current_player == game.human {
                "Your turn"
            } else {
                "AI's turn"
            },
            v.action,
            v.actions
        )
    };
    let status_size = if game.two_player { 14. } else { 15. };
    let engine = if game.two_player {
        format!(
            "2-player · viewing P{} · seed {} · {}",
            game.human + 1,
            game.seed,
            if game.saved { "saved" } else { "NOT SAVED" }
        )
    } else {
        format!(
            "{}  ·  {}  ·  seed {}  ·  {}",
            shorten(&game.model_name, 200., 13.),
            game.ai_label(),
            game.seed,
            if game.saved { "saved" } else { "NOT SAVED" }
        )
    };
    let w = measure(&engine, 13., false);
    let buttons = if game.two_player {
        704.
    } else if v.subgame > 0 {
        490.
    } else {
        330.
    };
    let ex = width - buttons - w;
    label(
        &engine,
        ex,
        25.,
        13.,
        if game.saved { p.bar_muted } else { p.bar_error },
    );
    // The mode (every enabled expansion) comes first and the status follows
    // it; a long mode shortens rather than running under the status.
    let status_w = measure(&status, status_size, true);
    let mode_x = 14.;
    let mode_room = ex - 24. - status_w - 28. - mode_x;
    let mode = shorten(&v.mode, mode_room, 15.);
    draw_str(&mode, mode_x, 26., 15., p.bar_ink, false);
    let status_x = (mode_x + measure(&mode, 15., false) + 28.)
        .max(if game.two_player { 460. } else { 550. })
        .min(ex - 24. - status_w);
    heading(&status, status_x, 26., status_size, p.bar_accent);
    let ctrl = gfx::command_down();
    if game.two_player {
        if input.button(
            "Switch seats",
            Rect::new(width - 690., 5., 144., 30.),
            true,
            Style::Bar,
        ) {
            game.switch_seats();
        }
        if input.button(
            if game.auto_switch {
                "Autoswitch: on"
            } else {
                "Autoswitch: off"
            },
            Rect::new(width - 536., 5., 210., 30.),
            true,
            Style::Bar,
        ) {
            game.set_auto_switch(!game.auto_switch);
        }
    }
    // Two-player bars have no room for the button; the key still works.
    if game.view.subgame > 0
        && ((!game.two_player
            && input.button(
                if game.view.peeking {
                    "Subgame  (P)"
                } else {
                    "Parent  (P)"
                },
                Rect::new(width - 476., 5., 150., 30.),
                true,
                Style::Bar,
            ))
            || (input.keys && !ctrl && gfx::key_pressed(KeyCode::P)))
    {
        game.toggle_peek();
    }
    let undo = input.button(
        "Undo  (Ctrl+Z)",
        Rect::new(width - 316., 5., 150., 30.),
        game.can_undo(),
        Style::Bar,
    ) || (input.keys && ctrl && gfx::key_pressed(KeyCode::Z) && game.can_undo());
    if input.button(
        "Setup  (Esc)",
        Rect::new(width - 156., 5., 140., 30.),
        true,
        Style::Bar,
    ) {
        *menu = true;
    }
    if undo {
        game.undo();
    }
    undo
}

#[derive(Clone, Copy)]
struct TableViewport {
    layout: Layout,
    vis: Rect,
    zoom: f32,
}

fn table(
    game: &mut Game,
    real: &Input,
    art: &Art,
    view: &mut View,
    menu: &mut bool,
    viewport: TableViewport,
) {
    let viewer = game.human;
    draw_table(game, real, art, view, menu, viewport);
    if game.human != viewer {
        // Discard private hover/zoom state and redraw the entire frame before
        // presenting a new seat. No second action can fire during that redraw.
        *view = View {
            tab: view.tab,
            ..View::default()
        };
        draw_table(game, &Input::blocked(), art, view, menu, viewport);
    }
}

fn draw_table(
    game: &mut Game,
    real: &Input,
    art: &Art,
    view: &mut View,
    menu: &mut bool,
    viewport: TableViewport,
) {
    view.zoom = None;
    view.tooltip = None;
    view.tooltip_icons = TooltipIcons::None;
    let TableViewport {
        mut layout,
        vis,
        zoom,
    } = viewport;
    view.suggested_card = match game.hint {
        Hint::Ready(i) => game
            .view
            .decision
            .as_ref()
            .and_then(|d| d.options.get(i))
            .and_then(|o| o.card),
        _ => None,
    };
    let grid = layout.fit_hand(
        game.view.players[private_owner(game)].hand.len(),
        !game.two_player && game.view.subgame == 0 && game.saved,
    );
    let layout = &layout;
    auto_popup(game, view, layout.mobile());
    let focus = view.take_hint_focus(game.hint, real);
    let blocked = Input::blocked();
    // A card opened full size takes the next click, which only closes it.
    let pinned = view.pinned.is_some();
    if pinned && (real.click || (!real.touch && real.right_click)) {
        view.pinned = None;
    }
    let modal = pinned || tooltip_blocks_input(view, real);
    let real = if modal { &blocked } else { real };
    let steps_before = game.steps();
    let popup_before = view.popup;
    let safe_before = view.safe;
    let safe_was_pinned = view.safe_pinned;
    let popup = view.popup.is_some();
    let safe_hover = view.safe.is_some_and(|(player, anchor)| {
        view.safe_pinned
            || anchor.contains(real.mouse)
            || safe_popup_rect(anchor, game.view.players[player].safe.len(), layout.size.x)
                .contains(real.mouse)
    });
    // A popup covers the table but leaves the choice panel and top bar live,
    // except where it has been dragged over them. Its rect is last frame's:
    // the popup is drawn last, on top.
    let over_popup =
        popup && (view.popup_dragged || view.popup_rect.is_some_and(|r| r.contains(real.mouse)));
    let under_popup = Input {
        keys: real.keys,
        ..Input::blocked()
    };
    let expanded = view.expanded;
    let choosing = view.choice_open && !expanded;
    let live = if safe_hover || expanded || choosing {
        &blocked
    } else if over_popup {
        &under_popup
    } else {
        real
    };
    let input = if popup { &blocked } else { live };
    table_background(art, layout.size);
    if layout.mobile_landscape() {
        for y in [layout.own_y - 4., layout.hand.y - 4.] {
            draw_line(
                layout.hand.x,
                y,
                layout.mobile_summary(false).x - 8.,
                y,
                1.,
                pal().line,
            );
        }
    }
    let rival = 1 - game.human;
    board(game, rival, layout.opp_y, input, art, view, layout);
    if layout.mobile() {
        mobile::middle(game, input, art, view, layout);
    } else {
        middle(game, input, art, view, layout.middle);
    }
    board(game, game.human, layout.own_y, input, art, view, layout);
    hand(game, input, art, view, layout.hand, grid, focus.is_some());
    view.highlight = None;
    if layout.mobile() {
        mobile::action_bar(game, live, view, layout.choices);
    } else {
        choices(game, live, art, view, layout.choices, focus);
    }
    let undo = if layout.mobile() {
        mobile::top_bar(game, live, view, menu, layout)
    } else {
        top_bar(game, live, menu, layout.size.x)
    };
    let side_input = if expanded {
        real
    } else if view.expanded {
        // The mobile top bar just opened the log. Its tap is outside the
        // overlay and would immediately dismiss it.
        &blocked
    } else {
        input
    };
    side(game, side_input, art, view, layout);
    if undo {
        let log = view.log.take();
        *view = View {
            log,
            tab: view.tab,
            ..View::default()
        };
    }
    if choosing && view.choice_open {
        mobile::choice_window(game, real, art, view, vis, focus);
    } else if popup && !expanded {
        popup_window(game, real, art, view, layout);
    } else if !expanded {
        safe_popup(game, real, art, view, safe_was_pinned, layout.size.x);
    }
    if let Some(index) = view.clicked_achievement.take()
        && game.steps() == steps_before
        && !undo
    {
        play_option(game, view, index);
    }
    // On touch, tapping or long-pressing an info-only item (special achievement,
    // Decree, score bonuses, hidden back) pins its tooltip.
    if real.touch
        && (real.click || real.right_click)
        && let Some(text) = view.tooltip.clone()
        && view.pinned.is_none()
        && view.popup == popup_before
        && view.safe == safe_before
        && view.clicked_card.is_none()
        && game.steps() == steps_before
        && !*menu
    {
        view.pinned_tooltip = Some((text, view.tooltip_icons.clone(), real.mouse));
    }
    if view.zoom.is_some() {
        zoom_overlay(art, view, real, layout.size);
    } else {
        tooltip(art, view, real, vis, zoom);
    }
    pinned_card(art, view, vis, zoom);
}

/// A card is inspected independently of the table, even if the table
/// was already zoomed and panned when the card opened.
struct PinnedCard {
    id: FaceId,
    touch: bool,
    zoom: f32,
    pan_px: Vec2,
    art: Art,
}

impl PinnedCard {
    fn new(id: FaceId, touch: bool) -> Self {
        Self {
            id,
            touch,
            zoom: 1.,
            pan_px: Vec2::ZERO,
            art: Art::default(),
        }
    }

    /// Consume the gestures before either the table or its scroll panels see them.
    fn gestures(&mut self, touch: &mut gfx::TouchFrame, screen: Vec2) {
        if let Some((center, delta, scale)) = touch.pinch.take() {
            // Keep the point under the previous pinch center under the new one.
            let anchor = center - screen / 2.;
            let next = (self.zoom * scale).clamp(1., MAX_ZOOM);
            self.pan_px = anchor + (self.pan_px + delta - anchor) * (next / self.zoom);
            if next != self.zoom {
                self.art.titles.get_mut().clear();
                self.art.layouts.get_mut().clear();
            }
            self.zoom = next;
        }
        if let Some((_, delta)) = touch.drag.take() {
            self.pan_px += delta;
        }
    }

    fn rect(&mut self, vis: Rect, density: f32, table_zoom: f32) -> Rect {
        let width = if self.touch {
            (vis.w * 0.94).min(vis.h * 0.82 * CARD_W / CARD_H)
        } else {
            700. / table_zoom
        };
        let size = vec2(width, width * CARD_H / CARD_W) * self.zoom;
        // Center axes that still fit. On the others stop at the card edge.
        let limit = ((size - vec2(vis.w, vis.h)) * (density / 2.)).max(Vec2::ZERO);
        self.pan_px = self.pan_px.clamp(-limit, limit);
        let corner = vis.center() + self.pan_px / density - size / 2.;
        Rect::new(corner.x, corner.y, size.x, size.y)
    }
}

fn pinned_card(art: &Art, view: &mut View, vis: Rect, zoom: f32) {
    let Some(card) = &mut view.pinned else {
        return;
    };
    draw_rectangle(vis.x, vis.y, vis.w, vis.h, pal().scrim);
    gfx::cover("pinned", vis);
    let r = card.rect(vis, art.density, zoom);
    let s = r.w / 700.;
    rrect(
        Rect::new(r.x + 6. * s, r.y + 9. * s, r.w, r.h),
        23. * s,
        pal().card_shadow,
    );
    // Reuse the same raster artwork throughout a pinch. Text is typeset
    // at the displayed size, with only the current layout kept in memory.
    card.art
        .begin_frame(art.density, art.martian_internet_printed);
    PX.set(art.density / card.zoom);
    card.art.draw_full(card.id, r);
    PX.set(art.density);
    if card.zoom <= 1.01 {
        let (hint, font) = if card.touch {
            ("Pinch to zoom · Tap to close", vis.w.min(vis.h) * 0.034)
        } else {
            ("Click anywhere to close", 15. / zoom)
        };
        centered(
            hint,
            vis.center().x,
            r.bottom() + font * 1.9,
            font,
            pal().ink,
            false,
        );
    }
}

// ------------------------------------------------------------------- setup

/// A setup text field in the table's style around a real egui text edit:
/// caret, mouse selection, arrow keys and the clipboard all work. When
/// empty and unfocused, draws `placeholder` in muted ink.
fn field_with_placeholder(id: &str, text: &mut String, placeholder: &str, r: Rect) {
    let focused = gfx::has_focus(id);
    boxed(
        r,
        5.,
        pal().table,
        if focused { pal().accent } else { pal().line },
    );
    if focused {
        boxed(inset(r, 1.), 4., pal().table, pal().accent);
    }
    gfx::text_field(id, text, inset(r, 2.), 17., pal().ink);
    if text.is_empty() && !focused && !placeholder.is_empty() {
        label(placeholder, r.x + 12., r.y + r.h / 2. + 6., 15., pal().dim);
    }
}

struct SetupFields {
    seed: String,
    strength_drag: bool,
}

enum SetupAction {
    Start { resume: bool },
    Return,
}

/// Interactive AI strength slider: 0..=1,410 calibrated Elo on the left, then
/// a high-simulation tail (`1,410+`) up to 32,768 simulations. It snaps to
/// stops that each play differently ([`strength::from_slider`]).
fn strength_slider(
    settings: &mut Settings,
    input: &Input,
    dragging: &mut bool,
    x: f32,
    top: f32,
    full: f32,
) {
    let track = Rect::new(x + 8., top + 11., full - 16., 6.);
    let hit = Rect::new(x, top, full, 28.);
    if input.press && hit.contains(input.mouse) {
        *dragging = true;
    }
    if !input.held {
        *dragging = false;
    }
    if *dragging {
        let t = ((input.mouse.x - track.x) / track.w).clamp(0.0, 1.0);
        (settings.elo, settings.sims, settings.temperature) = strength::from_slider(t);
        gfx::drop_focus();
        gfx::claim_touch_drag();
        gfx::cursor(CursorIcon::Grabbing);
    } else if hit.contains(input.mouse) {
        gfx::cursor(CursorIcon::Grab);
    }
    // Over the slider, the arrow keys move one stop (text fields keep theirs).
    if (*dragging || hit.contains(input.mouse))
        && !gfx::has_focus("seed")
        && !gfx::has_focus("resume")
    {
        let steps = isize::from(gfx::key_pressed(KeyCode::ArrowRight))
            - isize::from(gfx::key_pressed(KeyCode::ArrowLeft));
        if steps != 0 {
            (settings.elo, settings.sims, settings.temperature) =
                strength::step(settings.sims, settings.temperature, steps);
        }
    }

    let t = strength::to_slider(settings.sims, settings.temperature);
    let split_x = track.x + track.w * strength::SLIDER_CALIBRATED_SPLIT;
    let thumb_x = track.x + track.w * t;
    let cy = track.center().y;

    // Base track, with a subtle visual distinction on the uncalibrated tail.
    boxed(track, 3., pal().strip, pal().line);
    let tail_w = (track.right() - split_x - 1.).max(0.);
    if tail_w > 0. {
        draw_rectangle(split_x, track.y + 1., tail_w, track.h - 2., pal().table);
    }
    // Filled portion up to the thumb.
    let fill_w = (thumb_x - track.x).max(0.);
    if fill_w > 0. {
        rrect(
            Rect::new(track.x, track.y, fill_w, track.h),
            3.,
            pal().accent,
        );
    }
    // Landmark tick marks under the track.
    let greedy_t = (strength::GREEDY_ELO as f32 / strength::MAX_ELO as f32)
        * strength::SLIDER_CALIBRATED_SPLIT;
    let ticks: [(f32, &str, i8); 4] = [
        (0.0, "0 (Random)", -1),
        (greedy_t, "860 (Policy)", 0),
        (strength::SLIDER_CALIBRATED_SPLIT, "1,410", 0),
        (1.0, if full < 430. { "32k" } else { "32k sims" }, 1),
    ];
    for (pos, text, align) in ticks {
        let tx = track.x + track.w * pos;
        let tick_h = if pos == strength::SLIDER_CALIBRATED_SPLIT {
            10.
        } else {
            6.
        };
        draw_line(
            tx,
            track.bottom() + 2.,
            tx,
            track.bottom() + 2. + tick_h,
            1.,
            if pos == strength::SLIDER_CALIBRATED_SPLIT {
                pal().accent
            } else {
                pal().line
            },
        );
        let tw = measure(text, 12., false);
        let lx = match align {
            -1 => tx,
            1 => tx - tw,
            _ => tx - tw / 2.,
        };
        label(text, lx, track.bottom() + 22., 12., pal().muted);
    }
    // Draggable thumb.
    let active = *dragging || hit.contains(input.mouse);
    draw_circle(
        thumb_x,
        cy,
        if active { 10. } else { 9. },
        pal().primary.edge,
    );
    draw_circle(
        thumb_x,
        cy,
        if active { 8. } else { 7. },
        if active {
            pal().primary_hover
        } else {
            pal().primary.fill
        },
    );
}

const SETUP_H: f32 = 910.;
const SETUP_MAX_W: f32 = 752.;

/// On a landscape phone, place preferences and saves alongside the new
/// game controls so both columns remain usable at the fit-to-screen scale.
fn setup_layout(window: Vec2) -> (Vec2, Rect) {
    let aspect = (window.x / window.y.max(1.)).clamp(0.4, 4.);
    let split = aspect >= 1.3 && (window.x < 1024. || window.y < 600.);
    let (panel_h, min_w, max_w, margin) = if split {
        (504., 916., 1112., 10.)
    } else {
        (SETUP_H, 436., SETUP_MAX_W, (24. * aspect).clamp(12., 24.))
    };
    let h = (panel_h + 2. * margin).max(min_w / aspect);
    let size = vec2(h * aspect, h);
    let w = (size.x - 16.).min(max_w);
    let panel = Rect::new((size.x - w) / 2., (h - panel_h) / 2., w, panel_h);
    (size, panel)
}

fn setup(
    settings: &mut Settings,
    input: &Input,
    fields: &mut SetupFields,
    has_game: bool,
    busy: bool,
    error: &str,
    panel: Rect,
) -> Option<SetupAction> {
    let split = panel.w > SETUP_MAX_W;
    let padding = if split {
        16.
    } else {
        (panel.w / 24.).clamp(16., 32.)
    };
    let x = panel.x + padding;
    let full = if split {
        panel.w / 2. - 2. * padding
    } else {
        panel.w - 2. * padding
    };
    let compact = split || full < 480.;
    let caption = if split { 18. } else { 14. };
    let detail = if split { 16. } else { 13. };
    let button = |text: &str, rect, enabled, style| {
        input.button_sized(text, rect, enabled, style, if split { 19. } else { 16. })
    };
    let button_h = 44.;
    let section_h = button_h + 30.;
    let second_row = button_h + 6.;
    draw_rectangle(panel.x + 4., panel.y + 6., panel.w, panel.h, pal().shadow);
    boxed(panel, 10., pal().paper, pal().line);
    draw_rectangle(panel.x + 4., panel.y + 4., panel.w - 8., 52., pal().bar);
    draw_line(
        panel.x + 4.,
        panel.y + 56.,
        panel.right() - 4.,
        panel.y + 56.,
        1.,
        pal().line,
    );
    brand(panel.x + 28., panel.y + 14., 28.);
    title("INARI", panel.x + 66., panel.y + 38., 24., pal().bar_accent);
    draw_str(
        "Setup",
        panel.x + 160.,
        panel.y + 37.,
        18.,
        pal().bar_ink,
        false,
    );
    if has_game
        && button(
            if compact {
                "Back to game"
            } else {
                "Back to game  (Esc)"
            },
            if compact {
                Rect::new(panel.right() - 154., panel.y + 10., 140., 40.)
            } else {
                Rect::new(panel.right() - 198., panel.y + 10., 184., 40.)
            },
            true,
            Style::Bar,
        )
    {
        return Some(SetupAction::Return);
    }

    let mut y = panel.y + 68.;
    let style = |on: bool| if on { Style::Primary } else { Style::Secondary };

    // Theme (applies live to both the table and setup).
    label("Theme", x, y + 14., caption, pal().muted);
    let top = y + 22.;
    let half = (full - 12.) / 2.;
    for (i, theme) in Theme::ALL.into_iter().enumerate() {
        if button(
            theme.name(),
            Rect::new(
                x + (i % 2) as f32 * (half + 12.),
                top + (i / 2) as f32 * second_row,
                half,
                button_h,
            ),
            true,
            style(settings.theme == theme),
        ) {
            settings.theme = theme;
        }
    }
    y += section_h + second_row;

    label("Assistance", x, y + 14., caption, pal().muted);
    for (i, (name, enabled)) in [
        ("Card tracking", &mut settings.tracking),
        ("Hints", &mut settings.hints),
    ]
    .into_iter()
    .enumerate()
    {
        if button(
            &format!("{name}: {}", if *enabled { "on" } else { "off" }),
            Rect::new(x + i as f32 * (half + 12.), y + 22., half, button_h),
            true,
            style(*enabled),
        ) {
            *enabled = !*enabled;
        }
    }
    y += section_h;

    let prefs_x = x;
    let x = if split {
        let divider = panel.center().x;
        draw_line(
            divider,
            panel.y + 68.,
            divider,
            panel.bottom() - 14.,
            1.,
            pal().wire,
        );
        y = panel.y + 68.;
        divider + padding
    } else {
        draw_line(x, y, x + full, y, 1., pal().wire);
        y += 18.;
        caps("NEW GAME", x, y + 4., 12.);
        y += 14.;
        x
    };
    let mode_y = y;
    let pair_w = if split { (half - 6.) / 2. } else { half };
    let pair_step = if split { pair_w + 6. } else { half + 12. };
    // Mode.
    label("Mode", x, y + 14., caption, pal().muted);
    let top = y + 22.;
    for (i, (name, two_player)) in [("vs AI", false), ("2-player", true)]
        .into_iter()
        .enumerate()
    {
        if button(
            name,
            Rect::new(x + i as f32 * pair_step, top, pair_w, button_h),
            true,
            style(settings.two_player == two_player),
        ) {
            settings.two_player = two_player;
            fields.strength_drag = false;
            gfx::drop_focus();
        }
    }
    y += section_h;

    // Expansions: Random (default, uniform over 32 modes) or manual picks.
    label("Expansions", x, y + 14., caption, pal().muted);
    let exp_note = if settings.random_expansions {
        "Random set".to_owned()
    } else if compact {
        "Base always included".to_owned()
    } else {
        super::engine::mode_name(settings.expansions())
    };
    label(
        &exp_note,
        x + full - measure(&exp_note, detail, false),
        y + 14.,
        detail,
        pal().muted,
    );
    let top = y + 22.;
    let exp_pitch = (full + 6.) / 3.;
    let expansion_rect = |i: usize| {
        Rect::new(
            x + (i % 3) as f32 * exp_pitch,
            top + (i / 3) as f32 * second_row,
            exp_pitch - 6.,
            button_h,
        )
    };
    if button(
        "Random",
        expansion_rect(0),
        true,
        style(settings.random_expansions),
    ) {
        settings.random_expansions = !settings.random_expansions;
    }
    let manual_flags = [
        ("Echoes", settings.echoes),
        ("Figures", settings.figures),
        ("Cities", settings.cities),
        ("Unseen", settings.unseen),
        ("Artifacts", settings.artifacts),
    ];
    let mut clicked_expansion = None;
    for (i, (name, enabled)) in manual_flags.into_iter().enumerate() {
        let on = !settings.random_expansions && enabled;
        if button(name, expansion_rect(i + 1), true, style(on)) {
            clicked_expansion = Some(i);
        }
    }
    if let Some(idx) = clicked_expansion {
        if settings.random_expansions {
            settings.random_expansions = false;
            settings.echoes = false;
            settings.figures = false;
            settings.cities = false;
            settings.unseen = false;
            settings.artifacts = false;
        }
        let target = match idx {
            0 => &mut settings.echoes,
            1 => &mut settings.figures,
            2 => &mut settings.cities,
            3 => &mut settings.unseen,
            _ => &mut settings.artifacts,
        };
        *target = !*target;
    }
    y += section_h + second_row;

    // Landscape fits the seat controls on the same line as Mode.
    let (seat_x, seat_y) = if split {
        (x + half + 12., mode_y)
    } else {
        (x, y)
    };
    label(
        if settings.two_player {
            "Starting view"
        } else {
            "Your seat"
        },
        seat_x,
        seat_y + 14.,
        caption,
        pal().muted,
    );
    let top = seat_y + 22.;
    for i in 0..2 {
        if button(
            &format!("Player {}", i + 1),
            Rect::new(seat_x + i as f32 * pair_step, top, pair_w, button_h),
            true,
            style(settings.human == i),
        ) {
            settings.human = i;
        }
    }
    if !split {
        y += section_h;
    }

    // AI strength slider (or seat switching in 2-player mode).
    if settings.two_player {
        label("Seat switching", x, y + 14., caption, pal().muted);
        let top = y + 22.;
        if button(
            if settings.auto_switch {
                "Autoswitch: on"
            } else {
                "Autoswitch: off"
            },
            Rect::new(x, top, half, button_h),
            true,
            Style::Primary,
        ) {
            settings.auto_switch = !settings.auto_switch;
        }
    } else {
        label("AI strength", x, y + 14., caption, pal().muted);
        let note = strength::readout(settings.elo, settings.sims, settings.temperature);
        let font = if split { 16. } else { 14. };
        let space = full - measure("AI strength", caption, false) - 12.;
        let note = if measure(&note, font, true) <= space {
            note
        } else if settings.elo.is_none() && settings.sims > 0 {
            format!("{} sims per move", settings.sims)
        } else {
            shorten(&note, space, font)
        };
        heading(
            &note,
            x + full - measure(&note, font, true),
            y + 14.,
            font,
            pal().accent,
        );
        strength_slider(settings, input, &mut fields.strength_drag, x, y + 20., full);
    }
    y += 76.;

    // Align the two fields and their actions in the split layout.
    let seed_y = y;
    label("Seed", x, y + 14., caption, pal().muted);
    let seed_hint = if split {
        "Leave blank for random"
    } else {
        "optional — leave blank for random"
    };
    label(
        seed_hint,
        x + full - measure(seed_hint, detail, false),
        y + 14.,
        detail,
        pal().muted,
    );
    let top = y + 22.;
    let roll_w = 100.;
    field_with_placeholder(
        "seed",
        &mut fields.seed,
        "Random",
        Rect::new(x, top, full - roll_w - 10., button_h),
    );
    if button(
        "Roll",
        Rect::new(x + full - roll_w, top, roll_w, button_h),
        true,
        Style::Secondary,
    ) {
        let prev = parse_optional_seed(&fields.seed).ok().flatten();
        fields.seed = fresh_seed(prev).to_string();
        gfx::drop_focus();
    }
    let seed = parse_optional_seed(&fields.seed);
    y += section_h;

    // Validation or status message.
    if let Err(message) = &seed {
        wrapped(message, Rect::new(x, y, full, 24.), 14., pal().error);
    } else if !error.is_empty() {
        wrapped(error, Rect::new(x, y, full, 24.), 14., pal().error);
    }
    y += 28.;

    // Start new game (uses Mode, Expansions, Seat, AI strength, Seed above).
    let start_y = y;
    let start_h = 48.;
    if button(
        "Start new game",
        Rect::new(x, y, full, start_h),
        !busy && seed.is_ok(),
        Style::Primary,
    ) {
        return Some(SetupAction::Start { resume: false });
    }
    y += start_h + 14.;

    // Saved games are independent of new game settings.
    let x = prefs_x;
    if split {
        y = seed_y - 36.;
    }
    draw_line(x, y, x + full, y, 1., pal().wire);
    y += if split { 36. } else { 18. };
    label(
        if split {
            "Saved game"
        } else if compact {
            "Resume saved game"
        } else if cfg!(target_arch = "wasm32") {
            "Resume saved game (browser autosave, or drop .txt)"
        } else {
            "Resume saved game (.txt — or drop a file)"
        },
        x,
        y + 14.,
        caption,
        pal().muted,
    );
    if split {
        let note = if cfg!(target_arch = "wasm32") {
            "Browser autosave or drop a .txt file"
        } else {
            "Enter a path or drop a .txt file"
        };
        label(
            note,
            x + full - measure(note, detail, false),
            y + 14.,
            detail,
            pal().muted,
        );
    }
    let top = y + 22.;
    let load = if split {
        Rect::new(x, start_y, full, start_h)
    } else {
        Rect::new(x + full - 100., top, 100., button_h)
    };
    let field_w = if split { full } else { full - load.w - 10. };
    field_with_placeholder(
        "resume",
        &mut settings.resume,
        if cfg!(target_arch = "wasm32") {
            "No saved game yet"
        } else {
            "Path to saved game"
        },
        Rect::new(x, top, field_w, button_h),
    );
    if button(
        if split { "Load saved game" } else { "Load" },
        load,
        !busy && !settings.resume.trim().is_empty(),
        Style::Secondary,
    ) {
        return Some(SetupAction::Start { resume: true });
    }
    None
}

/// Maximum camera zoom multiplier over the fit-to-window scale.
const MAX_ZOOM: f32 = 5.0;

/// In-app camera for pinch-to-zoom and panning over the current layout.
/// Keeps text and procedural sprites crisp at any zoom level.
struct Camera {
    size: Vec2,
    zoom: f32,
    pan: Vec2,
    art_density: f32,
    panning: bool,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            size: vec2(W, H),
            zoom: 1.0,
            pan: Vec2::ZERO,
            art_density: 0.0,
            panning: false,
        }
    }
}
impl Camera {
    fn fit_density(&self, px_size: Vec2) -> f32 {
        (px_size.x / self.size.x)
            .min(px_size.y / self.size.y)
            .max(0.1)
    }
    fn zoomed(&self) -> bool {
        self.zoom > 1.01
    }
    fn reset(&mut self) {
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
        self.panning = false;
    }
    fn clamp_pan(&mut self, px_size: Vec2) {
        if self.zoom <= 1.001 {
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
            return;
        }
        let d = self.fit_density(px_size) * self.zoom;
        let vis = px_size / d;
        let max_pan = ((self.size - vis) / 2.).max(Vec2::ZERO);
        self.pan = self.pan.clamp(-max_pan, max_pan);
    }
    /// Applies a pinch/zoom gesture in physical pixels, keeping the table point
    /// under `center_px - pan_px` anchored at `center_px`.
    fn apply_pinch(&mut self, px_size: Vec2, center_px: Vec2, pan_px: Vec2, scale: f32) {
        let fit = self.fit_density(px_size);
        let z0 = self.zoom;
        let z1 = (z0 * scale).clamp(1.0, MAX_ZOOM);
        let d0 = fit * z0;
        let d1 = fit * z1;
        let half = px_size / 2.;
        let prev_center = center_px - pan_px;
        self.pan += (center_px - half) / d1 - (prev_center - half) / d0;
        self.zoom = z1;
        self.clamp_pan(px_size);
    }
    fn apply_pan(&mut self, px_size: Vec2, delta_canvas: Vec2) {
        self.pan += delta_canvas;
        self.clamp_pan(px_size);
    }
    /// Scales the canvas to fit the window at the current zoom and returns
    /// `(origin, visible_rect)` in points.
    fn fit(&mut self, ctx: &egui::Context) -> (Vec2, Rect) {
        let density = ctx.pixels_per_point();
        let screen = ctx.content_rect();
        let px_size = screen.size() * density;
        self.clamp_pan(px_size);
        let wanted = self.fit_density(px_size) * self.zoom;
        if (wanted - density).abs() > 1e-4 {
            // Applies from the next frame, which egui paints at once.
            ctx.set_pixels_per_point(wanted);
        }
        let max_pan_now = ((self.size - screen.size()) / 2.).max(Vec2::ZERO);
        let pan_now = self.pan.clamp(-max_pan_now, max_pan_now);
        let origin = screen.min.to_vec2() + (screen.size() - self.size) / 2. + pan_now;
        let vis = Rect::new(
            screen.min.x - origin.x,
            screen.min.y - origin.y,
            screen.width(),
            screen.height(),
        );
        (origin, vis)
    }
    /// Density to pass to `Art::begin_frame`: held steady during active
    /// pinching so frames stay smooth, then updated once the pinch settles.
    fn art_density(&mut self, current_density: f32, pinching: bool) -> f32 {
        if self.art_density <= 0. || !pinching {
            self.art_density = current_density;
        }
        self.art_density
    }
}

fn zoom_reset_rect(zoom: f32, vis: Rect) -> Rect {
    let inv = 1. / zoom.max(1.);
    let (w, h, m) = (118. * inv, 34. * inv, 12. * inv);
    Rect::new(vis.right() - w - m, vis.bottom() - h - m, w, h)
}

fn zoom_reset_pill(zoom: f32, vis: Rect, input: &Input) -> bool {
    let inv = 1. / zoom.max(1.);
    let r = zoom_reset_rect(zoom, vis);
    gfx::cover("zoom-reset", r);
    let hover = r.contains(input.mouse);
    let p = pal();
    let Control { fill, edge, ink } = if hover {
        Control {
            fill: p.primary_hover,
            ..p.primary
        }
    } else {
        p.primary
    };
    if hover {
        gfx::cursor(CursorIcon::PointingHand);
    }
    rrect(
        Rect::new(r.x + 2. * inv, r.y + 3. * inv, r.w, r.h),
        17. * inv,
        p.shadow,
    );
    rrect(r, 17. * inv, edge);
    rrect(inset(r, 1. * inv), 16. * inv, fill);
    let label = format!("{zoom:.1}×  Reset");
    let size = 14. * inv;
    centered(
        &label,
        r.center().x,
        r.y + r.h / 2. + size * 0.36,
        size,
        ink,
        true,
    );
    hover && input.click
}

/// The desktop/web app: the setup screen, then the table.
pub struct App {
    #[cfg(not(target_arch = "wasm32"))]
    options: Options,
    settings: Settings,
    fields: SetupFields,
    art: Art,
    game: Option<Game>,
    #[cfg(not(target_arch = "wasm32"))]
    opening: Option<std::sync::mpsc::Receiver<Result<Game, String>>>,
    #[cfg(target_arch = "wasm32")]
    opening_web: Option<(bool, Option<u64>)>,
    #[cfg(target_arch = "wasm32")]
    dropped_save: Arc<Mutex<Option<Result<String, String>>>>,
    menu: bool,
    error: String,
    view: View,
    camera: Camera,
    setup_camera: Camera,
    touch: gfx::TouchTracker,
    /// The theme egui's own widgets were last styled for.
    styled: Option<Theme>,
    #[cfg(not(target_arch = "wasm32"))]
    smoke_frames: usize,
    #[cfg(not(target_arch = "wasm32"))]
    smoke_chose: bool,
    #[cfg(not(target_arch = "wasm32"))]
    smoke_started: Instant,
    /// The smoke test's screenshot, once written: Ok(steps) or the error.
    #[cfg(not(target_arch = "wasm32"))]
    smoke_shot: Arc<Mutex<Option<Result<usize, String>>>>,
    #[cfg(not(target_arch = "wasm32"))]
    smoke_requested: bool,
    last_choice_count: usize,
    /// A game to open next frame: Some(resume).
    request: Option<bool>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, options: Options) -> Self {
        gfx::install_fonts(&cc.egui_ctx);
        // The table scales itself to the window; Ctrl+/- zoom would fight it.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        #[cfg(not(target_arch = "wasm32"))]
        if super::clipboard::is_wsl() {
            cc.egui_ctx.add_plugin(CopyThroughWindows);
        }
        let settings = options.settings.clone();
        let fields = SetupFields {
            seed: options.seed.map(|s| s.to_string()).unwrap_or_default(),
            strength_drag: false,
        };
        Self {
            request: options.start.then_some(options.resume),
            #[cfg(not(target_arch = "wasm32"))]
            smoke_chose: options.resume,
            #[cfg(not(target_arch = "wasm32"))]
            options,
            settings,
            fields,
            art: Art::default(),
            game: None,
            #[cfg(not(target_arch = "wasm32"))]
            opening: None,
            #[cfg(target_arch = "wasm32")]
            opening_web: None,
            #[cfg(target_arch = "wasm32")]
            dropped_save: Arc::default(),
            menu: true,
            error: String::new(),
            view: View::default(),
            camera: Camera::default(),
            setup_camera: Camera::default(),
            touch: gfx::TouchTracker::default(),
            styled: None,
            #[cfg(not(target_arch = "wasm32"))]
            smoke_frames: 0,
            #[cfg(not(target_arch = "wasm32"))]
            smoke_started: Instant::now(),
            #[cfg(not(target_arch = "wasm32"))]
            smoke_shot: Arc::default(),
            #[cfg(not(target_arch = "wasm32"))]
            smoke_requested: false,
            last_choice_count: 0,
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let pressed = |key| ctx.input(|i| i.key_pressed(key));
        #[cfg(not(target_arch = "wasm32"))]
        if pressed(KeyCode::F11) {
            let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen));
        }
        if pressed(KeyCode::Escape) {
            let view = &mut self.view;
            if !self.menu && view.pinned.is_some() {
                view.pinned = None;
            } else if !self.menu && view.pinned_tooltip.is_some() {
                view.pinned_tooltip = None;
            } else if !self.menu && view.choice_open {
                view.choice_open = false;
                view.card_options = None;
            } else if !self.menu && view.expanded {
                view.expanded = false;
            } else if !self.menu && view.safe.is_some() {
                view.safe = None;
                view.safe_pinned = false;
            } else if !self.menu && view.popup.is_some() {
                view.popup = None;
            } else if self.game.is_some() {
                self.menu = !self.menu;
                self.setup_camera.reset();
                self.fields.strength_drag = false;
                ctx.memory_mut(|m| m.stop_text_input());
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if pressed(KeyCode::F12) {
            let _ = std::fs::create_dir_all(DATA_DIR);
            let path = std::path::Path::new(DATA_DIR).join("screenshot.png");
            ctx.request_screenshot(move |image| {
                if let Err(e) = save_screenshot(&image, &path) {
                    eprintln!("Could not save screenshot: {e}");
                }
            });
        }
    }

    fn finish_open(&mut self, result: Result<Game, String>) {
        match result {
            Ok(g) => {
                let settings = &mut self.settings;
                settings.human = g.human;
                settings.two_player = g.two_player;
                if !settings.random_expansions {
                    settings.echoes = g.view.echoes;
                    settings.figures = g.view.figures;
                    settings.cities = g.view.cities;
                    settings.unseen = g.view.unseen;
                    settings.artifacts = g.view.artifacts;
                }
                settings.resume = g.path.to_string_lossy().into();
                self.error = settings.save().err().unwrap_or_default();
                self.game = Some(g);
                self.menu = false;
                self.camera.reset();
                self.fields.strength_drag = false;
                self.view = View::default();
            }
            Err(e) => {
                self.error = e;
                self.menu = true;
            }
        }
    }

    fn is_opening(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.opening.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.opening_web.is_some()
        }
    }

    /// Advances the game and its AI, and opens a requested game on a worker.
    fn update(&mut self) {
        #[cfg(target_arch = "wasm32")]
        if let Some(result) = self.dropped_save.lock().unwrap().take() {
            match result {
                Ok(name) => {
                    self.settings.resume = name;
                    self.error.clear();
                }
                Err(message) => self.error = message,
            }
        }
        if let Some(g) = &mut self.game {
            let settings = &self.settings;
            if g.tracking != settings.tracking {
                g.tracking = settings.tracking;
                self.view.deck_tab = DeckTab::Tracking;
                self.view.pinned = None;
            }
            if g.hints != settings.hints {
                g.hints = settings.hints;
                g.clear_hint();
                self.view.focus_hint = false;
            }
            if !self.menu && (g.sims != settings.sims || g.temperature != settings.temperature) {
                g.set_sims(settings.sims);
                g.set_temperature(settings.temperature);
                if let Err(message) = settings.save() {
                    self.error = message;
                }
            }
            g.tick(!self.menu);
            if g.steps() != self.last_choice_count {
                self.last_choice_count = g.steps();
                self.view.focus_hint = false;
                self.view.choices_page = 0;
                self.view.card_options = None;
            }
        }
        #[cfg(target_arch = "wasm32")]
        if let Some((resume, seed)) = self.opening_web.take() {
            let result = Game::open(&self.settings, resume, seed);
            self.finish_open(result);
        }
        // Load/replay on a worker too: long saves or slow disks never freeze the window.
        if let Some(resume) = self.request.take() {
            let seed = if resume {
                Ok(None)
            } else {
                parse_optional_seed(&self.fields.seed).map(|opt| {
                    Some(opt.unwrap_or_else(|| fresh_seed(self.game.as_ref().map(|g| g.seed))))
                })
            };
            match seed {
                Err(message) => self.error = message,
                Ok(seed) => {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        let s = self.settings.clone();
                        let (tx, rx) = std::sync::mpsc::channel();
                        match std::thread::Builder::new()
                            .name("play-app-load".into())
                            .spawn(move || {
                                let _ = tx.send(Game::open(&s, resume, seed));
                            }) {
                            Ok(_) => {
                                self.opening = Some(rx);
                                self.error = "Loading game and opponent...".into();
                            }
                            Err(e) => self.error = format!("Could not load game: {e}"),
                        }
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        // Defer one frame so the loading message paints before
                        // parsing the embedded network weights.
                        self.opening_web = Some((resume, seed));
                        self.error = "Loading game and opponent...".into();
                    }
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(rx) = &self.opening {
            match rx.try_recv() {
                Ok(result) => {
                    self.opening = None;
                    self.finish_open(result);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.opening = None;
                    self.error = "Game loader stopped unexpectedly.".into();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    fn setup_screen(&mut self, ctx: &egui::Context, input: &Input, panel: Rect) {
        #[cfg(not(target_arch = "wasm32"))]
        for file in ctx.input(|i| i.raw.dropped_files.clone()) {
            let path = file.path();
            if path.extension().is_some_and(|e| e == "json" || e == "txt") {
                self.settings.resume = path.to_string_lossy().into();
            }
        }
        #[cfg(target_arch = "wasm32")]
        for file in ctx.input(|i| i.raw.dropped_files.clone()) {
            let path = file.path().to_path_buf();
            if path.extension().is_some_and(|e| e == "json" || e == "txt") {
                let name = path.to_string_lossy().into_owned();
                let slot = self.dropped_save.clone();
                let repaint_ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let outcome = match file.bytes_async().await {
                        Ok(bytes) => match String::from_utf8(bytes) {
                            Ok(text) => {
                                super::session::store_dropped_save(&name, &text).map(|()| name)
                            }
                            Err(_) => Err("Dropped file is not valid UTF-8 text.".into()),
                        },
                        Err(err) => Err(format!("Could not read dropped file: {err}")),
                    };
                    *slot.lock().unwrap() = Some(outcome);
                    repaint_ctx.request_repaint();
                });
            }
        }
        let preferences = |s: &Settings| (s.theme, s.tracking, s.hints);
        let previous = preferences(&self.settings);
        let busy = self.is_opening() || self.game.as_ref().is_some_and(Game::thinking);
        table_background(&self.art, self.setup_camera.size);
        let action = setup(
            &mut self.settings,
            input,
            &mut self.fields,
            self.game.is_some(),
            busy,
            &self.error,
            panel,
        );
        // Remember display preferences even if no game is started.
        if preferences(&self.settings) != previous
            && let Err(message) = self.settings.save()
        {
            self.error = message;
        }
        match action {
            Some(SetupAction::Start { resume }) => self.request = Some(resume),
            Some(SetupAction::Return) => {
                self.menu = false;
                gfx::drop_focus();
            }
            None => {}
        }
    }

    /// `--smoke-test`: play to a human decision, save a screenshot, quit.
    #[cfg(not(target_arch = "wasm32"))]
    fn smoke(&mut self, ctx: &egui::Context) {
        let Some(path) = self.options.screenshot.clone() else {
            return;
        };
        ctx.request_repaint();
        if let Some(result) = self.smoke_shot.lock().unwrap().take() {
            match result {
                Ok(steps) => {
                    println!(
                        "Desktop smoke passed: {steps} saved choices, human decision ready, screenshot written."
                    );
                    std::process::exit(0);
                }
                Err(e) => {
                    eprintln!("Desktop smoke failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        if self.smoke_started.elapsed().as_secs() >= 30 {
            eprintln!(
                "Desktop smoke timed out: {}",
                self.game
                    .as_ref()
                    .and_then(|g| g.error.as_deref())
                    .unwrap_or(&self.error)
            );
            std::process::exit(1);
        }
        if self.menu && self.opening.is_none() && self.request.is_none() {
            eprintln!("Desktop smoke failed: {}", self.error);
            std::process::exit(1);
        }
        let Some(g) = &mut self.game else {
            return;
        };
        if self.menu || self.smoke_requested {
            return;
        }
        self.smoke_frames += 1;
        if g.human_turn() && (!self.smoke_chose || (g.two_player && g.steps() < 2)) {
            g.choose_option(0);
            self.smoke_chose = true;
            // This frame shows the state before the choice: capture a later one.
            self.smoke_frames = 0;
        }
        if self.smoke_frames > 5 && g.human_turn() && g.steps() >= 2 {
            self.smoke_requested = true;
            let steps = g.steps();
            let shot = self.smoke_shot.clone();
            ctx.request_screenshot(move |image| {
                let result = save_screenshot(&image, std::path::Path::new(&path)).map(|()| steps);
                *shot.lock().unwrap() = Some(result);
            });
        }
    }
}

/// Saves a captured frame as a PNG.
#[cfg(not(target_arch = "wasm32"))]
fn save_screenshot(image: &egui::ColorImage, path: &std::path::Path) -> Result<(), String> {
    let [w, h] = image.size;
    gfx::write_png(path, w, h, image.as_raw())
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Escape and a completed load can switch which camera fits this frame.
        self.keys(&ctx);
        self.update();
        let cur_density = ctx.pixels_per_point();
        let px_size = ctx.content_rect().size() * cur_density;
        let window = px_size / ctx.native_pixels_per_point().unwrap_or(1.);
        let deck_sets = self.game.as_ref().map_or(1, |g| g.view.supply.decks.len());
        let layout = Layout::new(window.round(), deck_sets);
        if layout.size != self.camera.size {
            self.view.popup_offset = Vec2::ZERO;
            self.view.popup_rect = None;
            self.view.focus_hint = self
                .game
                .as_ref()
                .is_some_and(|game| matches!(game.hint, Hint::Ready(_)));
            self.view.safe = None;
            self.view.pinned_tooltip = None;
            self.view.hand_drag = None;
            self.view.log_drag = None;
            self.view.log = None;
            self.art.clear_cache();
        }
        self.camera.size = layout.size;
        let menu = self.menu;
        let (setup_size, setup_panel) = setup_layout(window.round());
        let camera = if menu {
            self.setup_camera.size = setup_size;
            &mut self.setup_camera
        } else {
            &mut self.camera
        };
        let mut touch = self.touch.step(&ctx, px_size);
        if let Some(card) = &mut self.view.pinned {
            card.gestures(&mut touch, px_size);
        }
        let pinching = touch.multitouch || touch.pinch.is_some();
        if let Some((center_px, pan_px, scale)) = touch.pinch {
            camera.panning = false;
            camera.apply_pinch(px_size, center_px, pan_px, scale);
        }
        if touch.drag.is_none() || touch.multitouch || !camera.zoomed() {
            camera.panning = false;
        }
        // If a single-finger drag is already locked to camera panning, apply it
        // before drawing so the table moves with zero frame latency.
        if camera.panning
            && let Some((_, delta_px)) = touch.drag
        {
            camera.apply_pan(px_size, delta_px / cur_density.max(0.01));
        }
        let (origin, vis) = camera.fit(&ctx);
        THEME.set(self.settings.theme);
        if self.styled != Some(self.settings.theme) {
            gfx::apply_theme(&ctx, pal());
            self.styled = Some(self.settings.theme);
        }
        gfx::begin(&ctx, origin, touch, camera.panning);
        // A match shows the rule it plays; new matches play the printed one.
        let martian_internet_printed = self
            .game
            .as_ref()
            .is_none_or(|g| g.view.martian_internet_printed);
        let art_density = camera.art_density(cur_density, pinching);
        self.art.begin_frame(art_density, martian_internet_printed);
        let real_input = Input::read(camera.zoomed());
        // A tap dismissing a card must not also reset the table underneath.
        let show_reset = self.view.pinned.is_none() && camera.zoomed();
        let over_zoom_pill =
            show_reset && zoom_reset_rect(camera.zoom, vis).contains(real_input.mouse);
        let blocked = Input::blocked();
        let input = if over_zoom_pill {
            &blocked
        } else {
            &real_input
        };
        if self.menu {
            self.setup_screen(&ctx, input, setup_panel);
        } else if let Some(g) = &mut self.game {
            table(
                g,
                input,
                &self.art,
                &mut self.view,
                &mut self.menu,
                TableViewport {
                    layout,
                    vis,
                    zoom: self.camera.zoom,
                },
            );
            let settings = &mut self.settings;
            if g.two_player && (settings.human != g.human || settings.auto_switch != g.auto_switch)
            {
                settings.human = g.human;
                settings.auto_switch = g.auto_switch;
                if let Err(message) = settings.save() {
                    self.error = message;
                }
            }
        }
        let camera = if menu {
            &mut self.setup_camera
        } else {
            &mut self.camera
        };
        if show_reset
            && self.view.pinned.is_none()
            && zoom_reset_pill(camera.zoom, vis, &real_input)
        {
            camera.reset();
            ctx.request_repaint();
        }
        let (animating, drag_claimed) = gfx::end();
        let mut panned_now = false;
        if !camera.panning
            && !drag_claimed
            && camera.zoomed()
            && !touch.multitouch
            && let Some((_, delta_px)) = touch.drag
        {
            camera.panning = true;
            camera.apply_pan(px_size, delta_px / cur_density.max(0.01));
            panned_now = true;
        }
        if self.menu != menu {
            self.setup_camera.reset();
            ctx.request_repaint();
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.smoke(&ctx);
        // egui paints again on any input. Between inputs, keep painting only
        // while something moves by itself: the AI, a load, a pulsing glow.
        let busy = self.is_opening()
            || self.request.is_some()
            || self.game.as_ref().is_some_and(Game::waiting_on_ai);
        if touch.clear_hover_next || panned_now {
            ctx.request_repaint();
        } else if let Some(wait) = touch.repaint_in {
            ctx.request_repaint_after(Duration::from_secs_f64(wait));
        }
        #[cfg(target_arch = "wasm32")]
        if busy {
            ctx.request_repaint();
        } else if animating {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if animating || busy {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let c = pal().backdrop;
        egui::Color32::from(c).to_normalized_gamma_f32()
    }
}

/// WSL's X11 clipboard bridge drops text copied from the window: send each
/// copy (Ctrl+C on a selection) to the Windows clipboard instead.
///
/// A plugin, so it runs at the end of egui's pass: selected labels copy
/// there, after the app's own code. Plugins run in the order they are
/// added, and egui adds its label selection before the app can add this.
#[cfg(not(target_arch = "wasm32"))]
struct CopyThroughWindows;

#[cfg(not(target_arch = "wasm32"))]
impl egui::Plugin for CopyThroughWindows {
    fn debug_name(&self) -> &'static str {
        "copy-through-windows"
    }

    fn on_end_pass(&mut self, ui: &mut egui::Ui) {
        let mut copies = Vec::new();
        ui.ctx().output_mut(|o| {
            o.commands.retain(|command| match command {
                egui::OutputCommand::CopyText(text) => {
                    copies.push(text.clone());
                    false
                }
                _ => true,
            });
        });
        for text in copies {
            std::thread::spawn(move || {
                if let Err(e) = super::clipboard::copy_windows(&text) {
                    eprintln!("{e}");
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::faces::by_code;
    use super::super::table::Secret;
    use super::*;

    #[test]
    fn resizing_invalidates_a_pinned_layout_before_a_matching_pixel_width_preview() {
        let original_density = PX.get();
        let mut art = Art::default();
        let id = by_code("B097").unwrap();
        art.begin_frame(0.75, false);
        let pinned_pixels = phys(700.);
        art.layouts.get_mut().insert(
            (id, 700f32.to_bits()),
            FxLayout {
                size: 8.8 * 700. / CARD_W,
                items: Vec::new(),
            },
        );

        // Resizing from 1380x720 to 1840x960 makes the hover preview's
        // physical width equal to the old pinned card's physical width.
        art.begin_frame(1., false);
        assert_eq!(phys(525.), pinned_pixels);
        assert!(art.layouts.get_mut().is_empty());
        let preview = art
            .layouts
            .get_mut()
            .entry((id, 525f32.to_bits()))
            .or_insert_with(|| FxLayout {
                size: 8.8 * 525. / CARD_W,
                items: Vec::new(),
            });
        assert_eq!(preview.size, 22.);

        // A static frame must keep its cached layout.
        art.begin_frame(1., false);
        assert_eq!(art.layouts.get_mut().len(), 1);
        PX.set(original_density);
    }

    #[test]
    fn repeated_resizing_keeps_only_current_density_sprites() {
        let original_density = PX.get();
        let mut art = Art::default();
        // A context without a window hands out texture handles without
        // allocating GPU resources.
        let ctx = egui::Context::default();
        let placeholder = ctx.load_texture(
            "placeholder",
            egui::ColorImage::example(),
            Default::default(),
        );
        for i in 0..=150 {
            let density = 0.5 + i as f32 / 300.;
            art.begin_frame(density, false);
            assert!(art.sprites.get_mut().is_empty());
            for color in CardColor::ALL {
                for (w, h) in [(163. * CARD_W / CARD_H, 163.), (166., 118.)] {
                    art.sprites.get_mut().insert(
                        Key::Frame(color, false, phys(w), phys(h)),
                        placeholder.clone(),
                    );
                }
            }
            art.sprites.get_mut().insert(
                Key::Frame(CardColor::Blue, false, phys(700.), phys(500.)),
                placeholder.clone(),
            );
            art.begin_frame(density, false);
            assert_eq!(art.sprites.get_mut().len(), 11);
        }
        PX.set(original_density);
    }

    #[test]
    fn splay_groups_repeated_exposed_icons_and_excludes_the_top_card() {
        let archery = by_code("B001").unwrap();
        let mut stack = StackView {
            cards: vec![archery, archery, by_code("B002").unwrap()],
            splay: Splay::Left,
        };
        let icon = face(archery).icons[3].unwrap();
        assert_eq!(buried_icons(&stack), [(BuriedIcon::Standard(icon), 2)]);
        stack.splay = Splay::Up;
        let icons = buried_icons(&stack);
        assert!(icons.contains(&(BuriedIcon::Image, 2)));
        assert_eq!(icons.iter().map(|(_, n)| n).sum::<usize>(), 6);
        stack.splay = Splay::None;
        assert!(buried_icons(&stack).is_empty());
    }

    #[test]
    fn hint_focus_waits_through_touch_release_and_runs_once() {
        let ctx = egui::Context::default();
        ctx.begin_pass(Default::default());
        gfx::begin(&ctx, Vec2::ZERO, Default::default(), false);
        let card = by_code("B001").unwrap();
        let mut view = View {
            focus_hint: true,
            card_options: Some(card),
            ..View::default()
        };
        let idle = Input {
            touch: true,
            ..Input::blocked()
        };
        let hint = Hint::Ready(9);
        assert_eq!(view.take_hint_focus(Hint::Searching, &idle), None);
        for input in [
            Input {
                press: true,
                held: true,
                ..idle
            },
            Input { held: true, ..idle },
            Input {
                click: true,
                ..idle
            },
        ] {
            assert_eq!(view.take_hint_focus(hint, &input), None);
            assert_eq!(view.card_options, Some(card));
        }
        assert_eq!(view.take_hint_focus(hint, &idle), Some(9));
        assert_eq!(view.card_options, None);
        assert_eq!(view.take_hint_focus(hint, &idle), None);
        gfx::end();
        ctx.end_pass().drop_without_applying_deltas();
    }

    #[test]
    fn splay_click_pins_the_icons_until_a_consumed_dismissal() {
        let ctx = egui::Context::default();
        gfx::install_fonts(&ctx);
        ctx.begin_pass(Default::default());
        gfx::begin(&ctx, Vec2::ZERO, Default::default(), false);
        let mut art = Art::default();
        art.begin_frame(1., false);
        let archery = by_code("B001").unwrap();
        let stack = StackView {
            cards: vec![archery, archery, by_code("B002").unwrap()],
            splay: Splay::Left,
        };
        for size in [
            vec2(W, H),
            vec2(844., 390.),
            vec2(390., 844.),
            vec2(600., 680.),
        ] {
            let layout = Layout::new(size, 6);
            let card = layout.board_rect(true, 1, layout.own_y);
            let button = splay_button(card, &layout);
            for touch in [true, false] {
                let mut view = View::default();
                let idle = Input {
                    touch,
                    ..Input::blocked()
                };
                if !layout.mobile() && !touch {
                    let hover = Input {
                        mouse: button.center(),
                        ..idle
                    };
                    assert!(!buried_strip(
                        &art, &stack, card, &hover, &mut view, &layout
                    ));
                    assert!(
                        matches!(view.tooltip_icons, TooltipIcons::Splay(ref i) if i == &buried_icons(&stack))
                    );
                }
                let mut click = Input {
                    mouse: button.center(),
                    click: true,
                    ..idle
                };
                if touch && layout.mobile() && !layout.side_badges {
                    click.mouse.y = card.bottom() - 3.;
                }
                assert!(!buried_strip(
                    &art, &stack, card, &click, &mut view, &layout
                ));
                assert!(tooltip_blocks_input(&mut view, &idle));
                let Some((text, TooltipIcons::Splay(icons), _)) = &view.pinned_tooltip else {
                    panic!("missing splay icons for {size:?}, touch={touch}");
                };
                assert!(text.is_empty());
                assert_eq!(icons, &buried_icons(&stack));
                assert!(tooltip_blocks_input(&mut view, &click));
                assert!(!tooltip_blocks_input(&mut view, &idle));
            }
        }
        gfx::end();
        ctx.end_pass().drop_without_applying_deltas();
    }

    #[test]
    fn pagination_clicks_never_hit_even_full_width_choice_rows() {
        for (window, rows) in [(vec2(W, H), 3), (vec2(1366., 768.), 3)] {
            let panel = Layout::new(window, 6).choices;
            assert_eq!(choice_page_rows(panel), rows);
            let all_options = all_options_rect(panel);
            let pagers = choice_pager_rects(panel);
            assert!(!pagers.iter().any(|pager| pager.overlaps(&all_options)));
            for pager in pagers.into_iter().chain([all_options]) {
                assert!(panel.contains(pager.center()));
                for row in 0..rows {
                    let option = choice_option_rect(panel, row, panel.x + 16., panel.w - 32.);
                    assert!(option.bottom() < panel.bottom());
                    assert!(!option.overlaps(&pager));
                    assert!(!option.contains(pager.center()));
                }
            }
        }
    }

    /// Hovering any special achievement explains how it is claimed.
    #[test]
    fn every_special_achievement_has_a_summary() {
        let all = Special::ALL
            .into_iter()
            .chain(Special::ECHOES)
            .chain(Special::CITIES)
            .chain(Special::UNSEEN);
        let mut seen = 0;
        for sp in all {
            let text = special_summary(sp);
            assert!(text.starts_with(&title_case(sp.name())), "{text}");
            assert!(text.contains("Claim"), "{text}");
            seen += 1;
        }
        assert_eq!(seen, 20);
    }

    /// Card faces are drawn from data: every token in every effect becomes
    /// a word, an icon, an age disc or a hex, never raw brackets.
    #[test]
    fn effect_text_tokens_become_symbols() {
        for (id, card) in faces().iter().enumerate() {
            for runs in effect_runs(id as FaceId, false) {
                for (fx, _) in runs {
                    if let Fx::Word(word) | Fx::Demand(word) = fx {
                        assert!(
                            !word.contains('[') && !word.contains(']') && !word.is_empty(),
                            "{}: {word:?}",
                            card.code
                        );
                    }
                }
            }
        }
        let bangle = effect_runs(by_code("E001").unwrap(), false);
        // The echo leads, then two Authority effects.
        assert!(matches!(bangle[0][0].0, Fx::Echo));
        assert!(bangle[0].iter().any(|(fx, _)| matches!(fx, Fx::Age(1))));
        assert!(matches!(bangle[1][0].0, Fx::Icon(Icon::Authority)));
        let archery = effect_runs(by_code("B001").unwrap(), false);
        assert!(
            matches!(&archery[0][1].0, Fx::Demand(w) if w == "I DEMAND"),
            "demands lead with I DEMAND"
        );
    }

    #[test]
    fn title_case_capitalises_each_part() {
        for (data, shown) in [
            (
                "ALONG THE RIVER DURING THE QINGMING FESTIVAL",
                "Along the River During the Qingming Festival",
            ),
            ("THE WHEEL", "The Wheel"),
            (
                "U.S. DECLARATION OF INDEPENDENCE",
                "U.S. Declaration of Independence",
            ),
            (
                "JEDLIK'S ELECTROMAGNETIC SELF-ROTOR",
                "Jedlik's Electromagnetic Self-Rotor",
            ),
            (
                "MEIJI-MURA STAMP VENDING MACHINE",
                "Meiji-Mura Stamp Vending Machine",
            ),
            ("SUBMARINE H. L. HUNLEY", "Submarine H. L. Hunley"),
            (
                "EARHART'S LOCKHEED ELECTRA 10E",
                "Earhart's Lockheed Electra 10E",
            ),
            ("YEAGER'S BELL X-1A", "Yeager's Bell X-1A"),
            ("DELOREAN DMC-12", "DeLorean DMC-12"),
            ("MAGIC 8-BALL", "Magic 8-Ball"),
            ("3D PRINTING", "3D Printing"),
            ("MP3", "MP3"),
            ("GPS", "GPS"),
            ("A.I.", "A.I."),
            ("16 PSYCHE", "16 Psyche"),
            ("draw past top age", "Draw Past Top Age"),
        ] {
            assert_eq!(title_case(data), shown);
        }
    }

    /// Long titles break onto two lines rather than shrinking until they
    /// are unreadable; short ones keep one line at full size.
    #[test]
    fn long_titles_break_onto_two_lines() {
        // A proportional stand-in for the title font.
        let width = |t: &str| t.chars().count() as f32 * 0.62;
        let layout = |title: &str| title_lines(&title_case(title), 104., width);
        assert_eq!(layout("ARCHERY"), (vec!["Archery".to_owned()], TITLE_SIZE));
        let (lines, size) = layout("SOCIAL NETWORKING");
        assert_eq!(lines.len(), 1);
        assert!(size >= TITLE_SPLIT_BELOW);
        let (lines, size) = layout("ALONG THE RIVER DURING THE QINGMING FESTIVAL");
        assert_eq!(lines, ["Along the River During", "the Qingming Festival"]);
        assert!(size > 7.5 && size <= TITLE_TWO_LINE_MAX);
        // Among breaks that reach the two-line limit, the most balanced wins.
        let (lines, size) = layout("ELECTRUM STATER OF EPHESUS");
        assert_eq!(lines, ["Electrum Stater", "of Ephesus"]);
        assert_eq!(size, TITLE_TWO_LINE_MAX);
        // One long word has nowhere to break, so it shrinks instead.
        let (lines, size) = layout("COUNTERINTELLIGENCEAGENCY");
        assert_eq!(lines.len(), 1);
        assert!(size < TITLE_SPLIT_BELOW);
    }

    #[test]
    fn inspecting_a_card_consumes_pinch_and_pan_without_moving_the_table() {
        let screen = vec2(780., 1688.);
        let density = 2.;
        let vis = Rect::new(300., 15., 390., 844.);
        let mut card = PinnedCard::new(0, true);
        let fit = card.rect(vis, density, 2.5);
        assert!(fit.w > vis.w * 0.9 && fit.w < vis.w);
        let anchor = screen / 2. + vec2(80., 0.);
        let mut gesture = gfx::TouchFrame {
            pinch: Some((anchor, Vec2::ZERO, 2.)),
            ..Default::default()
        };
        card.gestures(&mut gesture, screen);
        assert!(gesture.pinch.is_none());
        let enlarged = card.rect(vis, density, 2.5);
        assert_eq!(enlarged.w, fit.w * 2.);
        assert!((enlarged.center().x - (fit.center().x - 40.)).abs() < 0.001);

        gesture.drag = Some((anchor, vec2(2000., 2000.)));
        card.gestures(&mut gesture, screen);
        assert!(gesture.drag.is_none());
        let edge = card.rect(vis, density, 2.5);
        assert!((edge.x - vis.x).abs() < 0.001);
        assert!((edge.center().y - vis.center().y).abs() < 0.001);

        gesture.pinch = Some((anchor, Vec2::ZERO, 0.5));
        card.gestures(&mut gesture, screen);
        assert_eq!(card.rect(vis, density, 2.5), fit);
    }

    #[test]
    fn card_preview_fits_landscape_and_reopens_at_initial_zoom() {
        let vis = Rect::new(44., 120., 844., 390.);
        let mut card = PinnedCard::new(0, true);
        let fit = card.rect(vis, 1., 3.);
        assert!(fit.h > vis.h * 0.8 && fit.h < vis.h);
        let mut gesture = gfx::TouchFrame {
            pinch: Some((vec2(422., 195.), Vec2::ZERO, 2.)),
            ..Default::default()
        };
        card.gestures(&mut gesture, vec2(844., 390.));
        assert!(card.rect(vis, 1., 3.).h > vis.h);
        assert_eq!(PinnedCard::new(1, true).rect(vis, 1., 3.), fit);
    }

    #[test]
    fn setup_keeps_the_whole_form_visible_on_phones_and_desktops() {
        for window in [
            vec2(320., 568.),
            vec2(390., 844.),
            vec2(412., 915.),
            vec2(768., 1024.),
            vec2(900., 950.),
            vec2(844., 390.),
            vec2(W, H),
            vec2(3440., 1440.),
        ] {
            let (size, panel) = setup_layout(window);
            assert!(panel.w >= 384. - 0.01);
            assert!(panel.w > size.x * 0.9 || panel.w == SETUP_MAX_W);
            assert!(panel.x >= 8. && panel.right() <= size.x - 8.);
            assert!(panel.y > 6. && panel.bottom() + 6. < size.y);
            assert!(panel.h > size.y * 0.9);
            assert!((size.x / size.y - window.x / window.y).abs() < 0.001);
        }
    }

    #[test]
    fn landscape_setup_fits_two_columns_and_full_height_buttons() {
        for window in [
            vec2(568., 320.),
            vec2(667., 375.),
            vec2(844., 390.),
            vec2(932., 430.),
            vec2(960., 540.),
        ] {
            let (size, panel) = setup_layout(window);
            assert!(panel.w >= 900. && panel.h == 504.);
            assert!(panel.x >= 7.99 && panel.right() <= size.x - 7.99);
            assert!(panel.y >= 9.99 && panel.bottom() <= size.y - 9.99);
            let scale = window.y / size.y;
            assert!(44. * scale >= 26.);
            assert!(setup_layout(vec2(window.y, window.x)).1.w <= SETUP_MAX_W);
        }
    }

    #[test]
    fn desktop_setup_keeps_its_scale_on_resize() {
        let pixels = |width| {
            let (size, panel) = setup_layout(vec2(width, 800.));
            vec2(panel.w, panel.h) * (800. / size.y)
        };
        let mut previous = pixels(320.);
        for width in 321..=2400 {
            let current = pixels(width as f32);
            assert!((current - previous).abs().max_elem() < 2.1);
            previous = current;
        }
        assert_eq!(pixels(800.), pixels(1840.));
    }

    #[test]
    fn pinch_uses_the_resized_table_and_keeps_the_layout() {
        for size in [vec2(1280., 800.), vec2(900., 1200.), vec2(2400., 900.)] {
            let layout = Layout::new(size, 6);
            let mut cam = Camera {
                size: layout.size,
                ..Default::default()
            };
            let bounds = cam.size;
            let anchor = layout.hand.center();
            let pixels = size * 2.;
            let point = anchor * cam.fit_density(pixels);
            cam.apply_pinch(pixels, point, Vec2::ZERO, 2.);
            let projected =
                (anchor + cam.pan - bounds / 2.) * cam.fit_density(pixels) * cam.zoom + pixels / 2.;
            assert!((projected - point).length() < 0.01);
            cam.apply_pan(pixels, vec2(1e5, 1e5));
            assert!((cam.pan - bounds / 4.).length() < 0.01);
            cam.reset();
            assert_eq!(cam.size, bounds);
        }
    }

    #[test]
    fn camera_pinch_keeps_anchor_fixed_and_clamps_pan() {
        let px_size = vec2(W, H);
        let mut cam = Camera::default();

        // Zoom 2x anchored at the top-left corner (0, 0): canvas (0, 0) stays at (0, 0).
        cam.apply_pinch(px_size, Vec2::ZERO, Vec2::ZERO, 2.0);
        assert!((cam.zoom - 2.0).abs() < 1e-4);
        assert!((cam.pan - vec2(W / 4., H / 4.)).length() < 1e-3);

        // Zooming back out to 1x restores pan to zero cleanly.
        cam.apply_pinch(px_size, Vec2::ZERO, Vec2::ZERO, 0.5);
        assert_eq!(cam.zoom, 1.0);
        assert_eq!(cam.pan, Vec2::ZERO);

        // Extreme pan clamps to the table edges.
        cam.apply_pinch(px_size, px_size / 2., Vec2::ZERO, 2.0);
        cam.apply_pan(px_size, vec2(1e4, -1e4));
        assert!((cam.pan.x - W / 4.).abs() < 1e-3);
        assert!((cam.pan.y + H / 4.).abs() < 1e-3);

        // Sprite density stays frozen while pinching and snaps when settled.
        assert_eq!(cam.art_density(1.0, false), 1.0);
        assert_eq!(cam.art_density(2.0, true), 1.0);
        assert_eq!(cam.art_density(2.0, false), 2.0);

        // Reset pill always sits inside the visible viewport.
        let vis = Rect::new(200., 100., W / 2., H / 2.);
        let pill = zoom_reset_rect(2.0, vis);
        assert!(vis.contains(vec2(pill.x, pill.y)));
        assert!(vis.contains(vec2(pill.right(), pill.bottom())));
    }

    #[test]
    fn tracking_fits_both_lists_even_when_one_is_empty() {
        let back = TrackedCard {
            set: Set::Base,
            age: 1,
            known: None,
        };
        for window in [vec2(1366., 768.), vec2(390., 844.), vec2(844., 390.)] {
            let area = Layout::new(window, 1).popup;
            let room = vec2(area.w - 48., area.h - 80. - 42.);
            let reference = PopupGrid::cards(15, room, 12., 250.);
            let room = vec2(reference.width(), room.y);
            for (deck, unknown) in [(15, 15), (9, 9), (0, 9), (15, 0), (0, 0)] {
                let cards = DeckKnowledge {
                    order: vec![back; deck],
                    unknown: vec![0; unknown],
                };
                let panel = TrackingPanel::new(cards, room);
                assert!(panel.height() <= room.y + 0.01);
                for (grid, count) in [(&panel.deck, deck), (&panel.unknown, unknown)] {
                    assert!(grid.width() <= room.x + 0.01);
                    assert_eq!(grid.height() == 0., count == 0);
                    if count > 0 {
                        let last = grid.tile(0., 0., count - 1);
                        assert!(last.w > 0. && last.bottom() <= grid.height());
                    }
                }
            }
        }
    }

    #[test]
    fn tracked_deck_tabs_keep_the_popup_and_drag_offset_fixed() {
        let ctx = egui::Context::default();
        gfx::install_fonts(&ctx);
        let mut art = Art::default();
        let settings = Settings {
            two_player: true,
            random_expansions: false,
            tracking: true,
            ..Settings::default()
        };
        let game = Game::open(&settings, false, Some(614205)).unwrap();
        for window in [vec2(1366., 768.), vec2(390., 844.), vec2(844., 390.)] {
            let layout = Layout::new(window, 1);
            let mut view = View {
                popup: Some(Popup::Deck(Set::Base, 1)),
                popup_offset: vec2(17., 9.),
                ..View::default()
            };
            let mut rect: Option<Rect> = None;
            for tab in [DeckTab::Tracking, DeckTab::Reference, DeckTab::Tracking] {
                ctx.begin_pass(Default::default());
                gfx::begin(&ctx, Vec2::ZERO, Default::default(), false);
                art.begin_frame(1., false);
                let mut input = Input::blocked();
                if let Some(r) = rect {
                    let x = if tab == DeckTab::Tracking { 0.25 } else { 0.75 };
                    input.mouse = vec2(r.x + r.w * x, r.y + 64.);
                    input.click = true;
                }
                popup_window(&game, &input, &art, &mut view, &layout);
                assert_eq!(view.deck_tab, tab);
                let current = view.popup_rect.unwrap();
                assert_eq!(current, *rect.get_or_insert(current));
                assert_eq!(view.popup_offset, vec2(17., 9.));
                gfx::end();
                ctx.end_pass().drop_without_applying_deltas();
            }
        }
        std::fs::remove_file(&game.path).unwrap();
    }

    #[test]
    fn available_achievements_popup_opens_without_breaking_claim_clicks() {
        let ctx = egui::Context::default();
        gfx::install_fonts(&ctx);
        ctx.begin_pass(Default::default());
        gfx::begin(&ctx, Vec2::ZERO, Default::default(), false);
        let mut art = Art::default();
        art.begin_frame(1., false);

        let settings = Settings {
            two_player: true,
            random_expansions: false,
            tracking: true,
            ..Settings::default()
        };
        let mut game = Game::open(&settings, false, Some(614201)).unwrap();
        game.view.supply.achievements = vec![
            Claimable {
                set: Set::Base,
                age: 1,
                option: Some(4),
            },
            Claimable {
                set: Set::Base,
                age: 2,
                option: None,
            },
        ];

        // Desktop: clicking "Achieve", clicking a non-legal chip, or right-clicking
        // a legal chip opens Popup::AvailableAchievements; left-clicking a legal chip claims it.
        let desktop = Layout::new(vec2(W, H), 1);
        let sr = Rect::new(20., desktop.middle.y, 700., desktop.middle.h);
        let row_y = sr.y + 44.;
        let achieve_label = vec2(sr.x + 30., row_y + 10.);
        let legal_chip = vec2(sr.x + 78. + 8., row_y + 10.);
        let non_legal_chip = vec2(sr.x + 78. + 20. + 8., row_y + 10.);

        let mut view = View::default();
        let click_at = |mouse| Input {
            mouse,
            click: true,
            ..Input::blocked()
        };
        supply(&game, sr, &click_at(achieve_label), &art, &mut view);
        assert_eq!(view.popup, Some(Popup::AvailableAchievements));

        let mut view = View::default();
        supply(&game, sr, &click_at(non_legal_chip), &art, &mut view);
        assert_eq!(view.popup, Some(Popup::AvailableAchievements));
        assert_eq!(view.clicked_achievement, None);

        let mut view = View::default();
        supply(&game, sr, &click_at(legal_chip), &art, &mut view);
        assert_eq!(view.clicked_achievement, Some(4));
        assert_eq!(view.popup, None);

        let mut view = View::default();
        let right_click = Input {
            mouse: legal_chip,
            right_click: true,
            ..Input::blocked()
        };
        supply(&game, sr, &right_click, &art, &mut view);
        assert_eq!(view.popup, Some(Popup::AvailableAchievements));
        assert_eq!(view.clicked_achievement, None);

        // Mobile: trophy button and non-legal chip open the popup; legal chip still claims.
        let mobile = Layout::new(vec2(390., 844.), 1);
        let mr = mobile.mobile_supply();
        let my = mr.y + 4. + 56.;
        let trophy = vec2(mr.x + 19., my + 17.);
        let m_legal = vec2(mr.x + 36. + 18., my + 17.);
        let m_non_legal = vec2(mr.x + 36. + 36. + 18., my + 17.);

        let mut view = View::default();
        mobile::middle(&game, &click_at(trophy), &art, &mut view, &mobile);
        assert_eq!(view.popup, Some(Popup::AvailableAchievements));

        let mut view = View::default();
        mobile::middle(&game, &click_at(m_non_legal), &art, &mut view, &mobile);
        assert_eq!(view.popup, Some(Popup::AvailableAchievements));

        let mut view = View::default();
        mobile::middle(&game, &click_at(m_legal), &art, &mut view, &mobile);
        assert_eq!(view.clicked_achievement, Some(4));
        assert_eq!(view.popup, None);

        // Exercise popup_window rendering for tracked and untracked achievement/junk popups.
        for tracking in [false, true] {
            game.tracking = tracking;
            for popup in [
                Popup::AvailableAchievements,
                Popup::Achievements(0),
                Popup::Junk,
            ] {
                let mut view = View {
                    popup: Some(popup),
                    ..View::default()
                };
                popup_window(&game, &Input::blocked(), &art, &mut view, &desktop);
                assert_eq!(view.popup, Some(popup));
                assert!(view.popup_rect.is_some());
            }
        }

        std::fs::remove_file(game.path.clone()).unwrap();
        gfx::end();
        ctx.end_pass().drop_without_applying_deltas();
    }

    #[test]
    fn safe_popup_shows_tracked_faces_and_zoom_when_tracking_is_on() {
        let ctx = egui::Context::default();
        gfx::install_fonts(&ctx);
        ctx.begin_pass(Default::default());
        gfx::begin(&ctx, Vec2::ZERO, Default::default(), false);
        let mut art = Art::default();
        art.begin_frame(1., false);

        let settings = Settings {
            two_player: true,
            random_expansions: false,
            tracking: false,
            ..Settings::default()
        };
        let mut game = Game::open(&settings, false, Some(614202)).unwrap();
        let archery = by_code("B001").unwrap();
        game.view.players[0].safe = vec![
            Secret {
                set: Set::Base,
                age: 1,
                known: Some(archery),
                legal: false,
            },
            Secret {
                set: Set::Base,
                age: 2,
                known: None,
                legal: false,
            },
        ];
        let anchor = Rect::new(40., 40., 60., 28.);
        let r = safe_popup_rect(anchor, 2, W);
        let known_center = vec2(r.x + 12. + 54., r.y + 34. + 38.);
        let unknown_center = vec2(r.x + 12. + 118. + 54., r.y + 34. + 38.);

        // Tracking off: known secret still renders as a back with tooltip only.
        let mut view = View {
            safe: Some((0, anchor)),
            ..View::default()
        };
        let hover_known = Input {
            mouse: known_center,
            ..Input::blocked()
        };
        safe_popup(&mut game, &hover_known, &art, &mut view, false, W);
        assert_eq!(view.zoom, None);
        assert!(view.pinned.is_none());
        assert_eq!(view.tooltip, Some(face_line(archery)));

        // Tracking on: hovering a known secret previews it enlarged; right-click or
        // touch tap pins it full size; unknown secret keeps its hidden tooltip.
        game.tracking = true;
        let mut view = View {
            safe: Some((0, anchor)),
            ..View::default()
        };
        safe_popup(&mut game, &hover_known, &art, &mut view, false, W);
        assert_eq!(view.zoom, Some(archery));
        assert!(view.pinned.is_none());
        assert_eq!(view.tooltip, None);

        let mut view = View {
            safe: Some((0, anchor)),
            ..View::default()
        };
        let right_click = Input {
            mouse: known_center,
            right_click: true,
            ..Input::blocked()
        };
        safe_popup(&mut game, &right_click, &art, &mut view, false, W);
        assert_eq!(view.zoom, None);
        assert_eq!(view.pinned.as_ref().map(|p| p.id), Some(archery));

        let mut view = View {
            safe: Some((0, anchor)),
            safe_pinned: true,
            ..View::default()
        };
        let touch_tap = Input {
            mouse: known_center,
            click: true,
            touch: true,
            ..Input::blocked()
        };
        safe_popup(&mut game, &touch_tap, &art, &mut view, true, W);
        assert_eq!(view.pinned.as_ref().map(|p| p.id), Some(archery));
        assert!(view.safe.is_some());

        let mut view = View {
            safe: Some((0, anchor)),
            ..View::default()
        };
        let hover_unknown = Input {
            mouse: unknown_center,
            ..Input::blocked()
        };
        safe_popup(&mut game, &hover_unknown, &art, &mut view, false, W);
        assert_eq!(view.zoom, None);
        assert!(view.pinned.is_none());
        assert_eq!(
            view.tooltip.as_deref(),
            Some("Unknown secret; its front cannot be inspected.")
        );

        std::fs::remove_file(game.path.clone()).unwrap();
        gfx::end();
        ctx.end_pass().drop_without_applying_deltas();
    }
}
