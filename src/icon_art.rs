//! Procedurally generated application icon.
//!
//! Both the window/tray icon and the `icon.ico` embedded into the executable
//! (see `build.rs`) are produced from this module, so the project never depends
//! on external image assets. The artwork is a rounded shield with a bold `Z`
//! rendered in the accent gradient used by the UI.

const TOP: [f32; 3] = [109.0, 140.0, 255.0];
const BOTTOM: [f32; 3] = [160.0, 108.0, 255.0];

/// Renders an RGBA8 icon of `size` x `size` pixels.
pub fn render_rgba(size: u32) -> Vec<u8> {
    let size = size.clamp(8, 512);
    // Supersample small icons more aggressively to keep the shield smooth.
    let ss: u32 = if size <= 64 { 4 } else { 2 };
    let sample_size = size * ss;

    let mut acc = vec![0u32; (size * size * 4) as usize];
    for sy in 0..sample_size {
        for sx in 0..sample_size {
            let x = (sx as f32 + 0.5) / sample_size as f32;
            let y = (sy as f32 + 0.5) / sample_size as f32;
            let Some(pixel) = sample(x, y) else {
                continue;
            };
            let px = (sx / ss) as usize;
            let py = (sy / ss) as usize;
            let base = (py * size as usize + px) * 4;
            for channel in 0..4 {
                acc[base + channel] += pixel[channel] as u32;
            }
        }
    }

    let area = (ss * ss) as u32;
    let mut out = vec![0u8; (size * size * 4) as usize];
    for (dst, value) in out.iter_mut().zip(acc.iter()) {
        *dst = (value / area) as u8;
    }
    out
}

fn sample(x: f32, y: f32) -> Option<[u8; 4]> {
    if !inside_shield(x, y) {
        return None;
    }

    let mut color = gradient(y);
    // Inner border keeps the 16 px tray icon readable on dark taskbars.
    if !eroded(x, y) {
        color = mix(color, [242.0, 245.0, 255.0], 0.42);
    }

    if inside_z(x - 0.012, y - 0.016) && !inside_z(x, y) {
        color = mix(color, [24.0, 20.0, 52.0], 0.45);
    }

    if inside_z(x, y) {
        color = [246.0, 248.0, 255.0];
    }

    Some([
        color[0].clamp(0.0, 255.0) as u8,
        color[1].clamp(0.0, 255.0) as u8,
        color[2].clamp(0.0, 255.0) as u8,
        255,
    ])
}

fn gradient(y: f32) -> [f32; 3] {
    let t = ((y - 0.07) / 0.87).clamp(0.0, 1.0);
    let mut color = mix(TOP, BOTTOM, t);
    // Soft top-left highlight.
    let dx = 0.34 - 0.0;
    let _ = dx;
    let glow = ((0.42 - y) / 0.42).clamp(0.0, 1.0);
    color = mix(color, [210.0, 222.0, 255.0], glow * 0.12);
    color
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

const LEFT: f32 = 0.11;
const RIGHT: f32 = 0.89;
const TOP_Y: f32 = 0.065;
const SHOULDER_Y: f32 = 0.575;
const BOTTOM_Y: f32 = 0.945;
const CORNER_R: f32 = 0.165;

fn inside_shield(x: f32, y: f32) -> bool {
    if !(TOP_Y..=BOTTOM_Y).contains(&y) || !(LEFT..=RIGHT).contains(&x) {
        return false;
    }

    if y <= SHOULDER_Y {
        // Rounded rectangle with only the two top corners rounded.
        if y < TOP_Y + CORNER_R {
            let cy = TOP_Y + CORNER_R;
            if x < LEFT + CORNER_R {
                let dx = LEFT + CORNER_R - x;
                let dy = cy - y;
                return dx * dx + dy * dy <= CORNER_R * CORNER_R;
            }
            if x > RIGHT - CORNER_R {
                let dx = x - (RIGHT - CORNER_R);
                let dy = cy - y;
                return dx * dx + dy * dy <= CORNER_R * CORNER_R;
            }
        }
        true
    } else {
        // Taper towards the bottom point of the shield.
        let t = ((y - SHOULDER_Y) / (BOTTOM_Y - SHOULDER_Y)).clamp(0.0, 1.0);
        let half = (RIGHT - 0.5) * (1.0 - t).powf(0.82);
        (x - 0.5).abs() <= half
    }
}

fn eroded(x: f32, y: f32) -> bool {
    const D: f32 = 0.032;
    inside_shield(x - D, y)
        && inside_shield(x + D, y)
        && inside_shield(x, y - D)
        && inside_shield(x, y + D)
}

/// Outline of the letter `Z`, drawn inside the shield.
const Z: [(f32, f32); 12] = [
    (0.340, 0.300),
    (0.660, 0.300),
    (0.660, 0.396),
    (0.520, 0.594),
    (0.660, 0.594),
    (0.660, 0.690),
    (0.340, 0.690),
    (0.340, 0.594),
    (0.480, 0.396),
    (0.340, 0.396),
    // Closing point repeated for the even-odd test below.
    (0.340, 0.300),
    (0.340, 0.300),
];

fn inside_z(x: f32, y: f32) -> bool {
    // Many game/tray icons place the letter slightly above the geometric
    // centre; the offset makes it look balanced inside the shield.
    let x = x;
    let y = y + 0.012;
    let mut inside = false;
    let mut j = Z.len() - 1;
    for i in 0..Z.len() {
        let (xi, yi) = Z[i];
        let (xj, yj) = Z[j];
        if (yi > y) != (yj > y) {
            let t = (y - yi) / (yj - yi);
            if x < xi + t * (xj - xi) {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// Builds a multi-resolution `.ico` file (16, 24, 32, 48, 64, 128 and 256 px).
/// Used by `build.rs` to embed the executable icon.
#[cfg_attr(not(test), allow(dead_code))]
pub fn build_ico() -> Vec<u8> {
    const SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

    let mut images = Vec::new();
    for size in SIZES {
        let rgba = render_rgba(size);
        images.push(encode_bmp(size, &rgba));
    }

    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type: icon
    out.extend_from_slice(&(SIZES.len() as u16).to_le_bytes());

    let mut offset = 6 + SIZES.len() as u32 * 16;
    for (size, image) in SIZES.iter().zip(images.iter()) {
        out.push(if *size >= 256 { 0 } else { *size as u8 });
        out.push(if *size >= 256 { 0 } else { *size as u8 });
        out.push(0); // palette size
        out.push(0); // reserved
        out.extend_from_slice(&1u16.to_le_bytes()); // color planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        out.extend_from_slice(&(image.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += image.len() as u32;
    }

    for image in images {
        out.extend_from_slice(&image);
    }
    out
}

/// Encodes one RGBA image as a 32-bit BMP DIB (as required by the ICO format).
#[cfg_attr(not(test), allow(dead_code))]
fn encode_bmp(size: u32, rgba: &[u8]) -> Vec<u8> {
    let mask_row = ((size + 31) / 32 * 4) as usize;
    let mask_len = mask_row * size as usize;
    let xor_len = (size * size * 4) as usize;
    let mut out = Vec::with_capacity(40 + xor_len + mask_len);

    out.extend_from_slice(&40u32.to_le_bytes()); // header size
    out.extend_from_slice(&(size as i32).to_le_bytes()); // width
    out.extend_from_slice(&((size as i32) * 2).to_le_bytes()); // height (XOR + AND)
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bit count
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&(xor_len as u32).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes()); // x pixels per meter
    out.extend_from_slice(&0i32.to_le_bytes()); // y pixels per meter
    out.extend_from_slice(&0u32.to_le_bytes()); // colors used
    out.extend_from_slice(&0u32.to_le_bytes()); // important colors

    // BMP rows are stored bottom-up and pixels are BGRA.
    for row in (0..size).rev() {
        for column in 0..size {
            let index = ((row * size + column) * 4) as usize;
            out.push(rgba[index + 2]);
            out.push(rgba[index + 1]);
            out.push(rgba[index]);
            out.push(rgba[index + 3]);
        }
    }

    // AND mask (all zero: transparency comes from the alpha channel).
    out.resize(out.len() + mask_len, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_opaque_centre_and_transparent_corners() {
        let size = 32;
        let rgba = render_rgba(size);
        assert_eq!(rgba.len(), (size * size * 4) as usize);

        let alpha_at = |x: u32, y: u32| rgba[((y * size + x) * 4 + 3) as usize];
        assert_eq!(alpha_at(0, 0), 0, "corner should be transparent");
        assert_eq!(alpha_at(size / 2, size / 2), 255, "centre should be opaque");
    }

    #[test]
    fn builds_valid_ico_header() {
        let ico = build_ico();
        assert_eq!(&ico[0..4], &[0, 0, 1, 0]);
        let count = u16::from_le_bytes([ico[4], ico[5]]);
        assert_eq!(count, 7);
        assert!(ico.len() > 6 + 7 * 16);
    }
}
