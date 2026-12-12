use std::io::Write;
use std::path::Path;

const SIZES: [u32; 5] = [16, 32, 48, 64, 256];
const SS: u32 = 4;

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]
}

fn sd_rounded_box(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = px.abs() - (hx - r);
    let qy = py.abs() - (hy - r);
    let ax = qx.max(0.0);
    let ay = qy.max(0.0);
    (ax * ax + ay * ay).sqrt() + qx.max(qy).min(0.0) - r
}

fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let len2 = vx * vx + vy * vy;
    let t = if len2 > 0.0 { (wx * vx + wy * vy) / len2 } else { 0.0 }.clamp(0.0, 1.0);
    let dx = wx - vx * t;
    let dy = wy - vy * t;
    (dx * dx + dy * dy).sqrt()
}

fn sd_triangle(px: f32, py: f32) -> f32 {
    let edges = [
        ((0.29, 0.50), (0.71, 0.50)),
        ((0.71, 0.50), (0.50, 0.735)),
        ((0.50, 0.735), (0.29, 0.50)),
    ];
    let mut d = f32::MAX;
    let mut inside = false;
    for ((ax, ay), (bx, by)) in edges {
        d = d.min(sd_segment(px, py, ax, ay, bx, by));
        if (ay > py) != (by > py) {
            let x = ax + (py - ay) * (bx - ax) / (by - ay);
            if px < x {
                inside = !inside;
            }
        }
    }
    if inside { -d } else { d }
}

fn sample(u: f32, v: f32, feather: f32) -> [f32; 4] {
    let bg_d = sd_rounded_box(u - 0.5, v - 0.5, 0.5, 0.5, 0.24);
    let bg_a = clamp01(0.5 - bg_d / feather);
    let top = [0.118, 0.129, 0.188];
    let bottom = [0.063, 0.067, 0.094];
    let mut rgb = mix3(top, bottom, v);
    let dx = (u - 0.5) * 1.15;
    let dy = (v - 0.36) * 1.4;
    let glow = (-(dx * dx + dy * dy) / (2.0 * 0.27 * 0.27)).exp() * 0.5;
    rgb = mix3(rgb, [0.486, 0.62, 1.0], glow);
    let shaft_d = sd_rounded_box(u - 0.5, v - 0.41, 0.047, 0.145, 0.035);
    let arrow_d = shaft_d.min(sd_triangle(u, v));
    let arrow_a = clamp01(0.5 - arrow_d / feather);
    let t = clamp01((v - 0.27) / 0.47);
    let arrow_rgb = mix3([0.98, 0.985, 1.0], [0.70, 0.81, 1.0], t);
    let straight = mix3(rgb, arrow_rgb, arrow_a);
    [straight[0] * bg_a, straight[1] * bg_a, straight[2] * bg_a, bg_a]
}

fn to_byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn render(size: u32) -> Vec<u8> {
    let hi = size * SS;
    let feather = 1.4 / hi as f32;
    let mut acc = vec![[0.0f32; 4]; (size * size) as usize];
    for y in 0..hi {
        for x in 0..hi {
            let u = (x as f32 + 0.5) / hi as f32;
            let v = (y as f32 + 0.5) / hi as f32;
            let s = sample(u, v, feather);
            let idx = ((y / SS) * size + (x / SS)) as usize;
            for c in 0..4 {
                acc[idx][c] += s[c];
            }
        }
    }
    let n = (SS * SS) as f32;
    let mut out = vec![0u8; (size * size * 4) as usize];
    for (i, p) in acc.iter().enumerate() {
        let a = p[3] / n;
        if a > 0.0001 {
            out[i * 4] = to_byte(p[0] / n / a);
            out[i * 4 + 1] = to_byte(p[1] / n / a);
            out[i * 4 + 2] = to_byte(p[2] / n / a);
        }
        out[i * 4 + 3] = to_byte(a);
    }
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn write_chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(name);
    out.extend_from_slice(data);
    let mut crc_data = name.to_vec();
    crc_data.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_data).to_be_bytes());
}

fn png_encode(size: u32, rgba: &[u8]) -> Vec<u8> {
    let stride = (size * 4) as usize;
    let mut raw = Vec::with_capacity((stride + 1) * size as usize);
    for row in rgba.chunks(stride) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(&raw).unwrap();
    let idat = encoder.finish().unwrap();
    let mut out = vec![137u8, 80, 78, 71, 13, 10, 26, 10];
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&size.to_be_bytes());
    ihdr.extend_from_slice(&size.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    write_chunk(&mut out, b"IHDR", &ihdr);
    write_chunk(&mut out, b"IDAT", &idat);
    write_chunk(&mut out, b"IEND", &[]);
    out
}

fn build_icon() -> Vec<u8> {
    let mut images: Vec<Vec<u8>> = Vec::new();
    for &size in &SIZES {
        images.push(png_encode(size, &render(size)));
    }
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6u32 + 16 * images.len() as u32;
    for (image, &size) in images.iter().zip(SIZES.iter()) {
        let byte = if size == 256 { 0 } else { size as u8 };
        out.push(byte);
        out.push(byte);
        out.push(0);
        out.push(0);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(image.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += image.len() as u32;
    }
    for image in &images {
        out.extend_from_slice(image);
    }
    out
}

fn ensure_icon() {
    let path = Path::new("assets").join("icon.ico");
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 0 {
            return;
        }
    }
    std::fs::create_dir_all("assets").unwrap();
    std::fs::write(&path, build_icon()).unwrap();
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    ensure_icon();
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icon.ico");
        resource.compile().unwrap();
    }
}
