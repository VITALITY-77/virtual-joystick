//! Glass panels: a painted backdrop, and panels that show it blurred and bent at the rim.

use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2};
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
const GLOWS: [(f32, f32, f32, Rgb); 4] = [
    (110.0, 30.0, 270.0, [2.0, 18.0, 26.0]),
    (480.0, 20.0, 190.0, [0.0, 10.0, 20.0]),
    (540.0, 320.0, 280.0, [12.0, 7.0, 30.0]),
    (60.0, 330.0, 200.0, [9.0, 4.0, 20.0]),
];
/// Slanted light streaks: height at the left edge, half width.
const STREAKS: [(f32, f32); 2] = [(215.0, 34.0), (395.0, 20.0)];
const STREAK_COLOR: Rgb = [3.0, 8.0, 12.0];
/// Triangle, circle, cross and square: centre x, centre y, size.
const SYMBOLS: [(f32, f32, f32); 4] =
    [(92.0, 96.0, 72.0), (505.0, 250.0, 62.0), (498.0, 78.0, 58.0), (88.0, 262.0, 48.0)];
const SYMBOL_COLOR: Rgb = [7.0, 18.0, 25.0];
/// Half the line width of the symbols.
const SYMBOL_LINE: f32 = 4.5;

/// Blur strength: the box radius of each of the three blur passes.
const BLUR: usize = 6;
/// How much livelier the blurred picture is than the sharp one.
const BLUR_GAIN: f32 = 1.7;

// The glass. Distances are in points.
/// Width of the rim that bends the backdrop.
const RIM: f32 = 14.0;
/// How far the very edge of the rim bends it.
const BEND: f32 = 26.0;
/// Share of the tint left at the very edge, where the glass is clearest.
const EDGE_TINT: f32 = 0.4;
/// Colour of the light on the glass.
const LIGHT: Color32 = Color32::from_rgb(225, 245, 255);
/// Direction from the glass towards the light.
const LIGHT_FROM: Vec2 = vec2(-0.5, -0.866);
/// Strength of the thin bright line, of the glow under the top edge, and of the bottom shade.
const LINE: f32 = 0.55;
const SHINE: f32 = 0.16;
const SHADE: f32 = 0.35;
/// Opacity (0 to 255) and largest softness of the drop shadow.
const SHADOW_ALPHA: u8 = 90;
const SHADOW_BLUR: f32 = 24.0;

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

    /// The sharp backdrop, filling `screen`.
    pub fn backdrop(&self, screen: Rect) -> Shape {
        if !screen.is_finite() || !screen.is_positive() {
            return Shape::Noop;
        }
        let mut mesh = Mesh::with_texture(self.sharp.id());
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        mesh.add_rect_with_uv(screen, whole, Color32::WHITE);
        Shape::from(mesh)
    }

    /// One glass panel over that backdrop. `screen` must be the rect given to `backdrop`.
    pub fn panel(&self, screen: Rect, rect: Rect, radius: f32, tint: Color32) -> Shape {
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
        insets.extend((1..=6u8).map(|i| rim * f32::from(i) / 6.0));

        let blur = SHADOW_BLUR.min(half);
        let shadow = Shadow {
            offset: [0, (blur / 4.0) as i8],
            blur: blur as u8,
            spread: 0,
            color: Color32::from_black_alpha(SHADOW_ALPHA),
        };

        // The blurred backdrop. Near the edge it is read from further inside, like through a lens.
        let body = rings(self.blurred.id(), rect, radius, &insets, true, |pos, out, inset| {
            let from = pos - out * (BEND * rim / RIM * nearness(inset, rim));
            let at = (from - screen.min) / screen.size();
            let uv = pos2(at.x.clamp(0.0, 1.0), at.y.clamp(0.0, 1.0));
            (uv, if inset < 0.0 { Color32::TRANSPARENT } else { Color32::WHITE })
        });

        // The tint, with a glow under the top edge and a shade above the bottom edge.
        let white = TextureId::default();
        let cover = rings(white, rect, radius, &insets, true, |_, out, inset| {
            if inset < 0.0 {
                return (WHITE_UV, Color32::TRANSPARENT);
            }
            let near = nearness(inset, rim);
            let depth = (inset / rim).min(1.0);
            let color = tint
                .gamma_multiply(lerp(EDGE_TINT..=1.0, depth))
                .blend(LIGHT.gamma_multiply(SHINE * near * (-out.y).max(0.0)))
                .blend(Color32::BLACK.gamma_multiply(SHADE * near * out.y.max(0.0)));
            (WHITE_UV, color)
        });

        // The thin line of light: bright at the top left, nearly gone at the bottom.
        let line = [-soft, soft, 2.0 * soft, 4.0 * soft];
        let line = rings(white, rect, radius, &line, false, |pos, out, inset| {
            if !(0.0..3.0 * soft).contains(&inset) {
                return (WHITE_UV, Color32::TRANSPARENT);
            }
            let down = ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
            let lit = out.dot(LIGHT_FROM).max(0.0) * (1.0 - 0.7 * down) + 0.1;
            (WHITE_UV, LIGHT.gamma_multiply(LINE * lit))
        });

        Shape::Vec(vec![shadow.as_shape(rect, radius).into(), body, cover, line])
    }
}

/// 1 at the edge of the glass, falling smoothly to 0 where the rim ends.
fn nearness(inset: f32, rim: f32) -> f32 {
    (1.0 - inset / rim).clamp(0.0, 1.0).powi(2)
}

/// A mesh of rounded-rect rings, one inside the other, at growing `insets` from the edge
/// (negative is outside). `fill` also fills the innermost ring. `paint` returns the texture
/// position and colour of a point, given its position, outward direction and inset.
fn rings(
    texture: TextureId,
    rect: Rect,
    radius: f32,
    insets: &[f32],
    fill: bool,
    paint: impl Fn(Pos2, Vec2, f32) -> (Pos2, Color32),
) -> Shape {
    let steps = (2.0 * radius.sqrt()).ceil().clamp(3.0, 24.0) as u32;
    let count = 4 * (steps + 1);
    let vertex = |pos: Pos2, out: Vec2, inset: f32| {
        let (uv, color) = paint(pos, out, inset);
        Vertex { pos, uv, color }
    };
    let mut mesh = Mesh::with_texture(texture);
    for &inset in insets {
        let middle = rect.shrink(radius.max(inset));
        let arc = (radius - inset).max(0.0);
        // Clockwise from the right side, one quarter turn per corner.
        let corners =
            [middle.right_bottom(), middle.left_bottom(), middle.left_top(), middle.right_top()];
        for (quarter, corner) in (0u8..).zip(corners) {
            for step in 0..=steps {
                let turn = f32::from(quarter) + step as f32 / steps as f32;
                let out = Vec2::angled(turn * FRAC_PI_2);
                mesh.vertices.push(vertex(corner + out * arc, out, inset));
            }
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
    if fill {
        let inset = insets.last().copied().unwrap_or(0.0);
        mesh.vertices.push(vertex(rect.center(), Vec2::ZERO, inset));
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
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 680.0));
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
                let found = meshes(glass.panel(screen, rect, radius, tint));
                assert_eq!(found.len(), if drawn { 3 } else { 0 }, "{rect:?}");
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

    #[test]
    fn an_empty_screen_draws_nothing() {
        let glass = Glass::load(&Context::default());
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(80.0, 40.0));
        assert_eq!(glass.backdrop(Rect::ZERO), Shape::Noop);
        assert_eq!(glass.panel(Rect::ZERO, rect, 8.0, Color32::BLACK), Shape::Noop);
        assert_eq!(meshes(glass.backdrop(rect)).len(), 1);
    }
}
