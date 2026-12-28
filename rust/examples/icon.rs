//! Original jAuthX keyhole and countdown dial. Run from rust/ with
//! cargo run --release --locked --example icon to regenerate the application icons.
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use std::{f32::consts::TAU, fs, io::Cursor, path::Path};

fn pixel(x: f32, y: f32, size: u32) -> [f32; 4] {
    let u = (x.abs() - 0.52).max(0.);
    let v = (y.abs() - 0.52).max(0.);
    let edge = 0.44 - u.hypot(v);
    if edge < 0. {
        return [0.; 4];
    }
    let outer = 0.02;
    let border = if size <= 24 { 0.13 } else { 0.153 };
    if edge < outer {
        return [10., 11., 17., 255.];
    }
    if edge < border {
        let light = (-y - 0.3 * x).max(0.);
        let bevel = (1. - (edge - outer) / 0.044).max(0.);
        let t = 25. + 24. * light + 72. * bevel * light;
        return [t, t + 4., t + 14., 255.];
    }
    let r = x.hypot(y);
    let dial = if size < 32 { 8. } else { 12. };
    let index = (x.atan2(-y) / TAU * dial).round();
    let angle = TAU * index / dial;
    let along = (x * angle.sin() - y * angle.cos() - 0.61).abs();
    let across = (x * angle.cos() + y * angle.sin()).abs();
    let tick = (along - 0.05).max(0.).hypot(across) < if size <= 24 { 0.058 } else { 0.038 };
    let hole = x.hypot(y + 0.103) < 0.222 || (y > -0.07 && y < 0.338 && x.abs() < 0.09 + 0.21 * y);
    if hole || (tick && !(1.0..=2.0).contains(&index)) {
        return [21., 26., 12., 255.];
    }
    let inset = (-(edge - border) / 0.043).exp();
    let shade = 1. - (0.55 - 0.27 * y) * inset - if tick { 0.28 } else { 0. };
    let t = 1. - 0.18 * r - 0.05 * x - 0.045 * y;
    [188. * t * shade, 221. * t * shade, 77. * t * shade, 255.]
}
fn render(n: u32) -> Vec<u8> {
    let samples = if n <= 128 { 8 } else { 3 };
    let img = RgbaImage::from_fn(n, n, |x, y| {
        let mut values = [0.; 4];
        let coord =
            |p, offset| ((p * samples + offset) as f32 + 0.5) * 2. / (samples * n) as f32 - 1.;
        for i in 0..samples {
            for j in 0..samples {
                let c = pixel(coord(x, i), coord(y, j), n);
                for k in 0..4 {
                    values[k] += c[k];
                }
            }
        }
        let alpha = values[3];
        let mut color = values.map(|v| (255. * v / alpha.max(1.)).round() as u8);
        color[3] = (alpha / (samples * samples) as f32).round() as u8;
        Rgba(color)
    });
    let mut data = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img)
        .write_to(&mut data, ImageFormat::Png)
        .unwrap();
    data.into_inner()
}
fn main() -> std::io::Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../JAuth/logo");
    let mut ico = vec![0, 0, 1, 0, 5, 0];
    let mut payload = Vec::new();
    let mut icns = b"icns\0\0\0\0".to_vec();
    for (n, kind) in [
        (16, "icp4"),
        (32, "icp5"),
        (48, ""),
        (64, "icp6"),
        (128, "ic07"),
        (256, "ic08"),
        (512, "ic09"),
        (1024, "ic10"),
    ] {
        let png = render(n);
        if n <= 256 && n != 64 {
            fs::write(dir.join(format!("logo{n}.png")), &png)?;
            ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
            ico.extend((png.len() as u32).to_le_bytes());
            ico.extend((86 + payload.len() as u32).to_le_bytes());
            payload.extend_from_slice(&png);
        }
        if n == 512 {
            fs::write(dir.join("logo.png"), &png)?;
            fs::write(dir.join("installer.png"), &png)?;
        }
        if !kind.is_empty() {
            icns.extend(kind.as_bytes());
            icns.extend((png.len() as u32 + 8).to_be_bytes());
            icns.extend(&png);
        }
    }
    ico.extend(payload);
    let len = icns.len() as u32;
    icns[4..8].copy_from_slice(&len.to_be_bytes());
    fs::write(dir.join("logo.ico"), ico)?;
    fs::write(dir.join("logo.icns"), icns)
}
