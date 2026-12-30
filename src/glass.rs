//! Glass panels: a painted backdrop that slowly flows, and panels that show it blurred, with a
//! clear rim that bends it like the edge of a lens and catches the light on two sides.

use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, TAU};
use std::sync::OnceLock;

use eframe::egui::epaint::{Vertex, WHITE_UV};
use eframe::egui::{
    lerp, pos2, vec2, Color32, ColorImage, Context, ImageData, Mesh, Pos2, Rect, Shadow, Shape,
    TextureHandle, TextureId, TextureOptions, Vec2,
};

/// Red, green and blue, 0 to 255.
type Rgb = [f32; 3];

// The backdrop picture. All sizes are in picture pixels (about 2 points each in the window).
const WIDTH: usize = 590;
const HEIGHT: usize = 340;
const BASE: Rgb = [6.0, 16.0, 32.0];
/// Soft lights: centre x, centre y, radius, added colour.
const GLOWS: [(f32, f32, f32, Rgb); 6] = [
    (70.0, 20.0, 300.0, [0.0, 36.0, 64.0]),
    (520.0, 10.0, 260.0, [14.0, 26.0, 84.0]),
    (560.0, 330.0, 280.0, [66.0, 10.0, 84.0]),
    (40.0, 340.0, 250.0, [26.0, 14.0, 92.0]),
    (300.0, 350.0, 230.0, [0.0, 34.0, 60.0]),
    (300.0, 150.0, 280.0, [6.0, 11.0, 46.0]),
];
/// Slanted light streaks: height at the left edge, half width.
const STREAKS: [(f32, f32); 2] = [(215.0, 60.0), (395.0, 36.0)];
const STREAK_COLOR: Rgb = [6.0, 12.0, 28.0];
/// Triangle, circle, cross and square: centre x, centre y, size.
const SYMBOLS: [(f32, f32, f32); 4] =
    [(92.0, 96.0, 72.0), (505.0, 250.0, 62.0), (498.0, 78.0, 58.0), (88.0, 262.0, 48.0)];
const SYMBOL_COLOR: Rgb = [15.0, 20.0, 44.0];
/// Half the line width of the symbols.
const SYMBOL_LINE: f32 = 4.5;

/// Blur strength: the box radius of each of the three blur passes.
const BLUR: usize = 6;
/// How much livelier the blurred picture is than the sharp one.
const BLUR_GAIN: f32 = 1.2;

// The glass. Distances are in points.
/// Width of the clear rim that bends the backdrop. Text starts further in.
const RIM: f32 = 14.0;
/// How far the very edge of the rim bends it.
const BEND: f32 = 34.0;
/// Share of the tint left at the very edge, where the glass is clearest.
const EDGE_TINT: f32 = 0.25;
/// Colour of the light on the glass.
const LIGHT: Color32 = Color32::from_rgb(225, 245, 255);
/// Direction from the glass towards the light.
const LIGHT_FROM: Vec2 = vec2(-0.6, -0.8);
/// Strength of the thin bright line, and of the glow inside the edge.
const LINE: f32 = 0.85;
const SHINE: f32 = 0.3;
/// How much of that light leaves again on the side away from it.
const FAR_SIDE: f32 = 0.6;
/// Opacity (0 to 255) and largest softness of the drop shadow.
const SHADOW_ALPHA: u8 = 80;
const SHADOW_BLUR: f32 = 24.0;

// The flow. Lengths are shares of the window, speeds are turns per second.
/// Waves that push the picture around: direction, speed, and how far they push.
const WAVES: [(Vec2, f32, Vec2); 4] = [
    (vec2(0.15, 0.4), 0.055, vec2(0.028, 0.0)),
    (vec2(-0.3, 0.7), -0.035, vec2(0.012, 0.0)),
    (vec2(0.35, -0.2), 0.045, vec2(0.0, 0.034)),
    (vec2(0.6, 0.3), 0.030, vec2(0.0, 0.014)),
];
/// Part of the picture that is never shown at rest, so that the waves do not reach its edge.
const MARGIN: f32 = 0.05;
/// How much the light of each colour rises and falls, and a wave for each.
const DIM: f32 = 0.3;
const LIGHTS: [(Vec2, f32); 3] = [(vec2(0.5, 0.35), 0.040), (vec2(-0.45, 0.5), 0.031), (vec2(0.3, -0.6), 0.023)];
/// Distance in points between the places where the flow is worked out.
const CELL: f32 = 40.0;

/// The colours of the light that runs around a mode that is on.
const BEAM: [Color32; 3] =
    [Color32::from_rgb(170, 120, 255), Color32::from_rgb(90, 214, 250), Color32::from_rgb(235, 252, 255)];
/// How much of the outline it covers, and its turns per second.
const BEAM_LENGTH: f32 = 0.34;
const BEAM_SPEED: f64 = 0.28;

/// The backdrop as it stands at one moment: the same for the window and for every panel on it.
/// It is worked out at the corners of square cells; between them it changes evenly.
pub struct Flow {
    screen: Rect,
    /// Cells from left to right and from top to bottom.
    cells: [usize; 2],
    /// Row by row: the place of the backdrop picture that is seen there (x, y), and how much of
    /// its light (red, green, blue). All from 0 to 1.
    corners: Vec<[f32; 5]>,
}

impl Flow {
    /// `time` is in seconds.
    pub fn new(screen: Rect, time: f64) -> Self {
        if !screen.is_finite() || !screen.is_positive() {
            return Self { screen: Rect::NOTHING, cells: [0, 0], corners: Vec::new() };
        }
        // Whole turns are dropped first: after days, f32 would be too coarse for them.
        let turned = |speed: f32| (time * f64::from(speed)).fract() as f32;
        let wave = |at: Vec2, wave: Vec2, turned: f32| (TAU * (at.dot(wave) + turned)).sin();
        let waves = WAVES.map(|(along, speed, push)| (along, turned(speed), push));
        let lights = LIGHTS.map(|(along, speed)| (along, turned(speed)));

        let cells = (screen.size() / CELL).ceil().clamp(Vec2::splat(1.0), Vec2::splat(200.0));
        let cells = [cells.x as usize, cells.y as usize];
        let mut corners = Vec::with_capacity((cells[0] + 1) * (cells[1] + 1));
        for y in 0..=cells[1] {
            for x in 0..=cells[0] {
                let at = vec2(x as f32 / cells[0] as f32, y as f32 / cells[1] as f32);
                let mut from = Vec2::splat(MARGIN) + at * (1.0 - 2.0 * MARGIN);
                for (along, turned, push) in waves {
                    from += push * wave(at, along, turned);
                }
                // Light is only taken away, so text that is readable on the picture stays readable.
                let [r, g, b] = lights.map(|(along, turned)| 1.0 - DIM * (0.5 + 0.5 * wave(at, along, turned)));
                corners.push([from.x.clamp(0.0, 1.0), from.y.clamp(0.0, 1.0), r, g, b]);
            }
        }
        Self { screen, cells, corners }
    }

    /// The place of the backdrop picture that is seen at a point, and the light on it.
    fn at(&self, pos: Pos2) -> (Pos2, Color32) {
        let at = (pos - self.screen.min) / self.screen.size() * vec2(self.cells[0] as f32, self.cells[1] as f32);
        let (x, y) = ((at.x.max(0.0) as usize).min(self.cells[0] - 1), (at.y.max(0.0) as usize).min(self.cells[1] - 1));
        let (tx, ty) = ((at.x - x as f32).clamp(0.0, 1.0), (at.y - y as f32).clamp(0.0, 1.0));
        let i = y * (self.cells[0] + 1) + x;
        let below = i + self.cells[0] + 1;
        let row = |i: usize, n: usize| lerp(self.corners[i][n]..=self.corners[i + 1][n], tx);
        Self::seen(std::array::from_fn(|n| lerp(row(i, n)..=row(below, n), ty)))
    }

    fn seen([x, y, r, g, b]: [f32; 5]) -> (Pos2, Color32) {
        let [r, g, b] = [r, g, b].map(|light| (255.0 * light) as u8);
        (pos2(x, y), Color32::from_rgb(r, g, b))
    }
}

/// The two pictures of the backdrop. Cloning only copies the handles.
#[derive(Clone)]
pub struct Glass {
    sharp: TextureHandle,
    blurred: TextureHandle,
}

impl Glass {
    pub fn load(ctx: &Context) -> Self {
        static PICTURES: OnceLock<[ImageData; 2]> = OnceLock::new();
        let [sharp, blurred] = PICTURES.get_or_init(pictures);
        Self {
            sharp: ctx.load_texture("backdrop", sharp.clone(), TextureOptions::LINEAR),
            blurred: ctx.load_texture("backdrop-blurred", blurred.clone(), TextureOptions::LINEAR),
        }
    }

    /// The sharp backdrop, filling the window.
    pub fn backdrop(&self, flow: &Flow) -> Shape {
        let mut mesh = Mesh::with_texture(self.sharp.id());
        let [columns, rows] = flow.cells;
        for (i, corner) in flow.corners.iter().enumerate() {
            let (x, y) = (i % (columns + 1), i / (columns + 1));
            let pos = flow.screen.min + flow.screen.size() * vec2(x as f32 / columns as f32, y as f32 / rows as f32);
            let (uv, color) = Flow::seen(*corner);
            mesh.vertices.push(Vertex { pos, uv, color });
            if x < columns && y < rows {
                let (a, c) = (i as u32, (i + columns + 1) as u32);
                mesh.add_triangle(a, a + 1, c);
                mesh.add_triangle(a + 1, c + 1, c);
            }
        }
        Shape::from(mesh)
    }

    /// One glass panel over that backdrop. `flow` must be the one given to `backdrop`.
    pub fn panel(&self, flow: &Flow, rect: Rect, radius: f32, tint: Color32) -> Shape {
        let screen = flow.screen;
        let finite = screen.is_finite() && rect.is_finite();
        let half = rect.width().min(rect.height()) / 2.0;
        if !finite || !screen.is_positive() || half < 0.5 {
            return Shape::Noop;
        }
        let radius = radius.max(0.0).min(half);
        // Small panels get a thinner rim and a thinner soft edge.
        let rim = RIM.min(half * 0.6);
        let soft = (rim / 12.0).min(0.5);
        let mut insets = vec![-soft, soft];
        insets.extend((1..=8u8).map(|i| rim * f32::from(i) / 8.0));

        let blur = SHADOW_BLUR.min(half);
        let shadow = Shadow {
            offset: [0, (blur / 4.0) as i8],
            blur: blur as u8,
            spread: 0,
            color: Color32::from_black_alpha(SHADOW_ALPHA),
        };

        // How much light the edge catches at a point, 0 to 1: most at the corner nearest to the
        // light and, a little less, at the opposite one. It fades along the sides between them.
        let lit = |pos: Pos2, out: Vec2| {
            let place = 2.0 * (pos - rect.center()) / rect.size();
            let facing = out.dot(LIGHT_FROM);
            let side = if facing > 0.0 { 1.0 } else { FAR_SIDE };
            side * facing.abs() * (place.dot(LIGHT_FROM) / 1.4).abs().min(1.0)
        };

        // Near the edge the backdrop is read from further inside, like through a lens.
        let lens = |pos: Pos2, out: Vec2, inset: f32| flow.at(pos - out * (BEND * rim / RIM * nearness(inset, rim)));
        // The middle is covered with points too, or the flow would not be followed there.
        let mut whole = insets.clone();
        let more = ((half - rim) / CELL).ceil().max(1.0) as u16;
        whole.extend((1..=more).map(|i| rim + (half - rim) * f32::from(i) / f32::from(more)));
        let body = rings(self.blurred.id(), rect, radius, &whole, Middle::Closed, |pos, out, inset, _| {
            let (uv, light) = lens(pos, out, inset);
            (uv, if inset < 0.0 { Color32::TRANSPARENT } else { light })
        });
        // The rim is clear: there the sharp backdrop shows, or the bend would be blurred away.
        let edge = rings(self.sharp.id(), rect, radius, &insets, Middle::Open, |pos, out, inset, _| {
            let clear = if inset < 0.0 { 0.0 } else { (2.0 - 2.0 * inset / rim).clamp(0.0, 1.0) };
            let (uv, light) = lens(pos, out, inset);
            (uv, light.gamma_multiply(clear))
        });

        // The tint, with a glow inside the edges that catch the light.
        let white = TextureId::default();
        let cover = rings(white, rect, radius, &insets, Middle::Filled, |pos, out, inset, _| {
            if inset < 0.0 {
                return (WHITE_UV, Color32::TRANSPARENT);
            }
            let near = nearness(inset, rim);
            let depth = (inset / rim).min(1.0);
            let color = tint
                .gamma_multiply(lerp(EDGE_TINT..=1.0, depth))
                .blend(LIGHT.gamma_multiply(SHINE * near * lit(pos, out)));
            (WHITE_UV, color)
        });

        // The thin line of light: bright towards the light and opposite it, faint in between.
        let line = [-soft, soft, 2.0 * soft, 4.0 * soft];
        let line = rings(white, rect, radius, &line, Middle::Open, |pos, out, inset, _| {
            if !(0.0..3.0 * soft).contains(&inset) {
                return (WHITE_UV, Color32::TRANSPARENT);
            }
            (WHITE_UV, LIGHT.gamma_multiply(LINE * (0.15 + 0.85 * lit(pos, out))))
        });

        Shape::Vec(vec![shadow.as_shape(rect, radius).into(), body, edge, cover, line])
    }
}

/// A light that runs around a panel: shows that something is on. The idea is the "border beam"
/// of libraries.dev; this is a drawing of its own.
pub fn beam(rect: Rect, radius: f32, time: f64) -> Shape {
    let half = rect.width().min(rect.height()) / 2.0;
    if !rect.is_finite() || half < 1.0 {
        return Shape::Noop;
    }
    let head = (time * BEAM_SPEED).fract() as f32;
    // Inset and strength: a bright line with a soft glow on both sides.
    let glow = [(-7.0, 0.0), (-2.5, 0.16), (-0.6, 0.5), (0.0, 1.0), (1.2, 1.0), (1.8, 0.4), (5.0, 0.12), (half.min(13.0), 0.0)];
    rings(TextureId::default(), rect, radius.min(half), &glow.map(|(inset, _)| inset), Middle::Open, |_, _, inset, share| {
        // 1 at the head of the light, falling to 0 at its tail, with a short soft front.
        let behind = (head - share).rem_euclid(1.0);
        let near = if behind > 0.97 { (behind - 0.97) / 0.03 } else { (1.0 - behind / BEAM_LENGTH).max(0.0).powf(1.4) };
        let strength = glow.iter().find(|(at, _)| *at == inset).map_or(0.0, |(_, s)| *s);
        let color = if near < 0.6 { BEAM[0].lerp_to_gamma(BEAM[1], near / 0.6) } else { BEAM[1].lerp_to_gamma(BEAM[2], (near - 0.6) / 0.4) };
        (WHITE_UV, color.gamma_multiply(near * strength))
    })
}

/// 1 at the edge of the glass, falling smoothly to 0 where the rim ends.
fn nearness(inset: f32, rim: f32) -> f32 {
    (1.0 - inset / rim).clamp(0.0, 1.0).powi(2)
}

/// What is inside the innermost ring.
#[derive(Clone, Copy, PartialEq)]
enum Middle {
    /// Nothing is painted there.
    Open,
    /// Filled in one piece.
    Filled,
    /// The rings go on until they meet.
    Closed,
}

/// A mesh of rounded-rect rings, one inside the other, at growing `insets` from the edge
/// (negative is outside). `paint` returns the texture position and colour of a point, given
/// its position, outward direction, inset, and how far around the outline it is (0 to 1).
fn rings(
    texture: TextureId,
    rect: Rect,
    radius: f32,
    insets: &[f32],
    middle: Middle,
    paint: impl Fn(Pos2, Vec2, f32, f32) -> (Pos2, Color32),
) -> Shape {
    let steps = (2.0 * radius.sqrt()).ceil().clamp(3.0, 24.0) as u32;
    // The outline, clockwise from the right side: per corner a quarter turn, then the straight
    // side to the next one. Each point: corner, share of the side, direction, length so far.
    let sides = [rect.width(), rect.height()].map(|side| (side - 2.0 * radius).max(0.0));
    let turn_length = FRAC_PI_2 * radius;
    let length = 4.0 * turn_length + 2.0 * (sides[0] + sides[1]);
    let (mut outline, mut passed) = (Vec::new(), 0.0);
    for quarter in 0..4u8 {
        for step in 0..=steps {
            let part = step as f32 / steps as f32;
            outline.push((quarter, 0.0, Vec2::angled((f32::from(quarter) + part) * FRAC_PI_2), passed + part * turn_length));
        }
        passed += turn_length;
        let side = sides[usize::from(quarter % 2)];
        let pieces = (side / CELL).ceil().max(1.0) as u16;
        for piece in 1..pieces {
            let part = f32::from(piece) / f32::from(pieces);
            outline.push((quarter, part, Vec2::angled(f32::from(quarter + 1) * FRAC_PI_2), passed + part * side));
        }
        passed += side;
    }
    let count = outline.len() as u32;

    let mut mesh = Mesh::with_texture(texture);
    mesh.reserve_vertices(outline.len() * insets.len() + 1);
    mesh.reserve_triangles(2 * outline.len() * insets.len());
    for &inset in insets {
        let inner = rect.shrink(radius.max(inset));
        let arc = (radius - inset).max(0.0);
        let corners = [inner.right_bottom(), inner.left_bottom(), inner.left_top(), inner.right_top()];
        for &(quarter, part, out, so_far) in &outline {
            let (a, b) = (corners[usize::from(quarter)], corners[usize::from(quarter + 1) % 4]);
            let pos = a + (b - a) * part + out * arc;
            let (uv, color) = paint(pos, out, inset, so_far / length);
            mesh.vertices.push(Vertex { pos, uv, color });
        }
    }
    let last = count * (insets.len() as u32 - 1);
    for ring in (0..last).step_by(count as usize) {
        for i in 0..count {
            let (a, b) = (ring + i, ring + (i + 1) % count);
            mesh.add_triangle(a, b, a + count);
            mesh.add_triangle(b, b + count, a + count);
        }
    }
    if middle == Middle::Filled {
        let inset = insets.last().copied().unwrap_or(0.0);
        let (uv, color) = paint(rect.center(), Vec2::ZERO, inset, 0.0);
        mesh.vertices.push(Vertex { pos: rect.center(), uv, color });
        for i in 0..count {
            mesh.add_triangle(last + i, last + (i + 1) % count, last + count);
        }
    }
    Shape::from(mesh)
}

/// Paints the backdrop: the sharp picture and its blurred copy.
fn pictures() -> [ImageData; 2] {
    let mut sharp = Vec::with_capacity(WIDTH * HEIGHT);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            sharp.push(backdrop_color(x as f32, y as f32));
        }
    }
    let mut blurred = sharp.clone();
    for _ in 0..3 {
        blurred = blur_rows(&blur_rows(&blurred, WIDTH), HEIGHT);
    }
    for (value, base) in blurred.iter_mut().flatten().zip(BASE.into_iter().cycle()) {
        *value = base + (*value - base) * BLUR_GAIN;
    }
    [to_image(&sharp), to_image(&blurred)]
}

fn backdrop_color(x: f32, y: f32) -> Rgb {
    let mut color = BASE;
    for (cx, cy, radius, glow) in GLOWS {
        let far = ((x - cx).powi(2) + (y - cy).powi(2)) / (radius * radius);
        add(&mut color, glow, (1.0 - far).max(0.0).powi(2));
    }
    for (height, half_width) in STREAKS {
        let far = (x * 0.45 + y - height).abs() / half_width;
        add(&mut color, STREAK_COLOR, (1.0 - far).max(0.0).powi(2));
    }
    for (kind, (cx, cy, size)) in SYMBOLS.into_iter().enumerate() {
        let (dx, dy) = (x - cx, y - cy);
        if dx.abs().max(dy.abs()) < size + 2.0 * SYMBOL_LINE {
            let line = SYMBOL_LINE - symbol_distance(kind, dx, dy, size);
            add(&mut color, SYMBOL_COLOR, line.clamp(0.0, 1.0));
        }
    }
    color
}

/// Distance from a point to the outline of a symbol centred on 0,0 (order as in `SYMBOLS`).
fn symbol_distance(kind: usize, x: f32, y: f32, size: f32) -> f32 {
    match kind {
        0 => (y.max(x.abs() * 0.866 - y * 0.5) - size / 2.0).abs(),
        1 => (x.hypot(y) - size).abs(),
        2 => {
            let (a, b) = ((x + y).abs() * FRAC_1_SQRT_2, (x - y).abs() * FRAC_1_SQRT_2);
            (a.max(b) - size).max(0.0).hypot(a.min(b))
        }
        _ => (x.abs().max(y.abs()) - size).abs(),
    }
}

fn add(sum: &mut Rgb, color: Rgb, share: f32) {
    for (value, extra) in sum.iter_mut().zip(color) {
        *value += extra * share;
    }
}

/// Blurs the rows of a picture and returns it turned on its side, so that a second call
/// blurs the columns and turns it back.
fn blur_rows(pixels: &[Rgb], width: usize) -> Vec<Rgb> {
    let height = pixels.len() / width;
    let share = 1.0 / (2 * BLUR + 1) as f32;
    let mut turned = vec![[0.0; 3]; pixels.len()];
    for (y, row) in pixels.chunks_exact(width).enumerate() {
        // A running sum of the pixels around x; the edge pixels repeat outwards.
        let mut sum = row[0].map(|value| value * (BLUR + 1) as f32);
        for ahead in 1..=BLUR {
            add(&mut sum, row[ahead.min(width - 1)], 1.0);
        }
        for x in 0..width {
            turned[x * height + y] = sum.map(|value| value * share);
            add(&mut sum, row[(x + BLUR + 1).min(width - 1)], 1.0);
            add(&mut sum, row[x.saturating_sub(BLUR)], -1.0);
        }
    }
    turned
}

/// Rounds to 8-bit colours, with a fine fixed pattern that hides colour steps.
fn to_image(pixels: &[Rgb]) -> ImageData {
    let to_color = |(i, color): (usize, &Rgb)| {
        let (x, y) = ((i % WIDTH) as f32, (i / WIDTH) as f32);
        let dither = (x * 0.754_877_7 + y * 0.569_840_3).fract();
        let [r, g, b] = color.map(|value| (value + dither) as u8);
        Color32::from_rgb(r, g, b)
    };
    let pixels = pixels.iter().enumerate().map(to_color).collect();
    ColorImage::new([WIDTH, HEIGHT], pixels).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meshes(shape: Shape) -> Vec<Mesh> {
        match shape {
            Shape::Vec(shapes) => shapes.into_iter().flat_map(meshes).collect(),
            Shape::Mesh(mesh) => vec![(*mesh).clone()],
            _ => Vec::new(),
        }
    }

    #[test]
    fn meshes_are_sound_for_any_rect() {
        let glass = Glass::load(&Context::default());
        let flow = Flow::new(Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 680.0)), 1234.5);
        // Left, top, width, height, and whether the panel is large enough to be drawn.
        let cases = [
            (100.0, 80.0, 300.0, 200.0, true),
            (100.0, 80.0, 90.0, 28.0, true),
            (100.0, 80.0, 1.5, 3.0, true),
            (-50.0, 600.0, 200.0, 200.0, true),
            (2000.0, -900.0, 60.0, 60.0, true),
            (100.0, 80.0, 0.0, 0.0, false),
            (100.0, 80.0, 50.0, 0.0, false),
            (100.0, 80.0, -20.0, 40.0, false),
            (f32::NAN, 80.0, 50.0, 40.0, false),
        ];
        for (x, y, width, height, drawn) in cases {
            let rect = Rect::from_min_size(pos2(x, y), vec2(width, height));
            for radius in [0.0, 12.0, 99.0] {
                let tint = Color32::from_rgba_unmultiplied(6, 18, 34, 140);
                let found = meshes(glass.panel(&flow, rect, radius, tint));
                assert_eq!(found.len(), if drawn { 4 } else { 0 }, "{rect:?}");
                if drawn {
                    assert_eq!(found[0].texture_id, glass.blurred.id());
                }
                for mesh in found {
                    assert!(mesh.is_valid());
                    for v in &mesh.vertices {
                        assert!(v.pos.is_finite(), "{rect:?} {radius}");
                        assert!((0.0..=1.0).contains(&v.uv.x) && (0.0..=1.0).contains(&v.uv.y));
                        assert!(rect.expand(1.0).contains(v.pos), "{rect:?} {radius}");
                    }
                }
            }
        }
    }

    /// WCAG contrast of `text` on an opaque `ground`.
    fn contrast(text: Color32, ground: Color32) -> f32 {
        let light = |c: Color32| {
            let [r, g, b, _] = eframe::egui::Rgba::from(c).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        light(text) / light(ground)
    }

    #[test]
    fn text_is_readable_everywhere_on_the_backdrop() {
        use crate::ui::theme::*;
        let [sharp, blurred] = pictures();
        let over_glass = |field| GLASS.blend(field);
        for (picture, tint, texts) in [
            (&sharp, Color32::TRANSPARENT, &[TEXT, MUTED, CYAN, WARN][..]),
            (&sharp, SURFACE_2, &[TEXT]),
            (&sharp, SURFACE_3, &[TEXT]),
            (&blurred, GLASS, &[TEXT, MUTED, CYAN, WARN, GOOD, BAD]),
            (&blurred, over_glass(SURFACE_2), &[TEXT, MUTED, WARN]),
            (&blurred, over_glass(SURFACE_3), &[TEXT, WARN]),
            (&blurred, GLASS_BAD, &[TEXT, BAD]),
            (&blurred, GLASS_WARN, &[TEXT, WARN]),
            (&blurred, GLASS_STOP.blend(SURFACE_2), &[Color32::WHITE]),
            (&blurred, GLASS_ON.blend(SURFACE_2), &[Color32::WHITE]),
            (&blurred, GLASS_TAB, &[Color32::WHITE]),
        ] {
            let ImageData::Color(image) = picture;
            for &text in texts {
                let worst = image.pixels.iter().map(|p| contrast(text, p.blend(tint))).fold(99.0, f32::min);
                assert!(worst >= 4.5, "{text:?} on {tint:?}: {worst}");
            }
        }
    }

    #[test]
    fn an_empty_screen_draws_nothing() {
        let glass = Glass::load(&Context::default());
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(80.0, 40.0));
        assert!(meshes(glass.backdrop(&Flow::new(Rect::ZERO, 0.0))).iter().all(|m| m.is_empty()));
        assert_eq!(glass.panel(&Flow::new(Rect::ZERO, 0.0), rect, 8.0, Color32::BLACK), Shape::Noop);
        assert_eq!(meshes(glass.backdrop(&Flow::new(rect, 0.0))).len(), 1);
        assert_eq!(beam(Rect::ZERO, 8.0, 0.0), Shape::Noop);
        assert_eq!(meshes(beam(rect, 99.0, 0.0)).len(), 1);
    }

    #[test]
    fn the_flow_is_slow_and_smooth_even_after_weeks() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 680.0));
        for start in [0.0, 100.0, 3_000_000.0] {
            for i in 0..200 {
                let pos = pos2(5.9 * i as f32, 3.4 * i as f32);
                let time = start + 0.37 * f64::from(i);
                let (a, b) = (Flow::new(screen, time).at(pos).0, Flow::new(screen, time + 1.0 / 60.0).at(pos).0);
                assert!(a.distance(b) < 0.001, "{time}: {a:?} {b:?}");
                assert!(a.x > 0.0 && a.x < 1.0 && a.y > 0.0 && a.y < 1.0, "{a:?} touches the edge of the picture");
            }
        }
    }
}
