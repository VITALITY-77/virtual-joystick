//! The on-screen controller: a black-to-blue DualSense picture (assets/pad.png,
//! rendered by assets/render_pad.py) with live sticks and lit buttons on top. It shows
//! what the virtual pad is really sending and lets the mouse drive it. The
//! virtual device is an Xbox 360 pad, so cross/circle/square/triangle send A/B/X/Y.

use crate::engine::Screen;
use crate::pad::{self, Output};
use crate::ui::theme;
use eframe::egui::{
    self, vec2, Color32, ColorImage, CursorIcon, Pos2, Rect, Sense, Shape, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, Vec2,
};

/// The picture's area in the coordinates used below.
const ORIGIN: Vec2 = vec2(187.0, 95.0);
pub const SIZE: Vec2 = vec2(650.0, 465.0);
const KNOB_R: f32 = 38.0;
const TRAVEL: f32 = 20.0;

pub struct Art {
    pad: TextureHandle,
    knob: TextureHandle,
}

impl Art {
    pub fn load(ctx: &egui::Context) -> Self {
        let tex = |name: &str, png: &[u8]| {
            let img = image::load_from_memory(png).expect("embedded picture").into_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            let options = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
            ctx.load_texture(name, ColorImage::from_rgba_unmultiplied(size, &img), options)
        };
        Self {
            pad: tex("pad", include_bytes!("../assets/pad.png")),
            knob: tex("knob", include_bytes!("../assets/knob.png")),
        }
    }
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
    for (id, x, y, w, h, bit) in [
        ("back", 364.0, 180.0, 16.0, 31.0, pad::BACK),
        ("start", 660.0, 180.0, 16.0, 31.0, pad::START),
        ("a", 713.0, 292.0, 42.0, 42.0, pad::BTN_A),
        ("b", 758.0, 247.0, 42.0, 42.0, pad::BTN_B),
        ("x", 668.0, 247.0, 42.0, 42.0, pad::BTN_X),
        ("y", 713.0, 202.0, 42.0, 42.0, pad::BTN_Y),
        ("du", 313.0, 217.0, 35.0, 44.0, pad::DPAD_UP),
        ("dd", 313.0, 277.0, 35.0, 44.0, pad::DPAD_DOWN),
        ("dl", 283.0, 247.0, 44.0, 35.0, pad::DPAD_LEFT),
        ("dr", 343.0, 247.0, 44.0, 35.0, pad::DPAD_RIGHT),
    ] {
        let rounding = if id.len() == 1 { 21.0 } else { 7.0 };
        if key(ui, id, v.rect(x, y, w, h), lit(bit), rounding) {
            s.buttons |= bit;
        }
    }

    (s.lx, s.ly) = stick(ui, art, &v, "ls", 409.0, (out.lx, out.ly), lit(pad::L3));
    (s.rx, s.ry) = stick(ui, art, &v, "rs", 615.0, (out.rx, out.ry), lit(pad::R3));
    s
}

/// A face, D-pad or menu key; lit or held keys glow.
fn key(ui: &mut Ui, id: &str, rect: Rect, lit: bool, rounding: f32) -> bool {
    let resp = ui
        .interact(rect, ui.scope_id().with(("pad", id)), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::PointingHand);
    let down = resp.is_pointer_button_down_on();
    let r = rounding.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let p = ui.painter();
    if lit || down {
        p.add(Shape::Rect(egui::epaint::RectShape::filled(rect.expand(5.0), r + 5.0, theme::CYAN.gamma_multiply(0.55)).with_blur_width(12.0)));
        p.rect_filled(rect, r, theme::CYAN.gamma_multiply(0.5));
        p.rect_stroke(rect, r, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
    } else if resp.hovered() {
        p.rect_stroke(rect, r, Stroke::new(1.5, theme::CYAN), StrokeKind::Outside);
    }
    down
}

/// Visible part of a left shoulder key: x, top y, bottom y (the shapes in render_pad.py).
type Curve = [(f32, f32, f32)];
const TRIGGER: [(f32, f32, f32); 7] = [
    (281.0, 151.0, 152.5), (291.0, 142.0, 146.7), (303.0, 134.5, 142.0), (317.0, 129.0, 138.5),
    (332.0, 127.0, 137.0), (346.0, 129.0, 137.0), (356.0, 135.0, 138.5),
];
const BUMPER: [(f32, f32, f32); 7] = [
    (274.0, 162.0, 163.0), (280.0, 153.0, 160.0), (290.0, 147.0, 157.0), (305.0, 141.5, 153.0),
    (322.0, 138.0, 149.0), (338.0, 136.8, 147.0), (360.0, 140.5, 147.0),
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
    let on_a_key = y >= edge(&TRIGGER, |c| c.1).min(edge(&BUMPER, |c| c.1)) - SLACK && y <= edge(&BUMPER, |c| c.2) + SLACK;
    on_a_key.then(|| y >= edge(&BUMPER, |c| c.1))
}

/// The trigger and bumper of one side, which peek out above the shell. They are
/// curved, so they share one click area and the pointer decides. Returns which is held.
fn shoulders(ui: &mut Ui, v: &View, right: bool, trigger_lit: bool, bumper_lit: bool) -> (bool, bool) {
    let mirror = |x: f32| if right { 1024.0 - x } else { x };
    let resp = ui
        .interact(v.rect(mirror(318.0), 143.5, 90.0, 39.0), ui.scope_id().with(("pad", "shoulders", right)), Sense::click_and_drag());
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
        glow.colored_vertex(a, theme::CYAN.gamma_multiply(0.75));
        glow.colored_vertex(b, theme::CYAN.gamma_multiply(0.45));
        if i > 0 {
            glow.add_triangle(2 * i - 2, 2 * i - 1, 2 * i);
            glow.add_triangle(2 * i - 1, 2 * i, 2 * i + 1);
        }
    }
    outline.extend(bottom.into_iter().rev());
    let p = ui.painter();
    if on {
        p.add(glow);
        p.add(Shape::closed_line(outline.clone(), Stroke::new(6.0, theme::CYAN.gamma_multiply(0.3))));
        p.add(Shape::closed_line(outline, Stroke::new(1.8, Color32::WHITE)));
    } else {
        p.add(Shape::closed_line(outline, Stroke::new(1.5, theme::CYAN)));
    }
}

/// One analog stick. The knob follows the real output; dragging requests a value.
fn stick(ui: &mut Ui, art: &Art, v: &View, id: &str, x: f32, out: (i16, i16), pressed: bool) -> (f32, f32) {
    let rect = v.rect(x, 327.0, 102.0, 102.0);
    let center = rect.center();
    let travel = TRAVEL * v.k;
    let resp = ui
        .interact(rect, ui.scope_id().with(("pad", id)), Sense::drag())
        .on_hover_cursor(CursorIcon::Grab);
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
    let r = KNOB_R * v.k;
    let p = ui.painter();
    p.circle_filled(knob + vec2(0.0, 4.0 * v.k), r, Color32::from_black_alpha(70));
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    p.image(art.knob.id(), Rect::from_center_size(knob, Vec2::splat(r * 2.0)), uv, Color32::WHITE);
    if out != (0, 0) || pressed {
        p.circle_stroke(knob, r, Stroke::new(2.0, Color32::WHITE));
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, Event, PointerButton, RawInput};

    #[test]
    fn shoulder_keys_split_along_their_curve() {
        // The trigger's low outer end belongs to the trigger, not the bumper.
        assert_eq!(shoulder_at(291.0, 144.0), Some(false));
        assert_eq!(shoulder_at(332.0, 130.0), Some(false));
        assert_eq!(shoulder_at(332.0, 142.0), Some(true));
        assert_eq!(shoulder_at(280.0, 157.0), Some(true));
        assert_eq!(shoulder_at(362.0, 145.0), Some(true));
        // Empty space above and the shell below press nothing.
        assert_eq!(shoulder_at(281.0, 126.0), None);
        assert_eq!(shoulder_at(355.0, 160.0), None);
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
            (at(291.0, 144.0), Screen { lt: 255, ..none }),
            (at(332.0, 139.0), Screen { buttons: pad::LB, ..none }),
            (at(733.0, 144.0), Screen { rt: 255, ..none }),
            (at(692.0, 139.0), Screen { buttons: pad::RB, ..none }),
            (at(281.0, 126.0), none),
        ] {
            frame(vec![Event::PointerMoved(pos)]);
            assert_eq!(frame(vec![button(pos, true)]), want, "{pos:?}");
            frame(vec![button(pos, false)]);
            assert_eq!(frame(vec![]), none, "{pos:?} stayed held");
        }

        // Pressed on the trigger, then slid onto the bumper: still only the trigger.
        let (from, to) = (at(332.0, 130.0), at(332.0, 142.0));
        frame(vec![Event::PointerMoved(from)]);
        frame(vec![button(from, true)]);
        assert_eq!(frame(vec![Event::PointerMoved(to)]), Screen { lt: 255, ..none });
        frame(vec![button(to, false)]);
        assert_eq!(frame(vec![]), none);
    }
}
