use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn cubic(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), t: f32) -> (f32, f32) {
    let u = 1.0 - t;
    let tt = t * t;
    let uu = u * u;
    let uuu = uu * u;
    let ttt = tt * t;
    (
        uuu * p0.0 + 3.0 * uu * t * p1.0 + 3.0 * u * tt * p2.0 + ttt * p3.0,
        uuu * p0.1 + 3.0 * uu * t * p1.1 + 3.0 * u * tt * p2.1 + ttt * p3.1,
    )
}

fn quad(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), t: f32) -> (f32, f32) {
    let u = 1.0 - t;
    (
        u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0,
        u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1,
    )
}

fn point_in_poly(x: f32, y: f32, poly: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        let intersect = ((yi > y) != (yj > y))
            && (x < (xj - xi) * (y - yi) / ((yj - yi) + 1e-9) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn in_rounded_rect(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    if x < x0 || x > x1 || y < y0 || y > y1 {
        return false;
    }
    let cx = x.clamp(x0 + r, x1 - r);
    let cy = y.clamp(y0 + r, y1 - r);
    let dx = x - cx;
    let dy = y - cy;
    dx * dx + dy * dy <= r * r
}

struct RavenVectorGeometry {
    body_poly: Vec<(f32, f32)>,
    throat_poly: Vec<(f32, f32)>,
    eye_socket_poly: Vec<(f32, f32)>,
}

impl RavenVectorGeometry {
    fn build() -> Self {
        // Exact 512x512 coordinates matching `RAVEN_MARK_OPEN`, zoomed slightly to fill app icon crisply
        let scale_pt = |(x, y): (f32, f32)| -> (f32, f32) {
            let cx = 258.0;
            let cy = 258.0;
            ((x - cx) * 1.24 + 256.0, (y - cy) * 1.24 + 256.0)
        };

        let mut body = Vec::new();
        body.push(scale_pt((144.0, 240.0)));
        body.push(scale_pt((254.0, 181.0)));
        for i in 1..=14 {
            let t = i as f32 / 14.0;
            body.push(scale_pt(cubic(
                (254.0, 181.0),
                (278.0, 168.0),
                (304.0, 169.0),
                (322.0, 184.0),
                t,
            )));
        }
        for i in 1..=14 {
            let t = i as f32 / 14.0;
            body.push(scale_pt(cubic(
                (322.0, 184.0),
                (346.0, 188.0),
                (363.0, 198.0),
                (374.0, 212.0),
                t,
            )));
        }
        for i in 1..=12 {
            let t = i as f32 / 12.0;
            body.push(scale_pt(cubic(
                (374.0, 212.0),
                (355.0, 211.0),
                (338.0, 212.0),
                (323.0, 217.0),
                t,
            )));
        }
        for i in 1..=12 {
            let t = i as f32 / 12.0;
            body.push(scale_pt(cubic(
                (323.0, 217.0),
                (304.0, 222.0),
                (288.0, 230.0),
                (274.0, 240.0),
                t,
            )));
        }
        for i in 1..=10 {
            let t = i as f32 / 10.0;
            body.push(scale_pt(quad((274.0, 240.0), (282.0, 260.0), (279.0, 285.0), t)));
        }
        body.push(scale_pt((248.0, 346.0)));
        body.push(scale_pt((224.0, 291.0)));
        body.push(scale_pt((180.0, 336.0)));
        body.push(scale_pt((152.0, 308.0)));
        body.push(scale_pt((197.0, 263.0)));

        let mut throat = Vec::new();
        throat.push(scale_pt((273.0, 240.0)));
        for i in 1..=12 {
            let t = i as f32 / 12.0;
            throat.push(scale_pt(quad((273.0, 240.0), (282.0, 260.0), (279.0, 286.0), t)));
        }
        for i in 1..=14 {
            let t = i as f32 / 14.0;
            throat.push(scale_pt(cubic(
                (279.0, 286.0),
                (293.0, 255.0),
                (306.0, 230.0),
                (326.0, 216.0),
                t,
            )));
        }
        for i in 1..=12 {
            let t = i as f32 / 12.0;
            throat.push(scale_pt(cubic(
                (326.0, 216.0),
                (305.0, 221.0),
                (288.0, 229.0),
                (273.0, 240.0),
                t,
            )));
        }

        let mut socket = Vec::new();
        for i in 0..=12 {
            let t = i as f32 / 12.0;
            socket.push(scale_pt(quad((275.0, 201.0), (290.0, 189.0), (306.0, 198.0), t)));
        }
        for i in 1..=12 {
            let t = i as f32 / 12.0;
            socket.push(scale_pt(quad((306.0, 198.0), (292.0, 210.0), (275.0, 201.0), t)));
        }

        Self {
            body_poly: body,
            throat_poly: throat,
            eye_socket_poly: socket,
        }
    }

    fn sample_color(&self, x: f32, y: f32) -> [u8; 4] {
        // Outer transparent border outside rounded-square app icon tile
        if !in_rounded_rect(x, y, 16.0, 16.0, 496.0, 496.0, 108.0) {
            return [0, 0, 0, 0];
        }

        let map_pt = |(px, py): (f32, f32)| -> (f32, f32) {
            ((px - 258.0) * 1.24 + 256.0, (py - 258.0) * 1.24 + 256.0)
        };
        let dist2 = |c: (f32, f32)| -> f32 {
            let (cx, cy) = map_pt(c);
            (x - cx) * (x - cx) + (y - cy) * (y - cy)
        };
        let s2 = 1.24 * 1.24;

        // Near eye layers (topmost inside head)
        if dist2((293.2, 197.8)) <= (1.7 * 1.7) * s2 {
            return [0xF2, 0xEF, 0xE9, 0xFF]; // glint
        }
        if dist2((291.5, 199.5)) <= (2.9 * 2.9) * s2 {
            return [0xE0, 0xA8, 0x2E, 0xFF]; // amber core
        }
        if dist2((291.0, 199.5)) <= (5.4 * 5.4) * s2 {
            return [0xC4, 0x63, 0x3E, 0xFF]; // copper iris
        }
        if point_in_poly(x, y, &self.eye_socket_poly) {
            return [0x17, 0x19, 0x1C, 0xFF]; // dark socket
        }

        // Far 3/4 brow eye
        let (fx, fy) = map_pt((318.0, 193.0));
        let ex = (x - fx) / (6.8 * 1.24);
        let ey = (y - fy) / (4.8 * 1.24);
        if ex * ex + ey * ey <= 1.0 {
            if dist2((319.5, 192.8)) <= (2.8 * 2.8) * s2 {
                return [0xE0, 0xA8, 0x2E, 0xFF];
            }
            return [0x17, 0x19, 0x1C, 0xFF];
        }

        if point_in_poly(x, y, &self.body_poly) {
            return [0xF2, 0xEF, 0xE9, 0xFF]; // Bone Ivory
        }
        if point_in_poly(x, y, &self.throat_poly) {
            return [0xC4, 0x63, 0x3E, 0xFF]; // Oxidized Rust-Copper
        }

        // Matte Charcoal tile fill
        [0x17, 0x19, 0x1C, 0xFF]
    }
}

fn render_dib_frame(geom: &RavenVectorGeometry, size: u32) -> Vec<u8> {
    let mut bgra = vec![0u8; (size * size * 4) as usize];
    let ss = 4u32;
    let inv = 512.0 / (size * ss) as f32;

    // Bottom-up DIB scanline order (row 0 in DIB is bottom row y = size - 1)
    for py in 0..size {
        let src_y = size - 1 - py;
        for px in 0..size {
            let mut acc = [0u32; 4];
            for sy in 0..ss {
                let wy = ((src_y * ss + sy) as f32 + 0.5) * inv;
                for sx in 0..ss {
                    let wx = ((px * ss + sx) as f32 + 0.5) * inv;
                    let c = geom.sample_color(wx, wy);
                    let a = c[3] as u32;
                    acc[0] += c[0] as u32 * a;
                    acc[1] += c[1] as u32 * a;
                    acc[2] += c[2] as u32 * a;
                    acc[3] += a;
                }
            }
            let samples = ss * ss;
            let out_a = (acc[3] / samples) as u8;
            let (r, g, b) = if acc[3] > 0 {
                (
                    (acc[0] / acc[3]).min(255) as u8,
                    (acc[1] / acc[3]).min(255) as u8,
                    (acc[2] / acc[3]).min(255) as u8,
                )
            } else {
                (0, 0, 0)
            };
            let idx = ((py * size + px) * 4) as usize;
            bgra[idx] = b;
            bgra[idx + 1] = g;
            bgra[idx + 2] = r;
            bgra[idx + 3] = out_a;
        }
    }

    let mask_row_bytes = ((size + 31) / 32) * 4;
    let and_mask_len = (mask_row_bytes * size) as usize;
    let mut dib = Vec::with_capacity(40 + bgra.len() + and_mask_len);

    // BITMAPINFOHEADER (40 bytes)
    dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
    dib.extend_from_slice(&(size as i32).to_le_bytes()); // biWidth
    dib.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // biHeight (XOR + AND)
    dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression (BI_RGB)
    dib.extend_from_slice(&(bgra.len() as u32).to_le_bytes()); // biSizeImage
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());

    dib.extend_from_slice(&bgra);
    dib.resize(dib.len() + and_mask_len, 0u8);
    dib
}

fn write_multi_size_ico(dest: &Path) -> std::io::Result<()> {
    let geom = RavenVectorGeometry::build();
    let sizes = [16u32, 32, 48, 64, 128, 256];
    let frames: Vec<(u32, Vec<u8>)> = sizes
        .iter()
        .map(|&s| (s, render_dib_frame(&geom, s)))
        .collect();

    let count = frames.len() as u16;
    let mut ico = Vec::new();
    // ICONDIR
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&count.to_le_bytes());

    let mut offset = 6u32 + (frames.len() as u32) * 16;
    for (size, data) in &frames {
        let dim_byte = if *size >= 256 { 0u8 } else { *size as u8 };
        ico.push(dim_byte);
        ico.push(dim_byte);
        ico.push(0);
        ico.push(0);
        ico.extend_from_slice(&1u16.to_le_bytes()); // planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // bpp
        ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in &frames {
        ico.extend_from_slice(data);
    }

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(dest, ico)
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let assets_ico = manifest_dir.join("..").join("..").join("assets").join("raven.ico");
    let out_ico = out_dir.join("raven.ico");

    if write_multi_size_ico(&out_ico).is_ok() {
        let _ = fs::create_dir_all(assets_ico.parent().unwrap());
        let _ = fs::copy(&out_ico, &assets_ico);
    }

    let rc_path = out_dir.join("raven.rc");
    let res_path = out_dir.join("raven_icon.o");
    let ico_escaped = out_ico.to_string_lossy().replace('\\', "/");
    let rc_content = format!(
        "1 ICON \"{ico_escaped}\"\n\
         1 VERSIONINFO\n\
         FILEVERSION 1,0,0,0\n\
         PRODUCTVERSION 1,0,0,0\n\
         BEGIN\n\
           BLOCK \"StringFileInfo\"\n\
           BEGIN\n\
             BLOCK \"040904E4\"\n\
             BEGIN\n\
               VALUE \"CompanyName\", \"R.A.V.E.N\"\n\
               VALUE \"FileDescription\", \"R.A.V.E.N — Rust Agent for Voice Execution & Navigation\"\n\
               VALUE \"InternalName\", \"RAVEN\"\n\
               VALUE \"OriginalFilename\", \"R.A.V.E.N.exe\"\n\
               VALUE \"ProductName\", \"R.A.V.E.N\"\n\
               VALUE \"ProductVersion\", \"1.0.0\"\n\
             END\n\
           END\n\
           BLOCK \"VarFileInfo\"\n\
           BEGIN\n\
             VALUE \"Translation\", 0x409, 1252\n\
           END\n\
         END\n"
    );

    if fs::write(&rc_path, rc_content).is_ok() {
        let status = Command::new("windres")
            .args([
                rc_path.to_str().unwrap(),
                "-O",
                "coff",
                "-o",
                res_path.to_str().unwrap(),
            ])
            .status();
        if let Ok(st) = status {
            if st.success() && res_path.is_file() {
                println!("cargo:rustc-link-arg-bins={}", res_path.display());
            }
        }
    }
}
