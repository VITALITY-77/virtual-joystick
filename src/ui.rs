//! The window: the controller page (title, pad, labels, four panels), the other
//! pages and the footer. Laid out like a console controller-settings screen.

use crate::backdrop::{Backdrop, Moment, Pictures};
use crate::config::{self, Binding, Config, Control, Loaded};
use crate::engine::{Engine, Link, Msg, Screen, Status};
use crate::glass::{beam, Glass};
use crate::{keys, padview, phone};
use eframe::egui::{
    self, pos2, vec2, Align, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, Rect, RichText, Role, Sense, Stroke, Ui, Vec2, WidgetInfo,
};
use std::net::IpAddr;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const DRIVER_URL: &str = "https://github.com/nefarius/ViGEmBus/releases";

pub mod theme {
    use eframe::egui::Color32;
    pub const BG: Color32 = Color32::from_rgb(6, 16, 32);
    /// Popups and tooltips: nearly opaque, they sit on top of other content.
    pub const SURFACE: Color32 = Color32::from_rgba_unmultiplied_const(20, 32, 80, 245);
    /// Buttons and fields, then the same hovered: clear capsules without a border.
    pub const SURFACE_2: Color32 = Color32::from_rgba_unmultiplied_const(190, 215, 255, 34);
    pub const SURFACE_3: Color32 = Color32::from_rgba_unmultiplied_const(200, 225, 255, 56);
    /// Glass tints: panels with text, the footer's selected tab, a mode that is on, errors,
    /// Stop and a refused key.
    pub const GLASS: Color32 = Color32::from_rgba_unmultiplied_const(8, 18, 44, 118);
    pub const GLASS_TAB: Color32 = Color32::from_rgba_unmultiplied_const(50, 96, 176, 130);
    pub const GLASS_ON: Color32 = Color32::from_rgba_unmultiplied_const(0, 106, 180, 200);
    pub const GLASS_BAD: Color32 = Color32::from_rgba_unmultiplied_const(74, 14, 32, 190);
    pub const GLASS_STOP: Color32 = Color32::from_rgba_unmultiplied_const(200, 26, 52, 190);
    pub const GLASS_WARN: Color32 = Color32::from_rgba_unmultiplied_const(50, 34, 10, 236);
    pub const TEXT: Color32 = Color32::from_rgb(236, 244, 255);
    pub const MUTED: Color32 = Color32::from_rgb(184, 210, 236);
    pub const ACCENT: Color32 = Color32::from_rgb(32, 160, 240);
    /// Highlights.
    pub const CYAN: Color32 = Color32::from_rgb(90, 214, 250);
    pub const GOOD: Color32 = Color32::from_rgb(74, 222, 128);
    pub const WARN: Color32 = Color32::from_rgb(255, 206, 70);
    pub const BAD: Color32 = Color32::from_rgb(255, 132, 132);
    /// The PlayStation shapes.
    pub const TRIANGLE: Color32 = Color32::from_rgb(64, 226, 200);
    pub const SQUARE: Color32 = Color32::from_rgb(236, 150, 226);
    pub const CIRCLE: Color32 = Color32::from_rgb(255, 130, 146);
    pub const CROSS: Color32 = Color32::from_rgb(140, 184, 255);
}
use theme::*;

/// Corner radius of the glass cards. Shapes inside use the rest of it, so the curves run parallel.
const RADIUS: f32 = 22.0;
/// Corner radius of buttons and fields: half their height, so they are capsules.
const CAPSULE: u8 = 14;

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Controller,
    Keyboard,
    Routines,
    Phone,
    Settings,
}

#[derive(Clone, Copy, PartialEq)]
enum Rebind {
    /// A binding that is only created once a usable key is pressed.
    New(Control),
    Binding(usize),
    Hotkey(usize),
}

pub struct App {
    engine: Engine,
    cfg: Config,
    path: PathBuf,
    tab: Tab,
    screen: Screen,
    rebind: Option<Rebind>,
    /// Settings changed but not yet written to disk (written once the mouse is up).
    dirty: bool,
    save_failed: Option<Instant>,
    can_save: bool,
    art: Option<padview::Art>,
    /// The picture that the phone's camera reads, and the address in it.
    qr: Option<(String, egui::TextureHandle)>,
    /// This PC's address, and when it was looked up: it changes with the network.
    address: Option<(Instant, Option<IpAddr>)>,
    backdrop: Option<Backdrop>,
    /// The backdrop's pictures, once there are any.
    pictures: Option<Pictures>,
    /// Stands in for them if the graphics driver cannot draw the backdrop.
    plain: Option<egui::TextureHandle>,
    /// Follows the pointer softly, from -1 to 1 across the window.
    view: Vec2,
    /// Seconds the backdrop has been moving. It stands still while nobody looks at it.
    time: f64,
    /// The frame before this one, while it moves.
    moved: Option<Instant>,
    /// Windows' own "Animation effects" setting.
    motion: bool,
    /// Short message about the last rejected rebind.
    notice: Option<String>,
}

/// The heavier font, for titles.
fn heavy() -> FontFamily {
    FontFamily::Name("heavy".into())
}

/// The fonts of Windows; the built-in ones stay as a fallback.
fn load_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let built_in = fonts.families[&FontFamily::Proportional].clone();
    let folder = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    for (family, file) in [(FontFamily::Proportional, "segoeui.ttf"), (heavy(), "seguisb.ttf")] {
        let mut names = built_in.clone();
        if let Ok(bytes) = std::fs::read(folder.join(file)) {
            let mut font = egui::FontData::from_owned(bytes);
            font.tweak.y_offset_factor = -0.06; // it sits low in its line
            fonts.font_data.insert(file.into(), font.into());
            names.insert(0, file.into());
        }
        fonts.families.insert(family, names);
    }
    ctx.set_fonts(fonts);
}

fn apply_theme(ctx: &egui::Context) {
    load_fonts(ctx);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(10.0, 9.0);
        style.spacing.button_padding = vec2(12.0, 5.0);
        style.spacing.interact_size.y = 28.0;
        style.spacing.icon_width = 18.0;
        style.spacing.icon_width_inner = 10.0;
        // The fade is painted in one flat colour, which shows as a dark band on the backdrop.
        style.spacing.scroll.fade.strength = 0.0;
        let v = &mut style.visuals;
        v.panel_fill = BG;
        v.window_fill = SURFACE;
        v.window_stroke = Stroke::new(1.0, SURFACE_3);
        v.window_corner_radius = CornerRadius::same(CAPSULE + 6);
        v.menu_corner_radius = CornerRadius::same(CAPSULE + 6);
        v.extreme_bg_color = BG;
        v.faint_bg_color = SURFACE;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = ACCENT.gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.hyperlink_color = ACCENT;
        let radius = CornerRadius::same(CAPSULE);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = radius;
        }
        // Borders are hidden, but still take their 1 px. Only a pressed or focused control shows one.
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::TRANSPARENT);
        for (w, fill, border) in [
            (&mut v.widgets.inactive, SURFACE_2, Color32::TRANSPARENT),
            (&mut v.widgets.hovered, SURFACE_3, Color32::TRANSPARENT),
            (&mut v.widgets.active, SURFACE_3, CYAN),
            (&mut v.widgets.open, SURFACE_3, Color32::TRANSPARENT),
        ] {
            w.bg_fill = SURFACE_3.blend(fill); // radio buttons: small, so brighter
            w.fg_stroke.color = Color32::WHITE;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0, border);
        }
    });
}

/// The glass and the backdrop behind it at this moment: what every panel needs to paint itself.
struct Look {
    glass: Glass,
    screen: Rect,
    /// Seconds, for the light around the modes that are on.
    time: f64,
}

impl Look {
    fn panel(&self, rect: Rect, radius: f32, tint: Color32) -> egui::Shape {
        self.glass.panel(rect, radius, tint)
    }

    /// Lays out `add`, then puts glass of that size behind it.
    fn card(&self, ui: &mut Ui, margin: i8, tint: Color32, add: impl FnOnce(&mut Ui)) {
        let behind = ui.painter().add(egui::Shape::Noop);
        let rect = Frame::new().inner_margin(Margin::same(margin)).show(ui, add).response.rect;
        if ui.is_rect_visible(rect) {
            ui.painter().set(behind, self.panel(rect, RADIUS, tint));
        }
    }
}

fn card(ui: &mut Ui, look: &Look, add: impl FnOnce(&mut Ui)) {
    look.card(ui, 15, GLASS, |ui| {
        ui.set_min_width(ui.available_width());
        ui.vertical(add); // columns stretch the gaps between words, this does not
    });
}

/// The first card of a page: switches its mode on or off, and says what the mode does.
fn mode_card(ui: &mut Ui, look: &Look, on: bool, name: &str, text: &str) -> bool {
    let mut clicked = false;
    card(ui, look, |ui| {
        ui.horizontal(|ui| {
            clicked = switch(ui, on, name).clicked();
            ui.vertical(|ui| {
                ui.label(title(name));
                ui.label(caption(text));
            });
        });
    });
    clicked
}

fn error_card(ui: &mut Ui, look: &Look, add: impl FnOnce(&mut Ui)) {
    look.card(ui, 13, GLASS_BAD, add);
}

/// A pill-shaped glass button.
fn pill_button(ui: &mut Ui, look: &Look, text: RichText, tint: Color32) -> egui::Response {
    // The stroke is invisible but keeps the size of a normal button.
    let button = egui::Button::new(text).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, Color32::TRANSPARENT)).wrap_mode(egui::TextWrapMode::Extend);
    let behind = ui.painter().add(egui::Shape::Noop);
    let resp = ui.add(button).on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().set(behind, button_glass(ui, look, &resp, resp.rect, tint));
    resp
}

/// The glass of a button: brighter under the pointer, and it swells a little while pressed.
fn button_glass(ui: &Ui, look: &Look, resp: &egui::Response, rect: Rect, tint: Color32) -> egui::Shape {
    let ease = |name: &str, on: bool| ui.ctx().animate_bool_with_time(resp.id.with(name), on, 0.12);
    let (hover, press) = (ease("hover", resp.hovered()), ease("press", resp.is_pointer_button_down_on()));
    let rect = rect.expand(2.0 * press);
    let radius = rect.height() / 2.0;
    let glass = look.panel(rect, radius, tint.blend(SURFACE_2.gamma_multiply(hover + 0.6 * press)));
    if !resp.has_focus() {
        return glass;
    }
    vec![glass, egui::epaint::RectShape::stroke(rect, radius, Stroke::new(1.5, CYAN), egui::StrokeKind::Inside).into()].into()
}

/// A mode that can be on or off, as a glass capsule: dial, name, state and hotkey. A light runs
/// around it while it is on. `left` is the share of the wait that is left.
fn mode_button(ui: &mut Ui, look: &Look, place: Rect, name: &str, (on, state): (bool, &str), left: Option<f32>, hotkey: &str) -> egui::Response {
    let resp = ui.interact(place, ui.scope_id().with(("mode", name)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| WidgetInfo::selected(Role::Switch, true, on, name));
    let lit = ui.ctx().animate_bool_with_time(resp.id.with("lit"), on, 0.25);
    let glass = button_glass(ui, look, &resp, place, GLASS.lerp_to_gamma(GLASS_ON, lit));
    let p = ui.painter();
    p.add(glass);
    if on {
        p.add(beam(place, place.height() / 2.0, look.time));
    }
    let y = place.center().y;
    dial(p, pos2(place.left() + 17.0, y), 6.5, if on { Some(left.unwrap_or(1.0)) } else { None });
    p.text(pos2(place.left() + 33.0, y), egui::Align2::LEFT_CENTER, name, FontId::new(13.5, heavy()), Color32::WHITE);
    let cap = key_cap(p, pos2(place.right() - 6.0, y), egui::Align2::RIGHT_CENTER, place.height() - 10.0, hotkey, TEXT);
    p.text(pos2(cap.left() - 9.0, y), egui::Align2::RIGHT_CENTER, state, FontId::proportional(13.5), if on { Color32::WHITE } else { MUTED });
    resp
}

/// A small ring. `Some(share)` fills that much of it, from the top.
fn dial(p: &egui::Painter, center: egui::Pos2, radius: f32, share: Option<f32>) {
    p.circle_stroke(center, radius, Stroke::new(2.4, SURFACE_3));
    let Some(share) = share.map(|s| s.clamp(0.0, 1.0)) else { return };
    if share >= 1.0 {
        p.circle_stroke(center, radius, Stroke::new(2.4, Color32::WHITE));
        return;
    }
    let arc = (0..=32u8).map(|i| center + radius * Vec2::angled(std::f32::consts::TAU * (share * f32::from(i) / 32.0 - 0.25))).collect();
    p.add(egui::Shape::line(arc, Stroke::new(2.4, Color32::WHITE)));
}

/// The name of a key on a small capsule. Returns the capsule.
fn key_cap(p: &egui::Painter, at: egui::Pos2, align: egui::Align2, height: f32, key: &str, color: Color32) -> Rect {
    let text = p.layout_no_wrap(key.into(), FontId::proportional((height * 0.6).clamp(11.0, 14.0)), color);
    let cap = align.anchor_size(at, vec2((text.size().x + 16.0).max(height), height));
    p.rect_filled(cap, height / 2.0, SURFACE_2);
    p.galley(cap.center() - text.size() / 2.0, text, color);
    cap
}

/// How long the message that everything has stopped stays.
const STOPPED_SECS: f32 = 2.8;

/// Says that Stop worked: a dark capsule that springs out of the top edge and goes back.
fn stopped_message(ctx: &egui::Context, screen: Rect, since: f32, motion: bool) {
    if since >= STOPPED_SECS {
        return;
    }
    let in_front = ctx.input(|i| i.focused);
    ctx.request_repaint_after(Duration::from_millis(if !motion { 250 } else if in_front { 0 } else { 50 }));
    // A spring that passes its goal once and comes to rest.
    let spring = |t: f32| 1.0 - (-9.0 * t).exp() * ((11.0 * t).cos() + 0.8 * (11.0 * t).sin());
    let open = if motion { spring(since).min(spring((STOPPED_SECS - since) * 1.5)).max(0.0) } else { 1.0 };
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("stopped")));
    let size = vec2(egui::lerp(120.0..=430.0, open), egui::lerp(20.0..=54.0, open));
    let rect = Rect::from_center_size(pos2(screen.center().x, screen.top() + egui::lerp(-30.0..=33.0, open)), size);
    let p = p.with_clip_rect(screen);
    p.add(egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(150) }.as_shape(rect, CornerRadius::same(26)));
    p.rect_filled(rect, rect.height() / 2.0, Color32::BLACK);
    p.rect_stroke(rect, rect.height() / 2.0, Stroke::new(1.0, SURFACE_3), egui::StrokeKind::Inside);
    let ink = ((open - 0.6) / 0.4).clamp(0.0, 1.0);
    let p = p.with_clip_rect(rect.intersect(screen));
    let dot = pos2(rect.left() + 28.0, rect.center().y);
    p.circle_filled(dot, 13.0, BAD.gamma_multiply(0.25 * ink));
    p.rect_filled(Rect::from_center_size(dot, Vec2::splat(9.0)), 2.0, BAD.gamma_multiply(ink));
    p.text(pos2(rect.left() + 52.0, rect.center().y - 9.0), egui::Align2::LEFT_CENTER, "Everything stopped", FontId::new(15.0, heavy()), Color32::WHITE.gamma_multiply(ink));
    p.text(pos2(rect.left() + 52.0, rect.center().y + 10.0), egui::Align2::LEFT_CENTER, "All buttons released. Mapping, routines and phone link are off.", FontId::proportional(12.5), MUTED.gamma_multiply(ink));
}

fn control_combo(ui: &mut Ui, salt: (&str, usize), control: &mut Control) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(salt).width(190.0).selected_text(control.label()).show_ui(ui, |ui| {
        for c in Control::ALL {
            changed |= ui.selectable_value(control, c, c.label()).changed();
        }
    });
    changed
}

fn title(text: &str) -> RichText {
    RichText::new(text).size(15.0).family(heavy()).color(Color32::WHITE)
}

fn caption(text: &str) -> RichText {
    RichText::new(text).size(12.0).color(MUTED)
}

/// 90.0 -> "1 min 30 s", 240.0 -> "4 min", 2.5 -> "2.5 s".
fn show_secs(secs: f64) -> String {
    let secs = (secs * 100.0).round() / 100.0;
    let (min, rest) = ((secs / 60.0).floor(), (secs % 60.0 * 100.0).round() / 100.0);
    match (min > 0.0, rest > 0.0) {
        (true, true) => format!("{min} min {rest} s"),
        (true, false) => format!("{min} min"),
        _ => format!("{rest} s"),
    }
}

/// Reads "240", "240 s", "500 ms", "4 min", "4 min 30 s" and "4:30".
fn read_secs(text: &str) -> Option<f64> {
    let text = text.trim().to_lowercase().replace(',', ".");
    let number = |s: &str| s.trim().parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0);
    if let Some(ms) = text.strip_suffix("ms") {
        return number(ms).map(|ms| ms / 1000.0);
    }
    if let Some((min, secs)) = text.split_once(':').or_else(|| text.split_once('m')) {
        let secs = secs.trim_start_matches(char::is_alphabetic).trim_end_matches(char::is_alphabetic).trim();
        return Some(number(min)? * 60.0 + if secs.is_empty() { 0.0 } else { number(secs)? });
    }
    number(text.trim_end_matches(char::is_alphabetic))
}

/// Time left as m:ss, rounded up so that it ends on 0:01.
fn countdown(at: Instant) -> String {
    let left = at.saturating_duration_since(Instant::now()).as_secs_f64().ceil() as u64;
    format!("{}:{:02}", left / 60, left % 60)
}

/// The wait until one of these countdowns shows another second: to draw them more often would
/// take time from the game in front. Never less than a quarter of a second.
fn next_second(left: impl Iterator<Item = Duration>) -> Option<Duration> {
    // A bit late rather than early, or the old second would still be there.
    left.map(|left| Duration::from_nanos(left.subsec_nanos().into()) + Duration::from_millis(5)).min().map(|wait| wait.max(Duration::from_millis(250)))
}

/// The share of the wait before a press that is still left.
fn share_left(at: Instant, a: &config::AutoAction) -> f32 {
    let wait = if a.random { a.max_secs } else { a.min_secs };
    at.saturating_duration_since(Instant::now()).as_secs_f32() / wait
}

/// iOS-style switch with a capsule knob.
fn switch(ui: &mut Ui, on: bool, name: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(50.0, 24.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::Switch, true, on, name));
    let t = ui.ctx().animate_bool_responsive(resp.id, on);
    ui.painter().rect_filled(rect, 12.0, SURFACE_3.lerp_to_gamma(ACCENT, t));
    if resp.has_focus() {
        ui.painter().rect_stroke(rect, 12.0, Stroke::new(1.5, CYAN), egui::StrokeKind::Outside);
    }
    let x = egui::lerp((rect.left() + 16.0)..=(rect.right() - 16.0), t);
    ui.painter().rect_filled(Rect::from_center_size(pos2(x, rect.center().y), vec2(28.0, 20.0)), 10.0, Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A switch for a setting, with a label that can be clicked too.
fn toggle(ui: &mut Ui, on: &mut bool, text: &str) -> egui::Response {
    let mut resp = ui.horizontal(|ui| switch(ui, *on, text) | ui.add(egui::Label::new(RichText::new(text).color(TEXT)).sense(Sense::CLICK))).inner;
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp
}

/// Painted remove icon (no font glyph needed), red on hover.
fn remove_icon(ui: &mut Ui, what: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, what));
    let hot = resp.hovered() || resp.has_focus();
    if hot {
        ui.painter().rect_filled(rect, CAPSULE, BAD.gamma_multiply(0.2));
    }
    let c = rect.center();
    let stroke = Stroke::new(1.6, if hot { BAD } else { MUTED });
    ui.painter().line_segment([c + vec2(-4.5, -4.5), c + vec2(4.5, 4.5)], stroke);
    ui.painter().line_segment([c + vec2(-4.5, 4.5), c + vec2(4.5, -4.5)], stroke);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(what)
}

fn pill(ui: &mut Ui, look: &Look, color: Color32, text: &str) {
    let behind = ui.painter().add(egui::Shape::Noop);
    let resp = Frame::new().inner_margin(Margin::symmetric(11, 4)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 3.5, color);
            ui.label(RichText::new(text).color(color).size(13.0));
        });
    }).response;
    // As high as the buttons next to it. Navy under the status colour keeps the text readable.
    let rect = resp.rect.shrink2(vec2(0.0, 4.0));
    ui.painter().set(behind, look.panel(rect, rect.height() / 2.0, GLASS.blend(color.gamma_multiply(0.2))));
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, loaded: Loaded, path: PathBuf) -> Self {
        apply_theme(&cc.egui_ctx);
        crate::hook::drop_raw_input();
        crate::dark_title_bar();
        let Loaded { cfg, note, failed, can_save } = loaded;
        if cfg.always_on_top {
            cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        }
        let engine = Engine::start(cfg.clone(), cc.egui_ctx.clone());
        engine.send(Msg::Note { level: if failed { "ERROR" } else { "INFO" }, text: note });
        let notice = failed.then(|| "Your settings file could not be read, so defaults are in use. See Settings.".into());
        Self { can_save, notice, ..Self::with_engine(engine, cfg, path) }
    }

    fn with_engine(engine: Engine, cfg: Config, path: PathBuf) -> Self {
        Self {
            engine,
            cfg,
            path,
            tab: Tab::Controller,
            screen: Screen::default(),
            rebind: None,
            dirty: false,
            save_failed: None,
            can_save: true,
            art: None,
            qr: None,
            address: None,
            backdrop: None,
            pictures: None,
            plain: None,
            view: Vec2::ZERO,
            time: 0.0,
            moved: None,
            motion: crate::animations_on(),
            notice: None,
        }
    }

    /// Applies the settings now; `save_if_idle` writes them to disk.
    fn commit(&mut self) {
        self.engine.send(Msg::SetConfig(Box::new(self.cfg.clone())));
        self.dirty = self.can_save;
    }

    /// Saves once the mouse is up. A failure (file locked, read-only folder) is
    /// logged once and retried every few seconds.
    fn save_if_idle(&mut self, ctx: &egui::Context) {
        const RETRY: Duration = Duration::from_secs(3);
        if !self.dirty || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        if self.save_failed.is_some_and(|at| at.elapsed() < RETRY) {
            ctx.request_repaint_after(RETRY);
            return;
        }
        match self.cfg.save(&self.path) {
            Ok(()) => {
                self.dirty = false;
                self.save_failed = None;
            }
            Err(e) => {
                if self.save_failed.replace(Instant::now()).is_none() {
                    let text = format!("Cannot save settings to {}: {e}. Retrying", self.path.display());
                    self.engine.send(Msg::Note { level: "ERROR", text });
                }
                ctx.request_repaint_after(RETRY);
            }
        }
    }

    fn begin_rebind(&mut self, target: Rebind) {
        self.notice = None;
        self.rebind = Some(target);
        self.engine.send(Msg::Capture(true));
    }

    fn cancel_rebind(&mut self) {
        self.notice = None;
        if self.rebind.take().is_some() {
            self.engine.send(Msg::Capture(false));
        }
    }

    /// Starts a rebind, or cancels it when this target is already waiting.
    fn toggle_rebind(&mut self, target: Rebind) {
        if self.rebind == Some(target) {
            self.cancel_rebind();
        } else {
            self.begin_rebind(target);
        }
    }

    /// The user went to another window: the next key they press is not meant for us.
    fn capture_key(&mut self, ctx: &egui::Context, captured: Option<u32>) {
        if self.rebind.is_some() && !ctx.input(|i| i.focused) {
            self.cancel_rebind();
        }
        if let Some(vk) = captured {
            self.finish_rebind(vk);
        }
    }

    fn finish_rebind(&mut self, vk: u32) {
        let Some(target) = self.rebind else { return };
        if vk == keys::ESC {
            self.cancel_rebind();
            return;
        }
        // Alt is refused: it is how Alt+Tab to the game starts.
        let problem = match keys::vk_name(vk).filter(|name| !name.ends_with("Alt")) {
            None => "That key can't be used. Try another, or press Esc to cancel.".into(),
            Some(name) => {
                let hotkey = self.cfg.hotkeys().iter().enumerate().any(|(i, k)| target != Rebind::Hotkey(i) && **k == name);
                let bound = self.cfg.bindings.iter().enumerate().any(|(i, b)| target != Rebind::Binding(i) && b.key == name);
                if hotkey || bound {
                    format!("{name} is already used. Pick another key, or press Esc to cancel.")
                } else {
                    match target {
                        Rebind::New(control) => self.cfg.bindings.push(Binding { key: name, control }),
                        Rebind::Binding(i) => {
                            if let Some(b) = self.cfg.bindings.get_mut(i) {
                                b.key = name;
                            }
                        }
                        Rebind::Hotkey(0) => self.cfg.keyboard_hotkey = name,
                        Rebind::Hotkey(1) => self.cfg.automation_hotkey = name,
                        Rebind::Hotkey(_) => self.cfg.stop_hotkey = name,
                    }
                    self.rebind = None;
                    self.notice = None;
                    self.commit();
                    return;
                }
            }
        };
        // Refused: keep waiting for another key.
        self.begin_rebind(target);
        self.notice = Some(problem);
    }

    fn key_button(&mut self, ui: &mut Ui, target: Rebind, current: &str) {
        let waiting = self.rebind == Some(target);
        let text = if waiting {
            RichText::new("Press a key (Esc cancels)").color(WARN)
        } else if current.is_empty() {
            RichText::new("not set").color(MUTED)
        } else {
            RichText::new(current).family(heavy())
        };
        let button = egui::Button::new(text).min_size(vec2(150.0, 28.0));
        if ui.add(button).clicked() {
            self.toggle_rebind(target);
        }
    }

    // ---- sections --------------------------------------------------------

    /// Status and connection on the left, Stop on the right.
    fn corner_controls(&mut self, ui: &mut Ui, st: &Status, look: &Look) {
        ui.horizontal(|ui| {
            let who = st.user_index.map_or(String::new(), |i| format!(", player {}", i + 1));
            let (color, text) = match st.link() {
                Link::Connected => (GOOD, format!("Connected{who}")),
                Link::NoDriver => (BAD, "Driver not installed".into()),
                Link::Connecting => (WARN, "Connecting".into()),
                Link::Unplugged => (WARN, "Not connected".into()),
            };
            pill(ui, look, color, &text);
            let (label, msg) = match st.link() {
                Link::Connected | Link::Connecting => ("Disconnect", Msg::Disconnect),
                Link::NoDriver | Link::Unplugged => ("Connect", Msg::Connect),
            };
            if pill_button(ui, look, RichText::new(label), GLASS).clicked() {
                self.engine.send(msg);
            }
            if st.phone.as_ref().is_some_and(|p| p.playing) {
                pill(ui, look, CYAN, "Phone");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let tip = format!("Release every button and turn off keyboard mapping, routines and the phone link. {} does the same from any window.", self.cfg.stop_hotkey);
                let text = RichText::new(format!("Stop  {}", self.cfg.stop_hotkey)).family(heavy()).color(Color32::WHITE);
                if pill_button(ui, look, text, GLASS_STOP).on_hover_text(tip).clicked() {
                    self.engine.send(Msg::Stop);
                }
            });
        });
    }

    /// One clickable control label with its key. `right` mirrors it.
    fn control_label(&mut self, ui: &mut Ui, rect: Rect, control: Control, text: &str, icon: Option<Color32>, right: bool) {
        let index = self.cfg.bindings.iter().position(|b| b.control == control);
        let target = index.map_or(Rebind::New(control), Rebind::Binding);
        let waiting = self.rebind == Some(target);
        let resp = ui
            .interact(rect, ui.scope_id().with(("label", text, control.label())), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{}: click, then press a key", control.label()));
        let key = if waiting { "Press a key" } else { index.map_or("–", |i| self.cfg.bindings[i].key.as_str()) };
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{}: {key}", control.label())));
        let p = ui.painter();
        if waiting || resp.hovered() || resp.has_focus() {
            p.rect_filled(rect, (RADIUS - 6.0).min(rect.height() / 2.0), if waiting { GLASS_WARN } else { SURFACE_2 });
        }
        let font = FontId::proportional((rect.height() * 0.56).clamp(12.0, 15.0));
        let (y, pad) = (rect.center().y, 8.0);
        let mut x = pad;
        if let Some(color) = icon {
            symbol(p, control, pos2(rect.left() + pad + 10.0, y), color);
            x += 32.0;
        }
        let (left_align, right_align) = (egui::Align2::LEFT_CENTER, egui::Align2::RIGHT_CENTER);
        let (label_at, a) = if right { (rect.right() - x, right_align) } else { (rect.left() + x, left_align) };
        p.text(pos2(label_at, y), a, text, font, TEXT);
        let (cap_x, cap_a) = if right { (rect.left() + pad, left_align) } else { (rect.right() - pad, right_align) };
        key_cap(p, pos2(cap_x, y), cap_a, (rect.height() * 0.8).min(22.0), key, if waiting { WARN } else { TEXT });
        if resp.clicked() {
            self.toggle_rebind(target);
        }
    }

    fn controller_page(&mut self, ui: &mut Ui, st: &Status, look: &Look) {
        let full = ui.max_rect();
        let c = full.center().x;
        let (w, h) = (full.width(), full.height());
        let text = |ui: &Ui, y: f32, font: FontId, color: Color32, s: &str| {
            ui.painter().text(pos2(c, y), egui::Align2::CENTER_CENTER, s, font, color);
        };
        text(ui, full.top() + 23.0, FontId::new(29.0, heavy()), Color32::WHITE, "Virtual Joystick");
        text(ui, full.top() + 47.0, FontId::proportional(13.0), MUTED, &format!("Virtual {} controller", self.cfg.pad_name()));
        // The next press of all routines, with the share of its wait that is left.
        let next = st.next.iter().zip(&self.cfg.actions).filter_map(|(at, a)| Some((at.as_ref()?, a))).min_by_key(|n| n.0);
        let routines = match next {
            _ if !st.automation_on => "Off".into(),
            Some((at, _)) => countdown(*at),
            None => "On".into(),
        };
        let left = next.map(|(at, a)| share_left(*at, a));
        for (i, name, state, left, key) in [
            (0, "Keyboard mapping", (st.keyboard_on, if st.keyboard_on { "On" } else { "Off" }), None, &self.cfg.keyboard_hotkey),
            (1, "Routines", (st.automation_on, routines.as_str()), left, &self.cfg.automation_hotkey),
        ] {
            let r = Rect::from_center_size(pos2(c + (i as f32 - 0.5) * 260.0, full.top() + 80.0), vec2(248.0, 32.0));
            if mode_button(ui, look, r, name, state, left, key).clicked() {
                self.engine.send(if i == 0 { Msg::SetKeyboard(!st.keyboard_on) } else { Msg::SetAutomation(!st.automation_on) });
            }
        }

        // Four panels along the bottom, the pad between them and the title.
        let panel_h = (h * 0.27).clamp(132.0, 190.0);
        let panels_top = full.bottom() - panel_h - 6.0;
        let pad_rect = Rect::from_min_max(pos2(c - w * 0.23, full.top() + 104.0), pos2(c + w * 0.23, panels_top - 6.0));

        // The controller floats in front of the backdrop: it leans the other way.
        let floating = pad_rect.translate(self.view * vec2(-5.0, -3.0));

        // Side labels with faint lines towards the pad.
        let (lw, lh) = ((w * 0.225).min(290.0), 28.0);
        let step = pad_rect.height() / 4.0;
        let line = Stroke::new(1.0, CYAN.gamma_multiply(0.16));
        for (i, (l, lt, r, rt)) in [
            (Control::Lt, "Left trigger", Control::Rt, "Right trigger"),
            (Control::Lb, "Left bumper", Control::Rb, "Right bumper"),
            (Control::Back, "Select", Control::Start, "Start"),
        ].into_iter().enumerate() {
            let y = pad_rect.top() + step * (i as f32 + 0.5);
            let left = Rect::from_min_size(pos2(full.left() + 40.0, y - lh / 2.0), vec2(lw, lh));
            let right = Rect::from_min_size(pos2(full.right() - 40.0 - lw, y - lh / 2.0), vec2(lw, lh));
            // Where the line meets the picture, from its centre in picture units.
            let k = (pad_rect.width() / padview::SIZE.x).min(pad_rect.height() / padview::SIZE.y);
            let (dx, dy) = [(216.0, -186.0), (240.0, -164.0), (262.0, -131.0)][i];
            ui.painter().line_segment([pos2(left.right() + 6.0, y), floating.center() + vec2(-dx, dy) * k], line);
            ui.painter().line_segment([pos2(right.left() - 6.0, y), floating.center() + vec2(dx, dy) * k], line);
            self.control_label(ui, left, l, lt, None, false);
            self.control_label(ui, right, r, rt, None, true);
        }

        let ctx = ui.ctx().clone();
        let art = self.art.get_or_insert_with(|| padview::Art::load(&ctx));
        let wanted = padview::show(ui, art, floating, &st.output);
        if wanted != self.screen {
            self.screen = wanted;
            self.engine.send(Msg::Screen(wanted));
        }

        type Row = (Control, &'static str, Option<Color32>);
        let panels: [(&str, &[Row]); 4] = [
            ("", &[(Control::DpadUp, "D-pad up", Some(CYAN)), (Control::DpadLeft, "D-pad left", Some(CYAN)), (Control::DpadRight, "D-pad right", Some(CYAN)), (Control::DpadDown, "D-pad down", Some(CYAN))]),
            ("Left stick", &[(Control::LeftUp, "Up", None), (Control::LeftDown, "Down", None), (Control::LeftLeft, "Left", None), (Control::LeftRight, "Right", None), (Control::L3, "Press (L3)", None)]),
            ("Right stick", &[(Control::RightUp, "Up", None), (Control::RightDown, "Down", None), (Control::RightLeft, "Left", None), (Control::RightRight, "Right", None), (Control::R3, "Press (R3)", None)]),
            ("", &[(Control::Y, "Y button", Some(TRIANGLE)), (Control::X, "X button", Some(SQUARE)), (Control::B, "B button", Some(CIRCLE)), (Control::A, "A button", Some(CROSS))]),
        ];
        let gap = 16.0;
        let pw = (w - 80.0 - gap * 3.0) / 4.0;
        for (i, (title, rows)) in panels.into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(full.left() + 40.0 + i as f32 * (pw + gap), panels_top), vec2(pw, panel_h));
            ui.painter().add(look.panel(r, RADIUS, GLASS));
            let mut top = r.top() + 6.0;
            if !title.is_empty() {
                ui.painter().text(pos2(r.left() + 14.0, top + 11.0), egui::Align2::LEFT_CENTER, title, FontId::new(14.0, heavy()), CYAN);
                top += 23.0;
            }
            let rh = (r.bottom() - 6.0 - top) / rows.len() as f32;
            for (j, (control, label, icon)) in rows.iter().enumerate() {
                let row = Rect::from_min_size(pos2(r.left() + 6.0, top + j as f32 * rh), vec2(pw - 12.0, rh));
                self.control_label(ui, row, *control, label, *icon, false);
            }
        }
        if let Some(n) = &self.notice {
            let r = Rect::from_center_size(pos2(c, panels_top - 20.0), vec2(560.0, 28.0));
            // Nearly opaque: it lies on the controller, which glass does not show.
            ui.painter().add(look.panel(r, 14.0, GLASS_WARN));
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, n, FontId::proportional(14.0), WARN);
        }

        let corner = Rect::from_min_size(full.min + vec2(24.0, 12.0), vec2(w - 48.0, 32.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(corner), |ui| self.corner_controls(ui, st, look));
    }

    fn footer(&mut self, ui: &mut Ui, look: &Look) {
        let bar = footer_bar(look.screen);
        let tabs: [(Tab, Option<Control>, Color32, &str); TABS] = [
            (Tab::Controller, Some(Control::A), CROSS, "Controller"),
            (Tab::Keyboard, Some(Control::X), SQUARE, "Keyboard"),
            (Tab::Routines, Some(Control::Y), TRIANGLE, "Routines"),
            (Tab::Phone, None, CYAN, "Phone"),
            (Tab::Settings, Some(Control::B), CIRCLE, "Settings"),
        ];
        let now = tabs.iter().position(|t| t.0 == self.tab).unwrap_or(0);
        let mut go = None;
        for (x, label, to) in [(bar.left() + 32.0, "L1", (now + TABS - 1) % TABS), (bar.right() - 32.0, "R1", (now + 1) % TABS)] {
            let chip = Rect::from_center_size(pos2(x, bar.center().y), vec2(48.0, 28.0));
            let resp = ui.interact(chip, ui.scope_id().with(label), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, if label == "L1" { "Previous page" } else { "Next page" }));
            ui.painter().rect_filled(chip, CAPSULE, if resp.hovered() || resp.has_focus() { SURFACE_3 } else { SURFACE_2 });
            ui.painter().text(chip.center(), egui::Align2::CENTER_CENTER, label, FontId::proportional(13.0), TEXT);
            if resp.clicked() {
                go = Some(to);
            }
        }
        let cell = |i: f32| Rect::from_center_size(pos2(bar.center().x + (i - (TABS - 1) as f32 / 2.0) * TAB_WIDTH, bar.center().y), vec2(TAB_WIDTH - 4.0, bar.height() - 8.0));
        // The selection flows to a new tab: one end moves faster than the other, then both rest.
        let [fast, slow] = [0.14_f32, 0.26].map(|secs| ui.ctx().animate_value_with_time(ui.scope_id().with(secs.to_bits()), now as f32, secs));
        let chosen = cell(fast).union(cell(slow));
        // Like a drop: the longer it is stretched, the thinner it gets.
        let chosen = chosen.shrink2(vec2(0.0, 5.0 * ((chosen.width() - TAB_WIDTH) / TAB_WIDTH).clamp(0.0, 1.0)));
        ui.painter().add(look.panel(chosen, chosen.height() / 2.0, GLASS_TAB));
        for (i, (_, icon, color, label)) in tabs.iter().enumerate() {
            let cell = cell(i as f32);
            let resp = ui.interact(cell, ui.scope_id().with(("tab", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, i == now, *label));
            let p = ui.painter();
            if resp.has_focus() {
                p.rect_stroke(cell, cell.height() / 2.0, Stroke::new(1.5, CYAN), egui::StrokeKind::Inside);
            }
            let bright = i == now || resp.hovered();
            let text = p.layout_no_wrap((*label).into(), FontId::new(14.0, heavy()), if bright { Color32::WHITE } else { MUTED });
            let left = cell.center().x - (text.size().x + 22.0) / 2.0;
            let at = pos2(left + 6.0, cell.center().y);
            match icon {
                Some(icon) => symbol(p, *icon, at, *color),
                None => {
                    p.rect_stroke(Rect::from_center_size(at, vec2(9.0, 15.0)), 2.5, Stroke::new(1.8, *color), egui::StrokeKind::Middle);
                    p.circle_filled(at + vec2(0.0, 4.2), 1.1, *color);
                }
            }
            p.galley(pos2(left + 22.0, cell.center().y - text.size().y / 2.0), text, TEXT);
            if resp.clicked() {
                go = Some(i);
            }
        }
        if let Some(i) = go {
            self.tab = tabs[i].0;
            self.cancel_rebind();
        }
    }

    fn driver_banner(&self, ui: &mut Ui, look: &Look) {
        error_card(ui, look, |ui| {
            ui.label(title("The ViGEmBus driver is not installed").color(BAD));
            ui.label("Windows cannot create a virtual controller without it. Install it once (needs administrator rights). The controller then connects by itself within half a minute.");
            if ui.button("Open the driver download page").clicked() {
                let _ = std::process::Command::new(std::env::var("SystemRoot").map_or_else(|_| "cmd".into(), |r| format!("{r}\\System32\\cmd.exe"))).args(["/C", "start", "", DRIVER_URL]).spawn();
            }
        });
    }

    fn keyboard_tab(&mut self, ui: &mut Ui, st: &Status, look: &Look) {
        let text = format!("Your keys press controller buttons, in every window except administrator ones. Switch it on or off anywhere with {}.", self.cfg.keyboard_hotkey);
        if mode_card(ui, look, st.keyboard_on, "Keyboard mapping", &text) {
            self.engine.send(Msg::SetKeyboard(!st.keyboard_on));
        }
        ui.add_space(4.0);
        card(ui, look, |ui| {
            ui.horizontal(|ui| {
                ui.label(title("Key bindings"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Reset to defaults").clicked() {
                        self.cancel_rebind();
                        self.cfg.reset_bindings();
                        self.commit();
                    }
                    if ui.button("+ Add").clicked() {
                        self.begin_rebind(Rebind::New(Control::A));
                    }
                });
            });
            ui.add_space(2.0);
            let mut remove = None;
            let mut changed = false;
            egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                if let Some(target @ Rebind::New(control)) = self.rebind {
                    ui.horizontal(|ui| {
                        self.key_button(ui, target, "");
                        ui.label(control.label());
                    });
                }
                let half = self.cfg.bindings.len().div_ceil(2);
                ui.columns(2, |cols| {
                    for (c, ui) in cols.iter_mut().enumerate() {
                        egui::Grid::new(("bindings", c)).num_columns(3).spacing([10.0, 8.0]).show(ui, |ui| {
                            ui.label(caption("Key"));
                            ui.label(caption("Presses"));
                            ui.label("");
                            ui.end_row();
                            for i in (0..self.cfg.bindings.len()).skip(c * half).take(half) {
                                let key = self.cfg.bindings[i].key.clone();
                                self.key_button(ui, Rebind::Binding(i), &key);
                                changed |= control_combo(ui, ("bind", i), &mut self.cfg.bindings[i].control);
                                if remove_icon(ui, "Remove this binding").clicked() {
                                    remove = Some(i);
                                }
                                ui.end_row();
                            }
                        });
                    }
                });
            });
            if let Some(i) = remove {
                self.cancel_rebind();
                self.cfg.bindings.remove(i);
                changed = true;
            }
            if changed {
                self.commit();
            }
        });
    }

    fn routines_tab(&mut self, ui: &mut Ui, st: &Status, look: &Look) {
        let text = format!(
            "Each routine holds one control, waits, and does it again. Switch them on or off anywhere with {}. {} stops everything.",
            self.cfg.automation_hotkey, self.cfg.stop_hotkey
        );
        if mode_card(ui, look, st.automation_on, "Routines", &text) {
            self.engine.send(Msg::SetAutomation(!st.automation_on));
        }
        let problem = match st.link() {
            Link::Connected => None,
            Link::NoDriver => Some("the controller needs its driver first."),
            Link::Connecting => Some("there is no controller right now. The app keeps trying."),
            Link::Unplugged => Some("no controller is connected."),
        };
        if let Some(problem) = problem.filter(|_| st.automation_on) {
            ui.colored_label(WARN, format!("Routines are on, but {problem} Nothing is being pressed."));
        }
        ui.add_space(4.0);
        let mut changed = false;
        let mut remove = None;
        egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
            if self.cfg.actions.is_empty() {
                ui.label(caption("No routines yet. Add one to hold a control again and again."));
            }
            for (i, a) in self.cfg.actions.iter_mut().enumerate() {
                card(ui, look, |ui| {
                    ui.horizontal(|ui| {
                        if switch(ui, a.enabled, "This routine").clicked() {
                            a.enabled = !a.enabled;
                            changed = true;
                        }
                        changed |= control_combo(ui, ("auto", i), &mut a.control);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if remove_icon(ui, "Remove this routine").clicked() {
                                remove = Some(i);
                            }
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(caption("Hold for"));
                        changed |= ui
                            .add(
                                egui::DragValue::new(&mut a.hold_ms)
                                    .range(config::HOLD_MS.0..=config::HOLD_MS.1)
                                    .speed(10.0)
                                    .custom_formatter(|ms, _| show_secs(ms / 1000.0))
                                    .custom_parser(|s| read_secs(s).map(|secs| secs * 1000.0)),
                            )
                            .changed();
                        ui.label(caption("then wait"));
                        let min_changed = ui
                            .add(egui::DragValue::new(&mut a.min_secs).range(config::SECS.0..=config::SECS.1).speed(0.5).custom_formatter(|s, _| show_secs(s)).custom_parser(read_secs))
                            .changed();
                        if a.random {
                            ui.label(caption("to"));
                            let max_changed = ui
                                .add(egui::DragValue::new(&mut a.max_secs).range(config::SECS.0..=config::SECS.1).speed(0.5).custom_formatter(|s, _| show_secs(s)).custom_parser(read_secs))
                                .changed();
                            changed |= max_changed;
                            if max_changed && a.max_secs < a.min_secs {
                                a.min_secs = a.max_secs;
                            }
                        }
                        if min_changed && a.max_secs < a.min_secs {
                            a.max_secs = a.min_secs;
                        }
                        changed |= min_changed;
                        changed |= toggle(ui, &mut a.random, "Random time").on_hover_text("Wait a different time before each press, between two limits").changed();
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (text, color, share) = match st.next.get(i).copied().flatten() {
                                _ if !st.automation_on || !a.enabled => ("Off".into(), MUTED, None),
                                Some(at) => (format!("Next in {}", countdown(at)), CYAN, Some(share_left(at, a))),
                                None => ("Pressing now".into(), GOOD, Some(1.0)),
                            };
                            let (ring, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                            dial(ui.painter(), ring.center(), 8.0, share);
                            ui.label(RichText::new(text).color(color));
                        });
                    });
                });
            }
            if ui.button("+ Add routine").clicked() {
                self.cfg.add_action();
                changed = true;
            }
        });
        if let Some(i) = remove {
            self.cfg.actions.remove(i);
            changed = true;
        }
        if changed {
            self.commit();
        }
    }

    fn phone_tab(&mut self, ui: &mut Ui, st: &Status, look: &Look) {
        let text = "Your phone becomes the controller: touch sticks, buttons and gyro. There is nothing to install, and nothing goes through the internet.";
        if mode_card(ui, look, st.phone.is_some(), "Phone link", text) {
            self.engine.send(Msg::SetPhone(st.phone.is_none()));
        }
        if let Some(e) = &st.phone_error {
            ui.colored_label(WARN, format!("The phone link did not open: {e}."));
        }
        ui.add_space(4.0);
        if let Some(link) = &st.phone {
            let looked = self.address.filter(|(at, _)| at.elapsed() < Duration::from_secs(2));
            let (_, own) = *self.address.insert(looked.unwrap_or_else(|| (Instant::now(), phone::address())));
            ui.ctx().request_repaint_after(Duration::from_secs(2)); // the network may change
            card(ui, look, |ui| {
                let Some(own) = own else {
                    ui.label(title("This PC is in no network").color(WARN));
                    ui.label("Connect it to the same Wi-Fi as your phone, or to the hotspot of your phone.");
                    return;
                };
                let address = format!("http://{own}:{}", link.port);
                ui.horizontal(|ui| {
                    let full = format!("{address}/#{}", link.code);
                    if self.qr.as_ref().is_none_or(|(text, _)| *text != full) {
                        self.qr = qr_picture(ui.ctx(), &full).map(|picture| (full, picture));
                    }
                    if let Some((_, picture)) = &self.qr {
                        let (place, resp) = ui.allocate_exact_size(Vec2::splat(QR_SIZE), Sense::hover());
                        resp.widget_info(|| WidgetInfo::labeled(Role::Image, true, "Code for the camera of the phone"));
                        ui.painter().rect_filled(place, 16.0, Color32::WHITE);
                        let whole = Rect::from_min_max(egui::Pos2::ZERO, pos2(1.0, 1.0));
                        ui.painter().image(picture.id(), place.shrink(6.0), whole, Color32::WHITE);
                    }
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        let (color, text) = if link.playing { (GOOD, "A phone is connected") } else { (WARN, "Waiting for a phone") };
                        ui.label(title(text).color(color));
                        for step in [
                            "1.  Use the same Wi-Fi on both, or connect this PC to the hotspot of your phone.",
                            "2.  Point the camera of your phone at the code and open the link.",
                            "3.  Hold the phone sideways and tap Start.",
                        ] {
                            ui.label(step);
                        }
                        ui.add_space(4.0);
                        ui.label(caption("Without a camera, type this into the browser of the phone:"));
                        ui.horizontal(|ui| {
                            for (what, text) in [("Address", &address), ("Code", &link.code)] {
                                ui.label(caption(what));
                                ui.add(egui::Label::new(RichText::new(text).family(heavy()).size(16.0).color(Color32::WHITE)).selectable(true));
                                ui.add_space(8.0);
                            }
                        });
                    });
                });
            });
            ui.add_space(4.0);
        }
        card(ui, look, |ui| {
            ui.label(title("If the phone cannot open the page"));
            ui.label(caption("Windows asks once whether this app may use the network: choose Allow. If it does not ask any more, open the settings and tick Virtual Joystick, with both Private and Public."));
            ui.label(caption("Gyro needs an encrypted page. The phone warns about it, as this PC makes the certificate itself: tap Advanced, then Continue."));
            if ui.button("Open the firewall settings").clicked() {
                let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
                let _ = std::process::Command::new(format!("{system}\\System32\\control.exe")).args(["/name", "Microsoft.WindowsFirewall", "/page", "pageConfigureApps"]).spawn();
            }
        });
    }

    fn settings_tab(&mut self, ui: &mut Ui, ctx: &egui::Context, look: &Look) {
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            card(ui, look, |ui| {
                ui.label(title("Controller type"));
                ui.label(caption("Changing this unplugs the controller and plugs in the other type."));
                let xbox = ui.radio_value(&mut self.cfg.ps4_pad, false, "Xbox 360: works in most games").changed();
                if ui.radio_value(&mut self.cfg.ps4_pad, true, "PS4: for games that ignore Xbox controllers while you alt-tab, such as FiveM").changed() || xbox {
                    self.commit();
                }
            });
            ui.add_space(4.0);
            card(ui, look, |ui| {
                ui.label(title("Global hotkeys"));
                ui.label(caption("Work in any window except administrator ones, also while this one is minimized."));
                ui.add_space(4.0);
                egui::Grid::new("hotkeys").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                    for (slot, label) in [(0, "Keyboard mapping on/off"), (1, "Routines on/off"), (2, "Stop everything")] {
                        let key = self.cfg.hotkeys()[slot].clone();
                        self.key_button(ui, Rebind::Hotkey(slot), &key);
                        ui.label(label);
                        ui.end_row();
                    }
                });
            });
            let ui = &mut cols[1];
            card(ui, look, |ui| {
                ui.label(title("Window and startup"));
                let mut changed = false;
                if toggle(ui, &mut self.cfg.always_on_top, "Keep this window on top").changed() {
                    let level = if self.cfg.always_on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
                    ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
                    changed = true;
                }
                changed |= toggle(ui, &mut self.cfg.keyboard_on_at_start, "Keyboard mapping on at startup").changed();
                changed |= toggle(ui, &mut self.cfg.automation_on_at_start, "Routines on at startup").changed();
                if changed {
                    self.commit();
                }
            });
            ui.add_space(4.0);
            card(ui, look, |ui| {
                ui.label(title("About"));
                ui.label(caption(&format!("Settings file: {}", self.path.display())));
                ui.label(caption("Windows does not deliver keys to this app while an administrator (elevated) window has focus. Hotkeys, including Stop, then do nothing until you leave that window; the Stop button in this window always works. Run this app as administrator to match an elevated game."));
                ui.label(caption("The keyboard listener sees every key and keeps only its up/down state in memory; it acts on your bindings and hotkeys. Nothing you type is logged or saved."));
                ui.label(caption(
                    "The controller is a normal, visible virtual pad (ViGEmBus). This app does not \
                     hide itself or touch other programs. Do not use it where a game or service forbids \
                     automated controller input.",
                ));
                ui.label(caption("3D controller: \"PS5 Controller\" by Taohid Animation (Sketchfab), CC BY 4.0, repainted and with a new emblem."));
            });
        });
    }

    fn log_panel(&self, ui: &mut Ui, st: &Status, look: &Look) {
        let r = ui.available_rect_before_wrap();
        ui.painter().add(look.panel(r.expand2(vec2(0.0, 4.0)), RADIUS, GLASS));
        ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink2(vec2(15.0, 4.0))), |ui| {
            ui.label(title("Activity"));
            egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for line in &st.log {
                    let color = if line.contains("ERROR") {
                        BAD
                    } else if line.contains("WARN") {
                        WARN
                    } else {
                        MUTED
                    };
                    ui.label(RichText::new(line).monospace().size(12.0).color(color));
                }
            });
        });
    }
}

const TABS: usize = 5;
const TAB_WIDTH: f32 = 134.0;

const QR_SIZE: f32 = 196.0;

/// `text` as black and white squares, with the empty border that cameras need.
fn qr_picture(ctx: &egui::Context, text: &str) -> Option<egui::TextureHandle> {
    let code = qrcode::QrCode::new(text).ok()?;
    let (border, inner) = (2, code.width());
    let size = inner + 2 * border;
    let mut picture = egui::ColorImage::filled([size, size], Color32::WHITE);
    for (i, square) in code.to_colors().into_iter().enumerate() {
        if square == qrcode::Color::Dark {
            picture.pixels[(i / inner + border) * size + i % inner + border] = Color32::BLACK;
        }
    }
    Some(ctx.load_texture("qr", picture, egui::TextureOptions::NEAREST))
}

/// The floating tab bar at the bottom of the window.
fn footer_bar(screen: Rect) -> Rect {
    Rect::from_center_size(pos2(screen.center().x, screen.bottom() - 27.0), vec2(TABS as f32 * TAB_WIDTH + 124.0, 40.0))
}

/// The PlayStation shape or D-pad arrow for a control.
fn symbol(p: &egui::Painter, control: Control, c: egui::Pos2, color: Color32) {
    let s = Stroke::new(1.8, color);
    let r = 5.5;
    let dir = match control {
        Control::A => {
            p.line_segment([c + vec2(-r, -r), c + vec2(r, r)], s);
            p.line_segment([c + vec2(-r, r), c + vec2(r, -r)], s);
            return;
        }
        Control::B => {
            p.circle_stroke(c, r + 0.5, s);
            return;
        }
        Control::X => {
            p.rect_stroke(Rect::from_center_size(c, vec2(r, r) * 2.0), 0.0, s, egui::StrokeKind::Middle);
            return;
        }
        Control::Y => {
            p.add(egui::Shape::closed_line(vec![c + vec2(0.0, -r - 1.0), c + vec2(r + 1.0, r - 1.0), c + vec2(-r - 1.0, r - 1.0)], s));
            return;
        }
        Control::DpadUp => vec2(0.0, -1.0),
        Control::DpadDown => vec2(0.0, 1.0),
        Control::DpadLeft => vec2(-1.0, 0.0),
        _ => vec2(1.0, 0.0),
    };
    let side = vec2(-dir.y, dir.x);
    p.add(egui::Shape::convex_polygon(vec![c + dir * 9.0, c + side * 8.0, c - side * 8.0], color, Stroke::NONE));
    p.line_segment([c, c - dir * 8.0], Stroke::new(6.0, color));
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let st = self.engine.snapshot();
        self.save_if_idle(&ctx);
        self.capture_key(&ctx, st.captured);
        let now = Instant::now();
        if let Some(wait) = next_second(st.next.iter().flatten().map(|at| at.saturating_duration_since(now))) {
            ctx.request_repaint_after(wait);
        }
        self.keep_moving(&ctx);
        self.draw_backdrop(&ctx, frame);
        self.draw(ui, &st);
    }
}

impl App {
    /// Moves the backdrop, but only in the window in front: a game must not lose any speed to it.
    fn keep_moving(&mut self, ctx: &egui::Context) {
        let seen = ctx.input(|i| i.focused && i.viewport().minimized != Some(true));
        let before = self.moved.take();
        // Not more often than the screen shows a new picture.
        let paced = !seen || crate::next_picture();
        if !seen || !self.motion {
            return;
        }
        let secs = before.map_or(0.0, |at| at.elapsed().as_secs_f32().min(0.1));
        self.time += f64::from(secs);
        self.moved = Some(Instant::now());
        ctx.request_repaint_after(if paced { Duration::ZERO } else { Duration::from_millis(16) });
        // The view leans towards the pointer. While something is held it rests, or a stick would
        // slide away under the mouse.
        let (pointer, held, screen) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.any_down(), i.viewport_rect()));
        if !held {
            let to = pointer.map_or(Vec2::ZERO, |at| (2.0 * (at - screen.center()) / screen.size()).clamp(Vec2::splat(-1.0), Vec2::splat(1.0)));
            self.view += (to - self.view) * (1.0 - (-secs / 0.25).exp());
        }
    }

    /// Lets the graphics chip draw the backdrop for this frame.
    fn draw_backdrop(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.pictures.is_none() {
            let made = frame.gl().map_or_else(|| Err("no OpenGL".into()), Backdrop::new);
            match made {
                Ok(backdrop) => {
                    let [sharp, blurred] = backdrop.textures().map(|t| frame.register_native_glow_texture(t));
                    self.pictures = Some(Pictures { sharp, blurred });
                    self.backdrop = Some(backdrop);
                }
                Err(e) => {
                    self.engine.send(Msg::Note { level: "WARN", text: format!("The moving background does not work on this PC: {e}") });
                    self.pictures = Some(self.plain_pictures(ctx));
                }
            }
        }
        let stage = ctx.animate_bool_with_time(egui::Id::unique("stage"), self.tab == Tab::Controller, 0.4);
        if let Some(backdrop) = &mut self.backdrop {
            let size = ctx.viewport_rect().size() * ctx.pixels_per_point();
            backdrop.draw(Moment { size: [size.x.round() as i32, size.y.round() as i32], time: self.time, view: self.view * 0.018, stage });
        }
    }

    /// One dark colour in place of the backdrop.
    fn plain_pictures(&mut self, ctx: &egui::Context) -> Pictures {
        let plain = self.plain.get_or_insert_with(|| ctx.load_texture("plain", egui::ColorImage::filled([1, 1], BG), egui::TextureOptions::LINEAR));
        Pictures { sharp: plain.id(), blurred: plain.id() }
    }

    fn draw(&mut self, ui: &mut Ui, st: &Status) {
        let ctx = ui.ctx().clone();
        let screen = ctx.viewport_rect();
        let pictures = self.pictures.unwrap_or_else(|| self.plain_pictures(&ctx));
        let look = &Look { glass: Glass { pictures, screen }, screen, time: self.time };
        ui.painter().add(look.glass.backdrop());
        if let Some(at) = st.stopped {
            stopped_message(&ctx, screen, at.elapsed().as_secs_f32(), self.motion);
        }
        // The footer bar, painted here so that the footer panel does not clip its shadow.
        let bar = footer_bar(screen);
        ui.painter().add(look.panel(bar, bar.height() / 2.0, GLASS));
        egui::Panel::bottom("footer").exact_size(50.0).frame(Frame::new()).show(ui, |ui| self.footer(ui, look));
        if st.driver_missing || st.hook_failed || st.connect_error.is_some() {
            egui::Panel::top("problems").frame(Frame::new().inner_margin(Margin { left: 24, right: 24, top: 8, bottom: 16 })).show(ui, |ui| {
                if st.driver_missing {
                    self.driver_banner(ui, look);
                }
                if let Some(e) = &st.connect_error {
                    error_card(ui, look, |ui| {
                        ui.label(title("The controller could not be plugged in").color(BAD));
                        ui.label(format!("Reason: {e}. The app keeps trying. If this stays, restart Windows."));
                    });
                }
                if st.hook_failed {
                    error_card(ui, look, |ui| {
                        ui.label(title("Keyboard listener unavailable").color(BAD));
                        ui.label("Windows refused the global keyboard hook, so key bindings and hotkeys will not work. The on-screen pad still does.");
                    });
                }
            });
        }
        egui::CentralPanel::default().frame(Frame::new()).show(ui, |ui| {
            let full = ui.max_rect();
            if self.tab == Tab::Controller {
                return self.controller_page(ui, st, look);
            }
            // A pad button held when leaving the controller page must not stay held.
            if self.screen != Screen::default() {
                self.screen = Screen::default();
                self.engine.send(Msg::Screen(self.screen));
            }
            let page = Rect::from_center_size(full.center(), vec2((full.width() - 80.0).min(860.0), full.height() - 24.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(page), |ui| {
                self.corner_controls(ui, st, look);
                if let Some(n) = &self.notice {
                    ui.colored_label(WARN, n);
                }
                match self.tab {
                    Tab::Keyboard => self.keyboard_tab(ui, st, look),
                    Tab::Routines => self.routines_tab(ui, st, look),
                    Tab::Phone => self.phone_tab(ui, st, look),
                    _ => {
                        let log_h = 124.0;
                        egui::ScrollArea::vertical().id_salt("settings").max_height(ui.available_height() - log_h).auto_shrink([false, true]).show(ui, |ui| self.settings_tab(ui, &ctx, look));
                        self.log_panel(ui, st, look);
                    }
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Pos2, RawInput, Shape};

    struct Rig {
        ctx: egui::Context,
        app: App,
        t: f64,
    }

    impl Rig {
        fn new(tab: Tab) -> Self {
            let mut cfg = Config::default();
            cfg.bindings.truncate(3);
            let app = App { tab, ..App::with_engine(Engine::stub(), cfg, PathBuf::new()) };
            let mut r = Rig { ctx: egui::Context::default(), app, t: 0.0 };
            apply_theme(&r.ctx);
            r.frame(vec![]);
            r
        }

        fn frame(&mut self, events: Vec<Event>) -> Vec<(String, Rect)> {
            self.frame_with(&Status::default(), events)
        }

        fn frame_with(&mut self, st: &Status, events: Vec<Event>) -> Vec<(String, Rect)> {
            fn walk(s: &Shape, v: &mut Vec<(String, Rect)>) {
                match s {
                    Shape::Vec(l) => l.iter().for_each(|s| walk(s, v)),
                    Shape::Text(t) => v.push((t.galley.text().to_string(), t.visual_bounding_rect())),
                    _ => {}
                }
            }
            self.t += 0.1;
            let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1180.0, 680.0)));
            let input = RawInput { screen_rect, time: Some(self.t), events, ..Default::default() };
            let app = &mut self.app;
            let mut out = self.ctx.run_ui(input, |ui| app.draw(ui, st));
            out.textures_delta.clear();
            let mut v = vec![];
            out.shapes.iter().for_each(|s| walk(&s.shape, &mut v));
            v
        }

        fn click(&mut self, text: &str) {
            self.frame(vec![]);
            let all = self.frame(vec![]);
            let pos = all.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("no '{text}' in {all:?}")).1.center();
            let button = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            self.frame(vec![Event::PointerMoved(pos)]);
            self.frame(vec![button(true)]);
            self.frame(vec![button(false)]);
        }
    }

    #[test]
    fn countdowns_are_drawn_when_their_second_changes_and_not_more_often() {
        let wait = |left: &[u64]| next_second(left.iter().map(|&ms| Duration::from_millis(ms))).map(|d| d.as_millis());
        assert_eq!(wait(&[]), None);
        assert_eq!(wait(&[161_500]), Some(505));
        assert_eq!(wait(&[2_900, 47_400]), Some(405));
        assert_eq!(wait(&[3_010, 3_020, 3_900]), Some(250));
    }

    #[test]
    fn clicks_while_a_new_binding_waits_do_not_crash() {
        let mut r = Rig::new(Tab::Keyboard);
        r.click("+ Add");
        assert!(r.app.rebind == Some(Rebind::New(Control::A)));
        r.click("Press a key (Esc cancels)");
        assert!(r.app.rebind.is_none());
        r.click("+ Add");
        r.click("W");
        assert!(r.app.rebind == Some(Rebind::Binding(0)));
        assert_eq!(r.app.cfg.bindings.len(), 3);
    }

    #[test]
    fn controller_page_binds_a_key() {
        let mut r = Rig::new(Tab::Controller);
        r.click("Left trigger");
        r.app.finish_rebind(0x57); // W is taken
        assert!(r.app.notice.is_some() && r.app.rebind == Some(Rebind::New(Control::Lt)));
        r.app.finish_rebind(0x50); // P
        assert!(r.app.rebind.is_none() && r.app.notice.is_none());
        assert_eq!(r.app.cfg.bindings[3], Binding { key: "P".into(), control: Control::Lt });
        r.click("Settings");
        assert!(r.app.tab == Tab::Settings);
        r.frame(vec![]);
    }

    #[test]
    fn switching_to_the_game_cancels_a_waiting_key() {
        let mut r = Rig::new(Tab::Keyboard);
        r.click("+ Add");
        r.app.finish_rebind(0xA4); // the Alt of Alt+Tab
        assert!(r.app.rebind.is_some() && r.app.cfg.bindings.len() == 3);
        let lost = RawInput { focused: false, ..Default::default() };
        let _ = r.ctx.run_ui(lost, |ui| r.app.capture_key(ui.ctx(), Some(0x50)));
        assert!(r.app.rebind.is_none() && r.app.cfg.bindings.len() == 3);
    }

    #[test]
    fn glass_buttons_send_their_messages() {
        let mut r = Rig::new(Tab::Controller);
        let (engine, rx) = Engine::stub_with_rx();
        r.app.engine = engine;
        r.click("Connect");
        assert!(rx.try_iter().any(|m| matches!(m, Msg::Connect)));
        r.click("Keyboard mapping");
        assert!(rx.try_iter().any(|m| matches!(m, Msg::SetKeyboard(true))));
        r.click("F9");
        assert!(rx.try_iter().any(|m| matches!(m, Msg::SetAutomation(true))));
        r.click("Stop  F10");
        assert!(rx.try_iter().any(|m| matches!(m, Msg::Stop)));
    }

    #[test]
    fn the_phone_page_shows_how_to_get_in() {
        use crate::engine::PhoneLink;
        let mut r = Rig::new(Tab::Controller);
        let (engine, rx) = Engine::stub_with_rx();
        r.app.engine = engine;
        r.click("Phone");
        assert!(r.app.tab == Tab::Phone);
        r.app.address = Some((Instant::now(), Some([192, 168, 1, 5].into())));
        let mut texts = |playing| {
            let phone = Some(PhoneLink { port: 4680, code: "123456".into(), playing });
            r.frame_with(&Status { phone, ..Status::default() }, vec![]).into_iter().map(|(t, _)| t).collect::<Vec<_>>()
        };
        let waiting = texts(false);
        for want in ["http://192.168.1.5:4680", "123456", "Waiting for a phone"] {
            assert!(waiting.iter().any(|t| t == want), "no '{want}' in {waiting:?}");
        }
        assert!(texts(true).iter().any(|t| t == "A phone is connected"));
        assert_eq!(r.app.qr.as_ref().map(|q| q.0.as_str()), Some("http://192.168.1.5:4680/#123456"));
        assert!(rx.try_iter().all(|m| !matches!(m, Msg::SetPhone(_))), "only the switch opens the link");
    }

    #[test]
    fn routines_at_startup_can_be_switched_on() {
        let mut r = Rig::new(Tab::Settings);
        let (engine, rx) = Engine::stub_with_rx();
        r.app.engine = engine;
        r.click("Routines on at startup");
        assert!(r.app.cfg.automation_on_at_start && r.app.dirty);
        assert!(rx.try_iter().any(|m| matches!(m, Msg::SetConfig(cfg) if cfg.automation_on_at_start)));
    }

    #[test]
    fn a_controller_that_is_coming_back_is_not_called_disconnected() {
        let mut r = Rig::new(Tab::Controller);
        let mut pill = |retrying| {
            let st = Status { retrying, ..Status::default() };
            r.frame_with(&st, vec![]).iter().any(|(t, _)| t == "Connecting")
        };
        assert_eq!((pill(true), pill(false)), (true, false));
    }

    #[test]
    fn the_moving_tab_selection_comes_to_rest() {
        let mut r = Rig::new(Tab::Controller);
        r.click("Settings");
        assert!(r.ctx.has_requested_repaint());
        for _ in 0..10 {
            r.frame(vec![]);
        }
        assert!(!r.ctx.has_requested_repaint());
    }

    #[test]
    fn the_backdrop_only_moves_in_the_window_in_front() {
        let mut r = Rig::new(Tab::Controller);
        r.app.motion = true;
        for (focused, minimized, moves) in [(true, false, true), (false, false, false), (true, true, false)] {
            let before = r.app.time;
            for _ in 0..2 {
                let mut input = RawInput { focused, ..Default::default() };
                input.viewports.entry(input.viewport_id).or_default().minimized = Some(minimized);
                let _ = r.ctx.run_ui(input, |ui| r.app.keep_moving(ui.ctx()));
            }
            assert_eq!(r.app.time > before, moves, "focused {focused}, minimized {minimized}");
        }
    }

    #[test]
    fn stopping_is_shown_for_a_moment() {
        let mut r = Rig::new(Tab::Controller);
        let mut shown = |secs| {
            let st = Status { stopped: Instant::now().checked_sub(Duration::from_secs(secs)), ..Status::default() };
            r.frame_with(&st, vec![]).iter().any(|(t, _)| t == "Everything stopped")
        };
        assert_eq!((shown(1), shown(3)), (true, false));
    }

    #[test]
    fn times_are_readable_and_can_be_typed_back() {
        for (secs, text) in [(3.77, "3.77 s"), (59.0, "59 s"), (240.0, "4 min"), (90.5, "1 min 30.5 s"), (3600.0, "60 min")] {
            assert_eq!(show_secs(secs), text);
            assert!((read_secs(text).unwrap() - secs).abs() < 0.001, "{text}");
        }
        for (text, secs) in [("240", Some(240.0)), ("4:30", Some(270.0)), ("4m", Some(240.0)), ("2,5", Some(2.5)), ("500 ms", Some(0.5)), ("", None), ("abc", None), ("-3", None)] {
            assert_eq!(read_secs(text), secs, "{text}");
        }
    }

    #[test]
    fn a_failed_save_is_retried() {
        let dir = std::env::temp_dir().join(format!("vj-save-{}", std::process::id()));
        let mut r = Rig::new(Tab::Settings);
        r.app.path = dir.join("x.toml");
        r.app.commit();
        let ctx = r.ctx.clone();
        r.app.save_if_idle(&ctx);
        assert!(r.app.dirty && r.app.save_failed.is_some());
        std::fs::create_dir_all(&dir).unwrap();
        r.app.save_failed = Instant::now().checked_sub(Duration::from_secs(4));
        r.app.save_if_idle(&ctx);
        let saved = r.app.path.exists();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(saved && !r.app.dirty);
    }
}
