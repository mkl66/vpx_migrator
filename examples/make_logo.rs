//! Draws assets/logo.png and assets/logo.ico: a big folder full of tables on the left,
//! the pinball of the VPX Optimizer logo flying along an arc to three folders on the right
//! (VPX 10.8 "all in one folder" -> VPX 10.9 "one folder per table").
//!
//!     cargo run --example make_logo

use image::{Rgba, RgbaImage, imageops::FilterType};

const N: u32 = 512;

type Col = [f32; 4];

fn rgb(hex: u32) -> Col {
    [((hex >> 16) & 255) as f32 / 255.0, ((hex >> 8) & 255) as f32 / 255.0, (hex & 255) as f32 / 255.0, 1.0]
}

fn with_alpha(c: Col, a: f32) -> Col {
    [c[0], c[1], c[2], c[3] * a]
}

struct Canvas {
    px: Vec<Col>,
}

impl Canvas {
    /// Paints 'color(x, y)' where the signed distance 'sdf(x, y)' is negative (1 px soft edge)
    fn shape(&mut self, sdf: impl Fn(f32, f32) -> f32, color: impl Fn(f32, f32) -> Col) {
        for y in 0..N {
            for x in 0..N {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let d = sdf(fx, fy);
                let cover = (0.5 - d).clamp(0.0, 1.0);
                if cover <= 0.0 {
                    continue;
                }
                let c = color(fx, fy);
                let a = c[3] * cover;
                let p = &mut self.px[(y * N + x) as usize];
                let out_a = a + p[3] * (1.0 - a);
                for i in 0..3 {
                    p[i] = if out_a > 0.0 { (c[i] * a + p[i] * p[3] * (1.0 - a)) / out_a } else { 0.0 };
                }
                p[3] = out_a;
            }
        }
    }

    fn fill(&mut self, sdf: impl Fn(f32, f32) -> f32, c: Col) {
        self.shape(sdf, |_, _| c);
    }

    fn image(&self) -> RgbaImage {
        RgbaImage::from_fn(N, N, |x, y| {
            let p = self.px[(y * N + x) as usize];
            Rgba([(p[0] * 255.0).round() as u8, (p[1] * 255.0).round() as u8, (p[2] * 255.0).round() as u8, (p[3] * 255.0).round() as u8])
        })
    }
}

fn rbox(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (hx, hy) = ((x1 - x0) / 2.0 - r, (y1 - y0) / 2.0 - r);
    let (qx, qy) = ((x - cx).abs() - hx, (y - cy).abs() - hy);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

fn circle(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> f32 {
    ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - r
}

/// A line from a to b, 'w' wide with round ends
fn capsule(x: f32, y: f32, a: (f32, f32), b: (f32, f32), w: f32) -> f32 {
    let (px, py, bx, by) = (x - a.0, y - a.1, b.0 - a.0, b.1 - a.1);
    let h = ((px * bx + py * by) / (bx * bx + by * by)).clamp(0.0, 1.0);
    ((px - bx * h).powi(2) + (py - by * h).powi(2)).sqrt() - w / 2.0
}

/// A triangle (any winding)
fn triangle(x: f32, y: f32, p: [(f32, f32); 3]) -> f32 {
    let mut d = f32::MAX;
    let mut sign = 0.0f32;
    let mut all_same = true;
    for i in 0..3 {
        let (a, b) = (p[i], p[(i + 1) % 3]);
        d = d.min(capsule(x, y, a, b, 0.0));
        let cross = (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0);
        if i == 0 {
            sign = cross.signum();
        } else if cross.signum() != sign {
            all_same = false;
        }
    }
    if all_same { -d } else { d }
}

/// A folder: back with its tab, a sheet sticking out, the front
fn folder(c: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, back: u32, front: u32, sheets: &[u32]) {
    let w = x1 - x0;
    let h = y1 - y0;
    let r = (h * 0.12).max(4.0);
    c.fill(|x, y| rbox(x, y, x0, y0, x0 + w * 0.42, y0 + h * 0.3, r), rgb(back));
    c.fill(|x, y| rbox(x, y, x0, y0 + h * 0.12, x1, y1, r), rgb(back));
    for (i, s) in sheets.iter().enumerate() {
        let off = i as f32 * w * 0.09;
        let (sx0, sx1) = (x0 + w * 0.1 + off, x1 - w * 0.22 + off);
        c.fill(|x, y| rbox(x, y, sx0, y0 + h * 0.02 + off * 0.5, sx1, y1 - h * 0.2, r * 0.5), rgb(*s));
    }
    let ft = y0 + h * 0.34;
    let (lc, dc) = (rgb(front), rgb(back));
    c.shape(|x, y| rbox(x, y, x0, ft, x1, y1, r), |_, y| {
        let t = ((y - ft) / (y1 - ft)).clamp(0.0, 1.0);
        [lc[0] + (dc[0] - lc[0]) * t * 0.6, lc[1] + (dc[1] - lc[1]) * t * 0.6, lc[2] + (dc[2] - lc[2]) * t * 0.6, 1.0]
    });
    // a light edge on top of the front
    c.fill(|x, y| capsule(x, y, (x0 + r, ft + 2.5), (x1 - r, ft + 2.5), 2.5), with_alpha(rgb(0xffffff), 0.45));
}

/// The pinball of the VPX Optimizer logo: there it is squeezed in a press, here it gets its round shape back
fn ball(src: &RgbaImage, c: &mut Canvas, cx: f32, cy: f32, r: f32) {
    // the ball in the optimizer logo: an ellipse
    let (sx, sy, rx, ry) = (256.0f32, 294.0f32, 113.0f32, 96.0f32);
    let sample = |x: f32, y: f32| -> Col {
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let get = |xx: f32, yy: f32| {
            let p = src.get_pixel((xx as u32).min(src.width() - 1), (yy as u32).min(src.height() - 1));
            [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, 1.0]
        };
        let (a, b, cc, d) = (get(x0, y0), get(x0 + 1.0, y0), get(x0, y0 + 1.0), get(x0 + 1.0, y0 + 1.0));
        let mut o = [0.0; 4];
        for i in 0..4 {
            o[i] = (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (cc[i] * (1.0 - fx) + d[i] * fx) * fy;
        }
        o
    };
    c.shape(|x, y| circle(x, y, cx, cy, r), |x, y| sample(sx + (x - cx) / r * rx, sy + (y - cy) / r * ry));
}

fn main() {
    let src = image::open("assets/optimizer_logo.png").expect("assets/optimizer_logo.png").to_rgba8();
    let mut c = Canvas { px: vec![[0.0; 4]; (N * N) as usize] };

    // background with a colored border, like the optimizer logo
    let (cyan, green) = (rgb(0x3fd0ff), rgb(0x5ff0a0));
    c.shape(|x, y| rbox(x, y, 14.0, 14.0, 498.0, 498.0, 86.0), |x, y| {
        let t = ((x + y) / 1024.0).clamp(0.0, 1.0);
        [cyan[0] + (green[0] - cyan[0]) * t, cyan[1] + (green[1] - cyan[1]) * t, cyan[2] + (green[2] - cyan[2]) * t, 1.0]
    });
    let (bg0, bg1) = (rgb(0x174a3a), rgb(0x071611));
    c.shape(|x, y| rbox(x, y, 26.0, 26.0, 486.0, 486.0, 75.0), |x, y| {
        let t = ((((x - 256.0).powi(2) + (y - 230.0).powi(2)).sqrt()) / 330.0).clamp(0.0, 1.0);
        [bg0[0] + (bg1[0] - bg0[0]) * t, bg0[1] + (bg1[1] - bg0[1]) * t, bg0[2] + (bg1[2] - bg0[2]) * t, 1.0]
    });

    // the old layout: one big folder with all tables
    folder(&mut c, 52.0, 268.0, 232.0, 432.0, 0xd07a10, 0xffb43c, &[0xffffff, 0xd8f6ff, 0xffd9ec]);

    // the new layout: one folder per table
    let small = [(0x1680b8, 0x46d0ff, 0xd8f6ff), (0xb8306e, 0xff6fae, 0xffd9ec), (0x23905a, 0x5ff0a0, 0xe0ffe8)];
    let tops = [236.0, 306.0, 376.0];
    for ((back, front, sheet), top) in small.iter().zip(tops) {
        folder(&mut c, 338.0, top, 462.0, top + 60.0, *back, *front, &[*sheet]);
    }

    // the way of the tables: dashed arc from the big folder over to the small ones
    let arc = |t: f32| -> (f32, f32) {
        let (a, ctrl, b) = ((150.0, 262.0), (250.0, 40.0), (360.0, 230.0));
        let u = 1.0 - t;
        (u * u * a.0 + 2.0 * u * t * ctrl.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * ctrl.1 + t * t * b.1)
    };
    let yellow = rgb(0xffe04a);
    for i in 0..14 {
        let (t0, t1) = (i as f32 / 14.0, (i as f32 + 0.5) / 14.0);
        if (0.36..0.66).contains(&t0) {
            continue; // the ball is there
        }
        let (a, b) = (arc(t0), arc(t1));
        c.fill(|x, y| capsule(x, y, a, b, 9.0), yellow);
    }
    // arrow head at the end of the arc
    let (end, before) = (arc(0.97), arc(0.9));
    let (dx, dy) = (end.0 - before.0, end.1 - before.1);
    let len = (dx * dx + dy * dy).sqrt();
    let (ux, uy) = (dx / len, dy / len);
    let tip = (end.0 + ux * 22.0, end.1 + uy * 22.0);
    let l = (end.0 - uy * 15.0, end.1 + ux * 15.0);
    let r = (end.0 + uy * 15.0, end.1 - ux * 15.0);
    c.fill(|x, y| triangle(x, y, [tip, l, r]) - 1.5, yellow);

    // the ball on its way, with speed lines behind it
    let (bx, by, br) = (252.0, 150.0, 74.0);
    for (dy, len, w) in [(-34.0f32, 64.0f32, 9.0f32), (0.0, 86.0, 10.0), (34.0, 64.0, 9.0)] {
        let y0 = by + dy;
        let x1 = bx - br * (1.0 - (dy / br).powi(2)).sqrt() - 14.0;
        c.fill(|x, y| capsule(x, y, (x1 - len, y0 + len * 0.28), (x1, y0), w), with_alpha(yellow, 0.95));
    }
    c.fill(|x, y| circle(x, y, bx + 4.0, by + 7.0, br + 2.0), with_alpha(rgb(0x000000), 0.35));
    ball(&src, &mut c, bx, by, br);

    let img = c.image();
    img.save("assets/logo.png").unwrap();
    let frames: Vec<_> = [256u32, 64, 48, 32, 16]
        .iter()
        .map(|&s| {
            let small = image::imageops::resize(&img, s, s, FilterType::Lanczos3);
            image::codecs::ico::IcoFrame::as_png(small.as_raw(), s, s, image::ExtendedColorType::Rgba8).unwrap()
        })
        .collect();
    let file = std::fs::File::create("assets/logo.ico").unwrap();
    image::codecs::ico::IcoEncoder::new(file).encode_images(&frames).unwrap();
    println!("assets/logo.png, assets/logo.ico");
}
