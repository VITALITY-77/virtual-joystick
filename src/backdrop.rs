//! The backdrop: sheets of blue glass that roll over each other and cast shadows. The graphics
//! chip draws it into a texture, and a blurred copy for the glass panels that lie on it.

use std::f64::consts::TAU;
use std::sync::Arc;

use eframe::egui::{TextureId, Vec2};
use eframe::glow::{self, HasContext};

/// The brightest that the backdrop gets where text lies on it (relative luminance, as in WCAG).
pub const TEXT_LIGHT: f32 = 0.081;
/// Behind the controller, where there is no text.
const STAGE_LIGHT: f32 = 0.20;

/// One sheet, from the back to the front. Lengths are shares of the window's height.
struct Sheet {
    /// Its edge in the middle of the window, and how steep it is.
    at: f32,
    slope: f32,
    /// Two waves along the edge: height, waves per length, start, turns per second.
    waves: [[f32; 4]; 2],
    /// The colour of the glass and of the light on it (linear red, green, blue).
    body: [f32; 3],
    light: [f32; 3],
}

const SHEETS: [Sheet; 5] = [
    Sheet { at: -0.36, slope: -0.30, waves: [[0.10, 1.7, 0.3, 0.016], [0.030, 4.1, 1.0, -0.011]], body: [0.005, 0.014, 0.085], light: [0.06, 0.16, 0.75] },
    Sheet { at: -0.17, slope: -0.34, waves: [[0.12, 1.5, 1.9, 0.021], [0.035, 3.6, 2.2, -0.013]], body: [0.003, 0.028, 0.17], light: [0.06, 0.40, 1.10] },
    Sheet { at: 0.02, slope: -0.30, waves: [[0.13, 1.6, 3.4, 0.018], [0.030, 3.9, 0.4, -0.016]], body: [0.002, 0.052, 0.25], light: [0.12, 0.75, 1.40] },
    Sheet { at: 0.22, slope: -0.24, waves: [[0.11, 1.8, 4.7, 0.024], [0.035, 3.3, 3.1, -0.012]], body: [0.007, 0.022, 0.19], light: [0.20, 0.42, 1.30] },
    Sheet { at: 0.40, slope: -0.18, waves: [[0.09, 1.6, 0.9, 0.019], [0.030, 4.4, 5.0, -0.014]], body: [0.002, 0.014, 0.080], light: [0.05, 0.45, 1.00] },
];

/// Where the two waves of a sheet are at a time. Whole turns are dropped while the numbers are
/// still exact: after days, an f32 would be too coarse and the sheets would jerk.
fn phases(sheet: &Sheet, time: f64) -> [f32; 2] {
    sheet.waves.map(|[_, _, start, speed]| (f64::from(start) + TAU * (time * f64::from(speed)).fract()).rem_euclid(TAU) as f32)
}

const CORNERS: &str = "#version 140
out vec2 uv;
void main() {
    uv = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    gl_Position = vec4(uv * 2.0 - 1.0, 0.0, 1.0);
}";

/// `uv` is upside down on purpose: the window library reads pictures from the top.
const SCENE: &str = "#version 140
in vec2 uv;
out vec4 color;
uniform vec2 size;
uniform vec2 view;
uniform vec3 lights;    // the most behind text, behind the controller, and how much of it is lit
uniform vec4 shape[5];  // at, slope, height and length of the first wave
uniform vec4 wave[5];   // height and length of the second, the places of both
uniform vec3 body[5];
uniform vec3 light[5];

float noise(vec2 p) {
    vec3 q = fract(p.xyx * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

void main() {
    vec2 p = (uv - 0.5) * vec2(size.x / size.y, 1.0);
    vec3 c = vec3(0.0012, 0.0022, 0.0075) + vec3(0.002, 0.006, 0.022) * smoothstep(-0.6, 0.5, p.y);
    float soft = 0.75 / size.y;
    for (int i = 0; i < 5; i++) {
        // The sheets in front move more with the pointer than those at the back.
        vec2 q = p + view * (0.35 + 0.16 * float(i));
        float a = shape[i].w * q.x + wave[i].z, b = wave[i].y * q.x + wave[i].w;
        float edge = shape[i].x + shape[i].y * q.x + shape[i].z * sin(a) + wave[i].x * sin(b);
        float steep = shape[i].y + shape[i].z * shape[i].w * cos(a) + wave[i].x * wave[i].y * cos(b);
        float far = sqrt(1.0 + steep * steep);
        float d = (q.y - edge) / far;  // how far inside the sheet
        float inside = smoothstep(-soft, soft, d);
        // Its shadow on what lies behind it.
        c *= 1.0 - 0.72 * exp(-max(-d, 0.0) / 0.050) * (1.0 - inside);
        d = max(d, 0.0);
        // The edge is rolled: it turns from the light above towards us, then away into the dark.
        float roll = exp(-d / 0.095);
        float fold = 0.5 + 0.5 * sin(d * 9.0 - a * 1.1 + steep * 1.5);
        float face = clamp(0.62 - 0.60 * steep / far + 0.25 * sin(a * 0.8 + 1.3 * float(i)), 0.0, 1.0);
        float gloss = exp(-pow((d - 0.030 - 0.012 * sin(a)) / 0.012, 2.0)) * face * face * face;
        float sheen = pow(fold, 10.0) * exp(-d / 0.20) * face;
        vec3 sheet = body[i] * (0.08 + 1.7 * exp(-d / 0.22) * (0.45 + 0.55 * fold))
                   + light[i] * (0.26 * roll * roll * face + 0.035 * roll + 0.10 * gloss + 0.05 * sheen);
        float cover = 0.96 - 0.30 * exp(-d / 0.03);
        sheet = mix(c, sheet, cover);
        c = mix(c, sheet, inside);
        // The bright line where the light catches the cut edge.
        float line = exp(-pow(d / (1.6 * soft + 0.0008), 2.0)) * 0.55 + 0.14 * exp(-d / 0.010);
        c += (light[i] * 0.7 + 0.08) * line * (0.12 + 0.88 * face * face) * inside;
    }
    // A glow behind the controller, and darker corners.
    vec2 spot = (p + vec2(0.0, 0.08)) / vec2(0.32, 0.22);
    float stage = exp(-dot(spot, spot)) * lights.z;
    c += vec3(0.004, 0.036, 0.12) * stage;
    c *= 1.0 - 0.45 * smoothstep(0.45, 1.05, length(p * vec2(0.75, 1.1)));
    // Never brighter than what the text on it allows.
    float shine = dot(c, vec3(0.2126, 0.7152, 0.0722));
    float most = mix(lights.x, lights.y, stage);
    c *= most * (1.0 - exp(-shine / most)) / max(shine, 1e-6);
    c = mix(c * 12.92, 1.055 * pow(max(c, 1e-6), vec3(1.0 / 2.4)) - 0.055, step(0.0031308, c));
    // A little noise hides the steps between dark colours.
    color = vec4(c + (noise(gl_FragCoord.xy) - 0.5) / 255.0, 1.0);
}";

/// Blurs along `step`. Read from a small copy of the picture, which is already half the work.
const BLUR: &str = "#version 140
in vec2 uv;
out vec4 color;
uniform sampler2D from;
uniform vec2 step;
uniform vec2 pick;  // which small copy, and how much livelier the colours get
void main() {
    vec3 sum = vec3(0.0);
    float all = 0.0;
    for (int i = -8; i <= 8; i++) {
        float share = exp(-float(i * i) / 22.0);
        sum += share * textureLod(from, uv + float(i) * step, pick.x).rgb;
        all += share;
    }
    color = vec4(sum / all * pick.y, 1.0);
}";

/// The blurred copy is this much smaller; it matches the second small copy of the picture.
const SMALLER: i32 = 4;

struct Picture {
    texture: glow::Texture,
    frame: glow::Framebuffer,
}

pub struct Backdrop {
    gl: Arc<glow::Context>,
    scene: glow::Program,
    blur: glow::Program,
    corners: glow::VertexArray,
    sharp: Picture,
    half_blurred: Picture,
    blurred: Picture,
    size: [i32; 2],
    shown: Option<Moment>,
}

/// What the backdrop looks like at one time.
#[derive(Clone, Copy, PartialEq)]
pub struct Moment {
    /// The window, in pixels.
    pub size: [i32; 2],
    /// Seconds.
    pub time: f64,
    /// Moves the nearer sheets more than the far ones, in shares of the window's height.
    pub view: Vec2,
    /// How much of the light behind the controller is on, 0 to 1.
    pub stage: f32,
}

impl Backdrop {
    /// None, with the reason, if the graphics driver cannot do it.
    pub fn new(gl: &Arc<glow::Context>) -> Result<Self, String> {
        // SAFETY: the window library keeps its context current while the window is worked on.
        unsafe {
            let scene = program(gl, SCENE)?;
            let blur = program(gl, BLUR)?;
            let backdrop = Self {
                gl: Arc::clone(gl),
                scene,
                blur,
                corners: gl.create_vertex_array()?,
                sharp: picture(gl, true)?,
                half_blurred: picture(gl, false)?,
                blurred: picture(gl, false)?,
                size: [0, 0],
                shown: None,
            };
            backdrop.colours();
            Ok(backdrop)
        }
    }

    /// The textures that `draw` fills: the sharp picture and the blurred one.
    pub fn textures(&self) -> [glow::Texture; 2] {
        [self.sharp.texture, self.blurred.texture]
    }

    /// What stays the same in every picture.
    unsafe fn colours(&self) {
        let gl = &self.gl;
        unsafe {
            gl.use_program(Some(self.scene));
            let place = |name: &str| gl.get_uniform_location(self.scene, name);
            for (i, sheet) in SHEETS.iter().enumerate() {
                let [[height, length, ..], _] = sheet.waves;
                gl.uniform_4_f32(place(&format!("shape[{i}]")).as_ref(), sheet.at, sheet.slope, height, length);
                gl.uniform_3_f32_slice(place(&format!("body[{i}]")).as_ref(), &sheet.body);
                gl.uniform_3_f32_slice(place(&format!("light[{i}]")).as_ref(), &sheet.light);
            }
            gl.use_program(None);
        }
    }

    /// Draws both pictures, unless they show this moment already.
    pub fn draw(&mut self, now: Moment) {
        if self.shown.replace(now) == Some(now) {
            return;
        }
        let size = now.size.map(|n| n.clamp(SMALLER, 8192));
        let small = size.map(|n| n / SMALLER);
        let gl = Arc::clone(&self.gl);
        // SAFETY: as in `new`. Everything that is changed here is set again by the window
        // library before it draws, except the frame and the program, which are put back.
        unsafe {
            if self.size != size {
                for (picture, [w, h]) in [(&self.sharp, size), (&self.half_blurred, small), (&self.blurred, small)] {
                    gl.bind_texture(glow::TEXTURE_2D, Some(picture.texture));
                    gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
                }
                self.size = size;
            }
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::FRAMEBUFFER_SRGB);
            gl.color_mask(true, true, true, true);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_vertex_array(Some(self.corners));

            gl.use_program(Some(self.scene));
            let place = |name: &str| gl.get_uniform_location(self.scene, name);
            for (i, sheet) in SHEETS.iter().enumerate() {
                let [height, length, ..] = sheet.waves[1];
                let [a, b] = phases(sheet, now.time);
                gl.uniform_4_f32(place(&format!("wave[{i}]")).as_ref(), height, length, a, b);
            }
            gl.uniform_2_f32(place("size").as_ref(), size[0] as f32, size[1] as f32);
            gl.uniform_2_f32(place("view").as_ref(), now.view.x, now.view.y);
            gl.uniform_3_f32(place("lights").as_ref(), TEXT_LIGHT, STAGE_LIGHT, now.stage);
            gl.viewport(0, 0, size[0], size[1]);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.sharp.frame));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);

            gl.bind_texture(glow::TEXTURE_2D, Some(self.sharp.texture));
            gl.generate_mipmap(glow::TEXTURE_2D);
            gl.use_program(Some(self.blur));
            let place = |name: &str| gl.get_uniform_location(self.blur, name);
            gl.viewport(0, 0, small[0], small[1]);
            for (from, to, step, pick) in [
                (&self.sharp, &self.half_blurred, [1.0 / small[0] as f32, 0.0], [2.0, 1.0]),
                (&self.half_blurred, &self.blurred, [0.0, 1.0 / small[1] as f32], [0.0, 1.06]),
            ] {
                gl.bind_texture(glow::TEXTURE_2D, Some(from.texture));
                gl.uniform_2_f32(place("step").as_ref(), step[0], step[1]);
                gl.uniform_2_f32(place("pick").as_ref(), pick[0], pick[1]);
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(to.frame));
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    }
}

/// The backdrop as the window sees it: two pictures that fill it.
#[derive(Clone, Copy)]
pub struct Pictures {
    pub sharp: TextureId,
    pub blurred: TextureId,
}

unsafe fn picture(gl: &glow::Context, small_copies: bool) -> Result<Picture, String> {
    unsafe {
        let texture = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        let shrink = if small_copies { glow::LINEAR_MIPMAP_LINEAR } else { glow::LINEAR };
        for (what, value) in [
            (glow::TEXTURE_MIN_FILTER, shrink),
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, what, value as i32);
        }
        // One dark point until the first real picture: a frame needs something to draw on.
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, 1, 1, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&[6, 16, 32, 255])));
        let frame = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(frame));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(texture), 0);
        let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        if status == glow::FRAMEBUFFER_COMPLETE { Ok(Picture { texture, frame }) } else { Err(format!("frame not usable ({status:#x})")) }
    }
}

unsafe fn program(gl: &glow::Context, colour: &str) -> Result<glow::Program, String> {
    unsafe {
        let program = gl.create_program()?;
        for (kind, text) in [(glow::VERTEX_SHADER, CORNERS), (glow::FRAGMENT_SHADER, colour)] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, text);
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(gl.get_shader_info_log(shader));
            }
            gl.attach_shader(program, shader);
            gl.delete_shader(shader); // it goes with the program
        }
        gl.link_program(program);
        if gl.get_program_link_status(program) { Ok(program) } else { Err(gl.get_program_info_log(program)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sheets_move_slowly_and_smoothly_even_after_weeks() {
        for sheet in &SHEETS {
            for start in [0.0, 100.0, 30.0 * 86_400.0] {
                for k in 0..200 {
                    let time = start + f64::from(k) / 60.0;
                    for (a, b) in phases(sheet, time).into_iter().zip(phases(sheet, time + 1.0 / 60.0)) {
                        let step = f64::from(b - a).rem_euclid(TAU);
                        let step = step.min(TAU - step);
                        assert!(step > 0.0005 && step < 0.004, "{step} at {time}");
                    }
                }
            }
        }
    }
}
