//! The on-screen controller: a picture of the 3D model (assets/controller.glb, photographed
//! by assets/render_model.py) with live sticks and lit buttons on top. It shows what the
//! virtual controller is really sending and lets the mouse drive it. Cross, circle, square
//! and triangle send A, B, X and Y. `render_model.py where` prints the places used below.

use crate::engine::Screen;
use crate::pad::{self, Output};
use crate::ui::theme;
use eframe::egui::{
    self, vec2, Color32, ColorImage, CursorIcon, Pos2, Rect, Role, Sense, Shape, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, Vec2, WidgetInfo,
};

/// The picture's area in the coordinates used below.
const ORIGIN: Vec2 = vec2(187.0, 95.0);
pub const SIZE: Vec2 = vec2(650.0, 465.0);
/// Half the width of the stick's picture, and the radius of the stick's head in its middle.
const KNOB: f32 = 50.0;
const HEAD: f32 = 37.5;
const STICK_Y: f32 = 367.9;
const TRAVEL: f32 = 17.0;

pub struct Art {
    pad: TextureHandle,
    knob: TextureHandle,
    shadow: TextureHandle,
}

impl Art {
    pub fn load(ctx: &egui::Context) -> Self {
        let open = |png: &[u8]| image::load_from_memory(png).expect("embedded picture").into_rgba8();
        let tex = |name: &str, img: &image::RgbaImage| {
            let size = [img.width() as usize, img.height() as usize];
            let options = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
            ctx.load_texture(name, ColorImage::from_rgba_unmultiplied(size, img), options)
        };
        let pad = open(include_bytes!("../assets/pad.png"));
        Self {
            shadow: tex("shadow", &shadow(&pad)),
            pad: tex("pad", &pad),
            knob: tex("knob", &open(include_bytes!("../assets/knob.png"))),
        }
    }
}

/// How far the soft shadow reaches past the picture on each side, as a share of its width.
const SHADOW_REACH: f32 = 0.12;

/// The outline of the controller, blurred, on a small page with room around it.
fn shadow(pad: &image::RgbaImage) -> image::RgbaImage {
    const WIDTH: u32 = 130;
    let height = WIDTH * pad.height() / pad.width();
    let room = (SHADOW_REACH * WIDTH as f32) as u32;
    let small = image::imageops::thumbnail(pad, WIDTH, height);
    let page = image::RgbaImage::from_fn(WIDTH + 2 * room, height + 2 * room, |x, y| {
        let inside = |at: u32, size: u32| at.checked_sub(room).filter(|at| *at < size);
        let cover = inside(x, WIDTH).zip(inside(y, height)).map_or(0, |(x, y)| small.get_pixel(x, y)[3]);
        image::Rgba([0, 0, 0, cover])
    });
    image::imageops::blur(&page, 5.0)
}

struct View {
    min: Pos2,
    k: f32,
}

impl View {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.min + (vec2(x, y) - ORIGIN) * self.k
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_center_size(self.at(x, y), vec2(w, h) * self.k)
    }
}

/// Draws the pad inside `rect` and returns the state the mouse is requesting.
pub fn show(ui: &mut Ui, art: &Art, rect: Rect, out: &Output) -> Screen {
    let k = (rect.width() / SIZE.x).min(rect.height() / SIZE.y);
    let area = Rect::from_center_size(rect.center(), SIZE * k);
    let v = View { min: area.min, k };
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    // The light comes from above, and the controller floats: its shadow falls lower.
    let shadow = area.expand(SHADOW_REACH * area.width()).translate(vec2(0.0, 0.045 * area.width()));
    ui.painter().image(art.shadow.id(), shadow, uv, Color32::from_black_alpha(170));
    ui.painter().image(art.pad.id(), area, uv, Color32::WHITE);

    let mut s = Screen::default();
    let lit = |bit: u16| out.buttons & bit != 0;

    let (lt, lb) = shoulders(ui, &v, false, out.lt > 30, lit(pad::LB));
    let (rt, rb) = shoulders(ui, &v, true, out.rt > 30, lit(pad::RB));
    s.lt = if lt { 255 } else { 0 };
    s.rt = if rt { 255 } else { 0 };
    for (down, bit) in [(lb, pad::LB), (rb, pad::RB)] {
        if down {
            s.buttons |= bit;
        }
    }
    for (id, name, x, y, w, h, bit) in [
        ("back", "Select", 362.0, 207.0, 18.0, 29.0, pad::BACK),
        ("start", "Start", 662.0, 207.0, 18.0, 29.0, pad::START),
        ("a", "Cross, A", 711.0, 320.5, 41.0, 39.0, pad::BTN_A),
        ("b", "Circle, B", 758.2, 275.2, 41.0, 41.0, pad::BTN_B),
        ("x", "Square, X", 664.8, 276.2, 41.0, 41.0, pad::BTN_X),
        ("y", "Triangle, Y", 711.8, 230.0, 41.0, 41.0, pad::BTN_Y),
        ("du", "D-pad up", 312.5, 242.0, 38.0, 39.0, pad::DPAD_UP),
        ("dd", "D-pad down", 311.2, 309.5, 38.0, 40.0, pad::DPAD_DOWN),
        ("dl", "D-pad left", 277.5, 275.0, 41.0, 37.0, pad::DPAD_LEFT),
        ("dr", "D-pad right", 346.0, 277.0, 41.0, 37.0, pad::DPAD_RIGHT),
    ] {
        let rounding = if id.len() == 1 { 20.5 } else { 8.0 };
        if key(ui, (id, name), v.rect(x, y, w, h), lit(bit), rounding) {
            s.buttons |= bit;
        }
    }

    (s.lx, s.ly) = stick(ui, art, &v, "ls", 410.3, (out.lx, out.ly), lit(pad::L3));
    (s.rx, s.ry) = stick(ui, art, &v, "rs", 613.7, (out.rx, out.ry), lit(pad::R3));
    s
}

/// Cyan light that is added to what is below it, so a lit key keeps its shape and its symbol.
fn light(strength: f32) -> Color32 {
    let [r, g, b, _] = theme::CYAN.gamma_multiply(strength).to_array();
    Color32::from_rgba_premultiplied(r, g, b, 0)
}

/// A face, D-pad or menu key; lit or held keys glow.
fn key(ui: &mut Ui, (id, name): (&str, &str), rect: Rect, lit: bool, rounding: f32) -> bool {
    let resp = ui
        .interact(rect, ui.scope_id().with(("pad", id)), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, lit, name));
    let down = resp.is_pointer_button_down_on();
    let r = rounding.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let p = ui.painter();
    if lit || down {
        p.add(Shape::Rect(egui::epaint::RectShape::filled(rect.expand(5.0), r + 5.0, light(0.4)).with_blur_width(16.0)));
        p.rect_filled(rect, r, light(0.08));
        p.rect_stroke(rect, r, Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
    } else if resp.hovered() || resp.has_focus() {
        p.rect_stroke(rect, r, Stroke::new(1.5, theme::CYAN), StrokeKind::Outside);
    }
    down
}

/// Visible part of a left shoulder key: x, top y, bottom y.
type Curve = [(f32, f32, f32)];
const TRIGGER: [(f32, f32, f32); 11] = [
    (289.0, 146.5, 149.0), (295.5, 143.5, 146.5), (302.0, 139.5, 144.5), (308.5, 136.5, 143.5),
    (315.0, 135.0, 142.5), (321.5, 134.0, 142.0), (328.0, 133.5, 142.0), (334.5, 133.5, 142.5),
    (341.0, 135.0, 143.5), (347.5, 136.5, 145.5), (355.0, 140.0, 147.0),
];
const BUMPER: [(f32, f32, f32); 12] = [
    (269.5, 168.5, 178.0), (277.5, 155.0, 179.5), (285.5, 150.0, 178.0), (294.0, 147.0, 176.0),
    (302.0, 144.5, 174.5), (310.0, 143.0, 173.0), (318.5, 142.5, 171.5), (326.5, 142.5, 170.5),
    (334.5, 142.5, 169.5), (343.0, 144.5, 168.5), (351.0, 146.0, 167.5), (359.5, 159.5, 165.5),
];

/// The key at (x, y): the bumper (true) or the trigger behind it (false).
fn shoulder_at(x: f32, y: f32) -> Option<bool> {
    const SLACK: f32 = 3.0; // the keys are thin
    let edge = |curve: &Curve, side: fn(&(f32, f32, f32)) -> f32| {
        let end = &curve[curve.len() - 1];
        curve.windows(2).find(|w| x <= w[1].0).map_or(side(end), |w| {
            egui::remap_clamp(x, w[0].0..=w[1].0, side(&w[0])..=side(&w[1]))
        })
    };
    let bumper = edge(&BUMPER, |c| c.1);
    let trigger = (TRIGGER[0].0 - SLACK..=TRIGGER[TRIGGER.len() - 1].0 + SLACK).contains(&x);
    let top = if trigger { edge(&TRIGGER, |c| c.1) } else { bumper };
    let on_a_key = y >= top - SLACK && y <= edge(&BUMPER, |c| c.2) + SLACK;
    on_a_key.then_some(!trigger || y >= bumper)
}

/// The trigger and bumper of one side, which peek out above the shell. They are
/// curved, so they share one click area and the pointer decides. Returns which is held.
fn shoulders(ui: &mut Ui, v: &View, right: bool, trigger_lit: bool, bumper_lit: bool) -> (bool, bool) {
    let mirror = |x: f32| if right { 1024.0 - x } else { x };
    let resp = ui
        .interact(v.rect(mirror(315.0), 156.0, 97.0, 53.0), ui.scope_id().with(("pad", "shoulders", right)), Sense::click_and_drag());
    resp.widget_info(|| WidgetInfo::labeled(Role::GenericContainer, true, if right { "Right trigger and bumper" } else { "Left trigger and bumper" }));
    let down = resp.is_pointer_button_down_on();
    // While held, the place of the press decides, not where the pointer slid to.
    let at = if down { ui.input(|i| i.pointer.press_origin()) } else { resp.hover_pos() };
    let bumper = at.and_then(|p| {
        let q = (p - v.min) / v.k + ORIGIN;
        shoulder_at(mirror(q.x), q.y)
    });
    if bumper.is_some() {
        resp.on_hover_cursor(CursorIcon::PointingHand);
    }
    let (on_t, on_b) = (bumper == Some(false), bumper == Some(true));
    curved(ui, v, &TRIGGER, mirror, trigger_lit || (down && on_t), on_t);
    curved(ui, v, &BUMPER, mirror, bumper_lit || (down && on_b), on_b);
    (down && on_t, down && on_b)
}

/// The glow (`on`) or hover outline of a shoulder key.
fn curved(ui: &Ui, v: &View, curve: &Curve, mirror: impl Fn(f32) -> f32, on: bool, hovered: bool) {
    if !on && !hovered {
        return;
    }
    let mut glow = egui::Mesh::default();
    let (mut outline, mut bottom) = (Vec::new(), Vec::new());
    for (i, &(x, y0, y1)) in (0u32..).zip(curve) {
        let (a, b) = (v.at(mirror(x), y0), v.at(mirror(x), y1));
        outline.push(a);
        bottom.push(b);
        glow.colored_vertex(a, light(0.35));
        glow.colored_vertex(b, light(0.2));
        if i > 0 {
            glow.add_triangle(2 * i - 2, 2 * i - 1, 2 * i);
            glow.add_triangle(2 * i - 1, 2 * i, 2 * i + 1);
        }
    }
    outline.extend(bottom.into_iter().rev());
    let p = ui.painter();
    if on {
        p.add(glow);
        p.add(Shape::closed_line(outline.clone(), Stroke::new(6.0, light(0.3))));
        p.add(Shape::closed_line(outline, Stroke::new(1.5, Color32::WHITE)));
    } else {
        p.add(Shape::closed_line(outline, Stroke::new(1.5, theme::CYAN)));
    }
}

/// One analog stick. The knob follows the real output; dragging requests a value.
fn stick(ui: &mut Ui, art: &Art, v: &View, id: &str, x: f32, out: (i16, i16), pressed: bool) -> (f32, f32) {
    let rect = v.rect(x, STICK_Y, 100.0, 100.0);
    let center = rect.center();
    let travel = TRAVEL * v.k;
    let resp = ui
        .interact(rect, ui.scope_id().with(("pad", id)), Sense::drag())
        .on_hover_cursor(CursorIcon::Grab);
    resp.widget_info(|| WidgetInfo::labeled(Role::GenericContainer, true, if id == "ls" { "Left stick" } else { "Right stick" }));
    let mut value = (0.0, 0.0);
    if resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let mut d = (pos - center) / travel;
            if d.length() > 1.0 {
                d = d.normalized();
            }
            value = (d.x, -d.y);
        }
    }
    let knob = center + vec2(f32::from(out.0) / 32767.0, -f32::from(out.1) / 32767.0) * travel;
    let r = HEAD * v.k;
    let p = ui.painter();
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    p.image(art.knob.id(), Rect::from_center_size(knob, Vec2::splat(2.0 * KNOB * v.k)), uv, Color32::WHITE);
    if out != (0, 0) || pressed {
        p.circle_stroke(knob, r, Stroke::new(6.0, light(0.35)));
        p.circle_stroke(knob, r, Stroke::new(1.5, Color32::WHITE));
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, Event, PointerButton, RawInput};

    #[test]
    fn shoulder_keys_split_along_their_curve() {
        // The trigger peeks out above the bumper; its outer end is covered by it.
        assert_eq!(shoulder_at(300.0, 141.0), Some(false));
        assert_eq!(shoulder_at(332.0, 137.0), Some(false));
        assert_eq!(shoulder_at(332.0, 150.0), Some(true));
        assert_eq!(shoulder_at(274.0, 170.0), Some(true));
        assert_eq!(shoulder_at(355.0, 160.0), Some(true));
        // Empty space above and the shell below press nothing.
        for (x, y) in [(281.0, 126.0), (272.0, 152.0), (330.0, 176.0)] {
            assert_eq!(shoulder_at(x, y), None, "{x} {y}");
        }
    }

    /// Where a point of the picture is in the test window: 1.5 times the size, off the corner.
    fn at(x: f32, y: f32) -> Pos2 {
        pos2(40.0, 30.0) + (vec2(x, y) - ORIGIN) * 1.5
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() }
    }

    #[test]
    fn shoulder_keys_press_their_own_side_and_keep_the_first_key() {
        let ctx = egui::Context::default();
        let art = Art::load(&ctx);
        let mut time = 0.0;
        let mut frame = |events: Vec<Event>| {
            time += 0.1;
            let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1180.0, 800.0)));
            let input = RawInput { screen_rect, time: Some(time), events, ..Default::default() };
            let rect = Rect::from_min_size(pos2(40.0, 30.0), SIZE * 1.5);
            let mut s = Screen::default();
            let mut out = ctx.run_ui(input, |ui| s = show(ui, &art, rect, &Output::default()));
            out.textures_delta.clear();
            s
        };
        frame(vec![]);

        let none = Screen::default();
        for (pos, want) in [
            (at(300.0, 141.0), Screen { lt: 255, ..none }),
            (at(332.0, 155.0), Screen { buttons: pad::LB, ..none }),
            (at(724.0, 141.0), Screen { rt: 255, ..none }),
            (at(692.0, 155.0), Screen { buttons: pad::RB, ..none }),
            (at(281.0, 126.0), none),
        ] {
            frame(vec![Event::PointerMoved(pos)]);
            assert_eq!(frame(vec![button(pos, true)]), want, "{pos:?}");
            frame(vec![button(pos, false)]);
            assert_eq!(frame(vec![]), none, "{pos:?} stayed held");
        }

        // Pressed on the trigger, then slid onto the bumper: still only the trigger.
        let (from, to) = (at(332.0, 137.0), at(332.0, 155.0));
        frame(vec![Event::PointerMoved(from)]);
        frame(vec![button(from, true)]);
        assert_eq!(frame(vec![Event::PointerMoved(to)]), Screen { lt: 255, ..none });
        frame(vec![button(to, false)]);
        assert_eq!(frame(vec![]), none);
    }
}
