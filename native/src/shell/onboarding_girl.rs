// the android onboarding girl, 9 cut-out layers and a tilted mochy phone that breathe, blink, sway their hair and drift the hand

use crate::gfx::{Gpu, ImageId, Rect, Renderer, Scene};
use resvg::{tiny_skia, usvg};
use std::f32::consts::TAU;

// exact canvas & layer rects from android's GirlRig.kt
pub(crate) const FRAME_LEFT: f32 = 225.0;
pub(crate) const FRAME_TOP: f32 = 178.0;
pub(crate) const FRAME_WIDTH: f32 = 1149.0;
pub(crate) const FRAME_HEIGHT: f32 = 1858.0;

#[derive(Clone, Copy)]
struct LayerBox {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

const BASE: LayerBox = LayerBox { x: 255.0, y: 208.0, w: 1079.0, h: 1828.0 };
const HAIR: LayerBox = LayerBox { x: 421.0, y: 210.0, w: 631.0, h: 637.0 };
const EYE_L: LayerBox = LayerBox { x: 563.0, y: 507.0, w: 127.0, h: 70.0 };
const EYE_R: LayerBox = LayerBox { x: 769.0, y: 543.0, w: 126.0, h: 73.0 };
const EYE_L_SHUT: LayerBox = LayerBox { x: 562.0, y: 528.0, w: 122.0, h: 37.0 };
const EYE_R_SHUT: LayerBox = LayerBox { x: 778.0, y: 571.0, w: 125.0, h: 32.0 };
const MOUTH: LayerBox = LayerBox { x: 663.0, y: 636.0, w: 98.0, h: 107.0 };
const HAND: LayerBox = LayerBox { x: 978.0, y: 762.0, w: 356.0, h: 282.0 };
const MOTION: LayerBox = LayerBox { x: 938.0, y: 763.0, w: 79.0, h: 217.0 };

// phone box centred on android's PhoneCenterX/Y with enough margin for the 6.31 deg tilt
const PHONE_CX: f32 = 1141.9;
const PHONE_CY: f32 = 845.4;
const PHONE_BOX_W: f32 = 340.0;
const PHONE_BOX_H: f32 = 590.0;

const EYE_L_LID: f32 = EYE_L_SHUT.y + EYE_L_SHUT.h * 0.8;
const EYE_R_LID: f32 = EYE_R_SHUT.y + EYE_R_SHUT.h * 0.8;
const MOUTH_TOP: f32 = MOUTH.y + 10.0;

const LOOP_SECS: f32 = 8.0;

const BYTES_BASE: &[u8] = include_bytes!("../../assets/onboarding/onboarding_girl_base.webp");
const BYTES_HAIR: &[u8] = include_bytes!("../../assets/onboarding/onboarding_girl_hair.webp");
const BYTES_EYE_L: &[u8] = include_bytes!("../../assets/onboarding/onboarding_girl_eye_l.webp");
const BYTES_EYE_R: &[u8] = include_bytes!("../../assets/onboarding/onboarding_girl_eye_r.webp");
const BYTES_EYE_L_SHUT: &[u8] = include_bytes!("../../assets/onboarding/onboarding_girl_eye_l_closed.webp");
const BYTES_EYE_R_SHUT: &[u8] = include_bytes!("../../assets/onboarding/onboarding_girl_eye_r_closed.webp");
const BYTES_MOUTH: &[u8] = include_bytes!("../../assets/onboarding/onboarding_girl_mouth.webp");
const BYTES_HAND: &[u8] = include_bytes!("../../assets/onboarding/onboarding_girl_phone_hand.webp");
const BYTES_MOTION: &[u8] = include_bytes!("../../assets/onboarding/onboarding_girl_motion.webp");

pub(crate) struct GirlTextures {
    base: ImageId,
    hair: ImageId,
    eye_l: ImageId,
    eye_r: ImageId,
    eye_l_shut: ImageId,
    eye_r_shut: ImageId,
    mouth: ImageId,
    phone: ImageId,
    hand: ImageId,
    motion: ImageId,
}

impl GirlTextures {
    pub(crate) fn load(gpu: &Gpu, renderer: &mut Renderer) -> Option<Self> {
        Some(Self {
            base: upload_webp(gpu, renderer, BYTES_BASE)?,
            hair: upload_webp(gpu, renderer, BYTES_HAIR)?,
            eye_l: upload_webp(gpu, renderer, BYTES_EYE_L)?,
            eye_r: upload_webp(gpu, renderer, BYTES_EYE_R)?,
            eye_l_shut: upload_webp(gpu, renderer, BYTES_EYE_L_SHUT)?,
            eye_r_shut: upload_webp(gpu, renderer, BYTES_EYE_R_SHUT)?,
            mouth: upload_webp(gpu, renderer, BYTES_MOUTH)?,
            phone: upload_phone_svg(gpu, renderer)?,
            hand: upload_webp(gpu, renderer, BYTES_HAND)?,
            motion: upload_webp(gpu, renderer, BYTES_MOTION)?,
        })
    }

    pub(crate) fn dispose(self, renderer: &mut Renderer) {
        for id in [self.base, self.hair, self.eye_l, self.eye_r, self.eye_l_shut, self.eye_r_shut, self.mouth, self.phone, self.hand, self.motion] {
            renderer.remove_image(id);
        }
    }
}

pub(crate) struct GirlMotion {
    blink_at: f32,
    blink_twice: bool,
    rng: u64,
}

impl Default for GirlMotion {
    fn default() -> Self {
        Self { blink_at: 1.6, blink_twice: false, rng: 0x243f_6a88_85a3_08d3 }
    }
}

impl GirlMotion {
    fn next_f32(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.rng >> 40) as f32) / ((1u32 << 24) as f32)
    }

    fn blink_open(&mut self, t: f32) -> f32 {
        if t < self.blink_at - 6.0 {
            self.blink_at = t + 1.6;
        }
        while t > self.blink_at + 1.0 {
            self.blink_at += 2.4 + self.next_f32() * 3.4;
            self.blink_twice = self.next_f32() < 0.22;
        }
        let s = t - self.blink_at;
        let second = if self.blink_twice { blink_curve(s - 0.42) } else { 1.0 };
        blink_curve(s).min(second)
    }

    // draws the animated girl fitted into bounds (keeping the phone + hoodie crisp and alive)
    pub(crate) fn draw(&mut self, scene: &mut Scene, tex: &GirlTextures, bounds: Rect, t: f32, animated: bool, opacity: f32) {
        if opacity <= 0.001 {
            return;
        }
        let scale = (bounds.w / FRAME_WIDTH).min(bounds.h / FRAME_HEIGHT);
        let draw_w = FRAME_WIDTH * scale;
        let draw_h = FRAME_HEIGHT * scale;
        let ox = bounds.x + (bounds.w - draw_w) * 0.5;
        let oy = bounds.y + (bounds.h - draw_h);

        let (breath, head_dx, head_dy, hair_dx, hair_dy, phone_x, phone_y, eyes_open, mouth_open) = if animated {
            let turn = TAU * (t / LOOP_SECS);
            let breath = (turn * 2.0).sin();
            let head_sway = 0.75 * turn.sin() + 0.2 * (turn * 2.0 + 0.8).sin();
            let head_dx = head_sway * 2.2;
            let head_dy = -breath * 2.0;
            let swell = 1.0 + 0.22 * turn.sin();
            let hair_dx = head_dx + 4.4 * swell * (turn * 2.0 - 0.6).sin();
            let hair_dy = head_dy - 1.1 * (turn * 2.0).sin().abs();
            let phone_x = 1.8 * (turn + 2.4).sin();
            let phone_y = 2.6 * (turn * 2.0 + 0.5).sin();
            let eyes_open = self.blink_open(t);
            let mouth_open = 1.0 - 0.07 * (0.5 - 0.5 * (turn * 2.0).cos());
            (breath, head_dx, head_dy, hair_dx, hair_dy, phone_x, phone_y, eyes_open, mouth_open)
        } else {
            (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0)
        };

        let to_rect = |l: LayerBox, dx: f32, dy: f32| {
            Rect::new(
                ox + (l.x - FRAME_LEFT + dx) * scale,
                oy + (l.y - FRAME_TOP + dy) * scale,
                l.w * scale,
                l.h * scale,
            )
        };

        // subtle breathing lift anchored at the bottom center of the frame
        let breath_scale = 1.0 + 0.0045 * breath;
        scene.push_transform(breath_scale, (ox + draw_w * 0.5, oy + draw_h), (0.0, 0.0));

        // 1. base body & green hoodie
        scene.image(tex.base, to_rect(BASE, 0.0, 0.0), 0.0, opacity);

        // 2. open/closed eyes with android's squash-toward-lid crossfade so blinks never pop
        draw_eye(scene, tex.eye_l, EYE_L, tex.eye_l_shut, EYE_L_SHUT, EYE_L_LID, eyes_open, ox, oy, scale, head_dx, head_dy, opacity);
        draw_eye(scene, tex.eye_r, EYE_R, tex.eye_r_shut, EYE_R_SHUT, EYE_R_LID, eyes_open, ox, oy, scale, head_dx, head_dy, opacity);

        // 3. mouth easing gently from its top lip on each breath
        let mw = MOUTH.w * (1.0 + 0.05 * (1.0 - mouth_open));
        let mh = MOUTH.h * mouth_open;
        let mx = MOUTH.x + (MOUTH.w - mw) * 0.5 + head_dx;
        let my = MOUTH_TOP + (MOUTH.y - MOUTH_TOP) * mouth_open + head_dy;
        scene.image(
            tex.mouth,
            Rect::new(ox + (mx - FRAME_LEFT) * scale, oy + (my - FRAME_TOP) * scale, mw * scale, mh * scale),
            0.0,
            opacity,
        );

        // 4. flowing blue hair on top of the face
        scene.image(tex.hair, to_rect(HAIR, hair_dx, hair_dy), 0.0, opacity);

        // 5. tilted mochy phone held between her hoodie and fingers
        let phone_box = LayerBox { x: PHONE_CX - PHONE_BOX_W * 0.5, y: PHONE_CY - PHONE_BOX_H * 0.5, w: PHONE_BOX_W, h: PHONE_BOX_H };
        scene.image(tex.phone, to_rect(phone_box, phone_x, phone_y), 0.0, opacity);

        // 6. sleeve motion lines (half follow) + foreground fingers wrapping the phone
        scene.image(tex.motion, to_rect(MOTION, phone_x * 0.5, phone_y * 0.5), 0.0, opacity);
        scene.image(tex.hand, to_rect(HAND, phone_x, phone_y), 0.0, opacity);

        scene.pop_transform();
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_eye(
    scene: &mut Scene,
    open_img: ImageId,
    open_l: LayerBox,
    shut_img: ImageId,
    shut_l: LayerBox,
    lid_y: f32,
    amount: f32,
    ox: f32,
    oy: f32,
    scale: f32,
    dx: f32,
    dy: f32,
    opacity: f32,
) {
    let t = ((amount - 0.12) / 0.33).clamp(0.0, 1.0);
    let shown = t * t * (3.0 - 2.0 * t);
    if shown > 0.001 {
        let sy = 0.15 + 0.85 * amount;
        let eh = open_l.h * sy;
        let ey = lid_y + (open_l.y - lid_y) * sy + dy;
        let r = Rect::new(ox + (open_l.x + dx - FRAME_LEFT) * scale, oy + (ey - FRAME_TOP) * scale, open_l.w * scale, eh * scale);
        scene.image(open_img, r, 0.0, opacity * shown);
    }
    if shown < 0.999 {
        let r = Rect::new(
            ox + (shut_l.x + dx - FRAME_LEFT) * scale,
            oy + (shut_l.y + dy - FRAME_TOP) * scale,
            shut_l.w * scale,
            shut_l.h * scale,
        );
        scene.image(shut_img, r, 0.0, opacity * (1.0 - shown));
    }
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn blink_curve(s: f32) -> f32 {
    if s < 0.0 {
        1.0
    } else if s < 0.12 {
        1.0 - smoothstep(0.0, 0.12, s)
    } else if s < 0.18 {
        0.0
    } else if s < 0.40 {
        smoothstep(0.18, 0.40, s)
    } else {
        1.0
    }
}

fn upload_webp(gpu: &Gpu, renderer: &mut Renderer, bytes: &[u8]) -> Option<ImageId> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let mut rgba = img.into_raw();
    premultiply(&mut rgba);
    Some(renderer.upload_image_premul(gpu, w, h, &rgba))
}

// renders android's 6.31-degree tilted mochy phone once into a crisp premultiplied texture
fn upload_phone_svg(gpu: &Gpu, renderer: &mut Renderer) -> Option<ImageId> {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 340 590" width="340" height="590">
  <defs>
    <linearGradient id="scr" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#5C5C5C"/>
      <stop offset="100%" stop-color="#3B3B3B"/>
    </linearGradient>
  </defs>
  <g transform="translate(170 295) rotate(6.31) translate(-124.85 -268.9)">
    <rect x="0" y="0" width="249.7" height="537.8" rx="26" fill="#FFFFFF"/>
    <rect x="2.6" y="2.6" width="244.5" height="532.6" rx="23.4" fill="#000000"/>
    <rect x="6.0" y="6.0" width="237.7" height="525.8" rx="20.0" fill="url(#scr)"/>
    <g transform="translate(72 214) scale(0.78)">
      <path d="M107.83 45.93C124.5 55.55 124.5 79.61 107.83 89.23L52.33 121.27C35.66 130.9 14.83 118.87 14.83 99.62V35.54C14.83 16.29 35.66 4.26 52.33 13.89L107.83 45.93Z" fill="none" stroke="#FFFFFF" stroke-opacity="0.92" stroke-width="19" stroke-linecap="round" stroke-linejoin="round"/>
      <path d="M41.33 61.58L52.83 47.58L64.33 61.58" fill="none" stroke="#FFFFFF" stroke-opacity="0.92" stroke-width="11" stroke-linecap="round" stroke-linejoin="round"/>
      <path d="M54.65 74.58C56.2 83.02 66.2 98.28 87.27 99.5" fill="none" stroke="#FFFFFF" stroke-opacity="0.92" stroke-width="11" stroke-linecap="round" stroke-linejoin="round"/>
    </g>
  </g>
</svg>"##;
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).ok()?;
    let (w, h) = (340u32, 590u32);
    let mut pixmap = tiny_skia::Pixmap::new(w, h)?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
    Some(renderer.upload_image_premul(gpu, w, h, pixmap.data()))
}

fn premultiply(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a < 255 {
            px[0] = ((px[0] as u32 * a + 127) / 255) as u8;
            px[1] = ((px[1] as u32 * a + 127) / 255) as u8;
            px[2] = ((px[2] as u32 * a + 127) / 255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blink_closes_holds_and_reopens_smoothly() {
        assert_eq!(blink_curve(-0.1), 1.0);
        assert!(blink_curve(0.06) > 0.3 && blink_curve(0.06) < 0.7);
        assert_eq!(blink_curve(0.15), 0.0);
        assert!(blink_curve(0.29) > 0.3 && blink_curve(0.29) < 0.7);
        assert_eq!(blink_curve(0.5), 1.0);
    }

    #[test]
    fn embedded_layers_decode_cleanly() {
        for bytes in [BYTES_BASE, BYTES_HAIR, BYTES_EYE_L, BYTES_EYE_R, BYTES_EYE_L_SHUT, BYTES_EYE_R_SHUT, BYTES_MOUTH, BYTES_HAND, BYTES_MOTION] {
            let img = image::load_from_memory(bytes).expect("embedded onboarding layer should decode");
            assert!(img.width() > 0 && img.height() > 0);
        }
    }
}
