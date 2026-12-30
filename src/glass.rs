//! Glass panels: they show the backdrop blurred, with a clear rim that bends it like the edge
//! of a lens and catches the light on two sides.

use std::f32::consts::FRAC_PI_2;

use eframe::egui::epaint::{Vertex, WHITE_UV};
use eframe::egui::{lerp, pos2, vec2, Color32, Mesh, Pos2, Rect, Shadow, Shape, TextureId, Vec2};

use crate::backdrop::Pictures;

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

/// The longest straight piece of an outline, so that the light along it can change.
const CELL: f32 = 40.0;

/// The colours of the light that runs around a mode that is on.
const BEAM: [Color32; 3] =
    [Color32::from_rgb(170, 120, 255), Color32::from_rgb(90, 214, 250), Color32::from_rgb(235, 252, 255)];
/// How much of the outline it covers, and its turns per second.
const BEAM_LENGTH: f32 = 0.34;
const BEAM_SPEED: f64 = 0.28;

/// The backdrop in the window, and the glass on it.
#[derive(Clone, Copy)]
pub struct Glass {
    pub pictures: Pictures,
    pub screen: Rect,
}

impl Glass {
    /// The place of the backdrop pictures that is seen at a point.
    fn at(&self, pos: Pos2) -> Pos2 {
        let at = (pos - self.screen.min) / self.screen.size();
        pos2(at.x.clamp(0.0, 1.0), at.y.clamp(0.0, 1.0))
    }

    /// The sharp backdrop, filling the window.
    pub fn backdrop(&self) -> Shape {
        if !self.screen.is_finite() || !self.screen.is_positive() {
            return Shape::Noop;
        }
        let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        Shape::image(self.pictures.sharp, self.screen, whole, Color32::WHITE)
    }

    /// One glass panel over that backdrop.
    pub fn panel(&self, rect: Rect, radius: f32, tint: Color32) -> Shape {
        let screen = self.screen;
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
        let lens = |pos: Pos2, out: Vec2, inset: f32| self.at(pos - out * (BEND * rim / RIM * nearness(inset, rim)));
        let body = rings(self.pictures.blurred, rect, radius, &insets, Middle::Filled, |pos, out, inset, _| {
            (lens(pos, out, inset), if inset < 0.0 { Color32::TRANSPARENT } else { Color32::WHITE })
        });
        // The rim is clear: there the sharp backdrop shows, or the bend would be blurred away.
        let edge = rings(self.pictures.sharp, rect, radius, &insets, Middle::Open, |pos, out, inset, _| {
            let clear = if inset < 0.0 { 0.0 } else { (2.0 - 2.0 * inset / rim).clamp(0.0, 1.0) };
            (lens(pos, out, inset), Color32::WHITE.gamma_multiply(clear))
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

    fn glass(screen: Rect) -> Glass {
        Glass { pictures: Pictures { sharp: TextureId::User(1), blurred: TextureId::User(2) }, screen }
    }

    #[test]
    fn meshes_are_sound_for_any_rect() {
        let glass = glass(Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 680.0)));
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
                let found = meshes(glass.panel(rect, radius, tint));
                assert_eq!(found.len(), if drawn { 4 } else { 0 }, "{rect:?}");
                if drawn {
                    assert_eq!(found[0].texture_id, glass.pictures.blurred);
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
        use crate::backdrop::TEXT_LIGHT;
        use crate::ui::theme::*;
        // The brightest colours that the backdrop can have: grey, cyan, blue and violet. The
        // blurred copy is a little livelier.
        let brightest = |light: f32| {
            [[1.0, 1.0, 1.0], [0.1, 0.8, 1.0], [0.05, 0.3, 1.0], [0.4, 0.3, 1.0]].map(|[r, g, b]| {
                let k = light / (0.2126 * r + 0.7152 * g + 0.0722 * b);
                Color32::from(eframe::egui::Rgba::from_rgb((r * k).min(1.0), (g * k).min(1.0), (b * k).min(1.0)))
            })
        };
        let (sharp, blurred) = (brightest(TEXT_LIGHT), brightest(TEXT_LIGHT * 1.15));
        let over_glass = |field| GLASS.blend(field);
        for (picture, tint, texts) in [
            (sharp, Color32::TRANSPARENT, &[TEXT, MUTED, CYAN, WARN][..]),
            (sharp, SURFACE_2, &[TEXT]),
            (sharp, SURFACE_3, &[TEXT]),
            (blurred, GLASS, &[TEXT, MUTED, CYAN, WARN, GOOD, BAD]),
            (blurred, over_glass(SURFACE_2), &[TEXT, MUTED, WARN]),
            (blurred, over_glass(SURFACE_3), &[TEXT, WARN]),
            (blurred, GLASS_BAD, &[TEXT, BAD]),
            (blurred, GLASS_WARN, &[TEXT, WARN]),
            (blurred, GLASS_STOP.blend(SURFACE_2), &[Color32::WHITE]),
            (blurred, GLASS_ON.blend(SURFACE_2), &[Color32::WHITE]),
            (blurred, GLASS_TAB, &[Color32::WHITE]),
        ] {
            for &text in texts {
                let worst = picture.iter().map(|p| contrast(text, p.blend(tint))).fold(99.0, f32::min);
                assert!(worst >= 4.5, "{text:?} on {tint:?}: {worst}");
            }
        }
    }

    #[test]
    fn an_empty_screen_draws_nothing() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(80.0, 40.0));
        let none = glass(Rect::ZERO);
        assert_eq!(none.backdrop(), Shape::Noop);
        assert_eq!(none.panel(rect, 8.0, Color32::BLACK), Shape::Noop);
        assert_eq!(beam(Rect::ZERO, 8.0, 0.0), Shape::Noop);
        assert_eq!(meshes(beam(rect, 99.0, 0.0)).len(), 1);
    }
}
