//! Image helpers: Windows DIB (`CF_DIB`) to RGBA and back, PNG encoding,
//! thumbnails and content hashes. Pure Rust, tested on any OS.

use sha2::{Digest, Sha256};

use crate::entry::ImageData;

/// Longest side of a list thumbnail, in pixels.
pub const THUMB_MAX: u32 = 120;
/// Images with more pixels are not recorded (about 8K × 5K).
pub const MAX_PIXELS: u64 = 40_000_000;

const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;
const BI_ALPHABITFIELDS: u32 = 6;

/// An image as straight RGBA, 8 bits per channel, top row first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
fn i32_at(b: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Extracts the 8-bit channel selected by `mask` from a pixel value.
fn channel(value: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let bits = (mask >> shift).count_ones();
    let v = (value & mask) >> shift;
    if bits >= 8 {
        (v >> (bits - 8)) as u8
    } else {
        // scale up, e.g. 5-bit 31 -> 255
        ((v * 255) / ((1 << bits) - 1)) as u8
    }
}

/// Parses a packed DIB (`CF_DIB` / `CF_DIBV5`: BITMAPINFOHEADER or a later
/// header, then optional masks/colour table, then pixels). Supports 16, 24
/// and 32 bits per pixel, `BI_RGB` and `BI_BITFIELDS`.
pub fn dib_to_rgba(dib: &[u8]) -> Result<Rgba, String> {
    let header_size = u32_at(dib, 0).ok_or("DIB zu kurz")? as usize;
    if header_size < 40 || dib.len() < header_size {
        return Err("Unbekannter DIB-Header".into());
    }
    let width = i32_at(dib, 4).ok_or("DIB zu kurz")?;
    let raw_height = i32_at(dib, 8).ok_or("DIB zu kurz")?;
    let bit_count = u16_at(dib, 14).ok_or("DIB zu kurz")?;
    let compression = u32_at(dib, 16).ok_or("DIB zu kurz")?;
    let clr_used = u32_at(dib, 32).ok_or("DIB zu kurz")? as usize;
    if width <= 0 || raw_height == 0 {
        return Err("Leeres Bild".into());
    }
    let top_down = raw_height < 0;
    let width = width as u32;
    let height = raw_height.unsigned_abs();
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err("Bild ist zu groß".into());
    }

    let bitfields = matches!(compression, BI_BITFIELDS | BI_ALPHABITFIELDS);
    if !(compression == BI_RGB || bitfields) {
        return Err("Komprimierte Bitmaps werden nicht unterstützt".into());
    }
    let (mut r_mask, mut g_mask, mut b_mask, mut a_mask) = match bit_count {
        32 => (0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0),
        24 => (0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0),
        16 => (0x7C00, 0x03E0, 0x001F, 0),
        _ => return Err(format!("{bit_count}-Bit-Bitmaps werden nicht unterstützt")),
    };
    let mut offset = header_size;
    if bitfields {
        if header_size >= 52 {
            r_mask = u32_at(dib, 40).unwrap_or(r_mask);
            g_mask = u32_at(dib, 44).unwrap_or(g_mask);
            b_mask = u32_at(dib, 48).unwrap_or(b_mask);
            if header_size >= 56 {
                a_mask = u32_at(dib, 52).unwrap_or(0);
            }
        } else {
            r_mask = u32_at(dib, offset).ok_or("Masken fehlen")?;
            g_mask = u32_at(dib, offset + 4).ok_or("Masken fehlen")?;
            b_mask = u32_at(dib, offset + 8).ok_or("Masken fehlen")?;
            offset += 12;
            if compression == BI_ALPHABITFIELDS {
                a_mask = u32_at(dib, offset).ok_or("Masken fehlen")?;
                offset += 4;
            }
        }
    } else if bit_count == 32 {
        a_mask = 0xFF00_0000;
    }
    offset += clr_used * 4;

    let bytes_pp = usize::from(bit_count / 8);
    let stride = (width as usize * bytes_pp).div_ceil(4) * 4;
    let needed = stride * height as usize;
    let data = dib
        .get(offset..offset + needed)
        .ok_or("Bilddaten unvollständig")?;

    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let mut any_alpha = false;
    for y in 0..height as usize {
        let src_row = if top_down { y } else { height as usize - 1 - y };
        let row = &data[src_row * stride..src_row * stride + width as usize * bytes_pp];
        for x in 0..width as usize {
            let p = &row[x * bytes_pp..x * bytes_pp + bytes_pp];
            let value = match bytes_pp {
                4 => u32::from_le_bytes([p[0], p[1], p[2], p[3]]),
                3 => u32::from_le_bytes([p[0], p[1], p[2], 0]),
                _ => u32::from(u16::from_le_bytes([p[0], p[1]])),
            };
            let o = (y * width as usize + x) * 4;
            pixels[o] = channel(value, r_mask);
            pixels[o + 1] = channel(value, g_mask);
            pixels[o + 2] = channel(value, b_mask);
            let a = if a_mask == 0 { 255 } else { channel(value, a_mask) };
            any_alpha |= a != 0;
            pixels[o + 3] = a;
        }
    }
    // Many apps leave the alpha byte of 32-bit BI_RGB at 0: then the image
    // is opaque, not invisible.
    if !any_alpha {
        for a in pixels.iter_mut().skip(3).step_by(4) {
            *a = 255;
        }
    }
    Ok(Rgba {
        width,
        height,
        pixels,
    })
}

/// Builds a packed 32-bit bottom-up DIB (`CF_DIB`) from RGBA.
pub fn rgba_to_dib(img: &Rgba) -> Vec<u8> {
    let (w, h) = (img.width as usize, img.height as usize);
    let mut out = Vec::with_capacity(40 + w * h * 4);
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(img.width as i32).to_le_bytes());
    out.extend_from_slice(&(img.height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bits
    out.extend_from_slice(&BI_RGB.to_le_bytes());
    out.extend_from_slice(&((w * h * 4) as u32).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes()); // 72 dpi
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..h).rev() {
        for x in 0..w {
            let o = (y * w + x) * 4;
            let p = &img.pixels[o..o + 4];
            out.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
    }
    out
}

pub fn encode_png(img: &Rgba) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, img.width, img.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&img.pixels).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

pub fn decode_png(bytes: &[u8]) -> Result<Rgba, String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or("PNG zu groß")?];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width, info.height);
    let data = &buf[..info.buffer_size()];
    let pixels = match info.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => data
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err("Palettenbild nach EXPAND unerwartet".into()),
    };
    Ok(Rgba {
        width: w,
        height: h,
        pixels,
    })
}

/// Box-filter downscale so the longest side is at most `max`.
pub fn thumbnail(img: &Rgba, max: u32) -> Rgba {
    let scale = (img.width.max(img.height) as f64 / f64::from(max)).max(1.0);
    let tw = ((f64::from(img.width) / scale).round() as u32).max(1);
    let th = ((f64::from(img.height) / scale).round() as u32).max(1);
    if tw == img.width && th == img.height {
        return img.clone();
    }
    let mut pixels = vec![0u8; (tw * th * 4) as usize];
    for ty in 0..th {
        let y0 = (u64::from(ty) * u64::from(img.height) / u64::from(th)) as u32;
        let y1 = ((u64::from(ty + 1) * u64::from(img.height) / u64::from(th)) as u32).max(y0 + 1);
        for tx in 0..tw {
            let x0 = (u64::from(tx) * u64::from(img.width) / u64::from(tw)) as u32;
            let x1 = ((u64::from(tx + 1) * u64::from(img.width) / u64::from(tw)) as u32).max(x0 + 1);
            let mut sum = [0u64; 4];
            let mut n = 0u64;
            for y in y0..y1.min(img.height) {
                for x in x0..x1.min(img.width) {
                    let o = ((y * img.width + x) * 4) as usize;
                    for (acc, &v) in sum.iter_mut().zip(&img.pixels[o..o + 4]) {
                        *acc += u64::from(v);
                    }
                    n += 1;
                }
            }
            let o = ((ty * tw + tx) * 4) as usize;
            for (dst, acc) in pixels[o..o + 4].iter_mut().zip(sum) {
                *dst = (acc / n.max(1)) as u8;
            }
        }
    }
    Rgba {
        width: tw,
        height: th,
        pixels,
    }
}

/// Hex SHA-256 of size and pixels.
pub fn pixel_hash(img: &Rgba) -> String {
    let mut h = Sha256::new();
    h.update(img.width.to_le_bytes());
    h.update(img.height.to_le_bytes());
    h.update(&img.pixels);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Everything the history needs for an image: PNG, thumbnail and hash.
pub fn image_data(img: &Rgba) -> Result<ImageData, String> {
    Ok(ImageData {
        width: img.width,
        height: img.height,
        png: Some(encode_png(img)?),
        thumb_png: encode_png(&thumbnail(img, THUMB_MAX))?,
        hash: pixel_hash(img),
    })
}

/// `CF_HDROP` payload (DROPFILES header + double-NUL terminated UTF-16 list)
/// for putting files back on the clipboard.
pub fn build_dropfiles(paths: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&20u32.to_le_bytes()); // pFiles: offset of the list
    out.extend_from_slice(&0i32.to_le_bytes()); // pt.x
    out.extend_from_slice(&0i32.to_le_bytes()); // pt.y
    out.extend_from_slice(&0u32.to_le_bytes()); // fNC
    out.extend_from_slice(&1u32.to_le_bytes()); // fWide
    for p in paths {
        for u in p.encode_utf16() {
            out.extend_from_slice(&u.to_le_bytes());
        }
        out.extend_from_slice(&[0, 0]);
    }
    out.extend_from_slice(&[0, 0]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(w: u32, h: u32) -> Rgba {
        let mut pixels = Vec::new();
        for y in 0..h {
            for x in 0..w {
                pixels.extend_from_slice(&[(x * 40) as u8, (y * 60) as u8, 200, 255]);
            }
        }
        Rgba {
            width: w,
            height: h,
            pixels,
        }
    }

    #[test]
    fn dib_roundtrip_32bit() {
        let img = sample(3, 2);
        let dib = rgba_to_dib(&img);
        assert_eq!(dib_to_rgba(&dib).unwrap(), img);
    }

    #[test]
    fn dib_24bit_bottom_up_with_padding() {
        // 2×2, 24 bpp: rows padded to 8 bytes; bottom row first.
        let mut dib = Vec::new();
        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&2i32.to_le_bytes());
        dib.extend_from_slice(&2i32.to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&24u16.to_le_bytes());
        dib.extend_from_slice(&[0; 24]);
        // bottom row: blue, green
        dib.extend_from_slice(&[255, 0, 0, 0, 255, 0, 0, 0]);
        // top row: red, white
        dib.extend_from_slice(&[0, 0, 255, 255, 255, 255, 0, 0]);
        let img = dib_to_rgba(&dib).unwrap();
        assert_eq!((img.width, img.height), (2, 2));
        assert_eq!(&img.pixels[0..4], &[255, 0, 0, 255]); // red top-left
        assert_eq!(&img.pixels[4..8], &[255, 255, 255, 255]);
        assert_eq!(&img.pixels[8..12], &[0, 0, 255, 255]); // blue bottom-left
        assert_eq!(&img.pixels[12..16], &[0, 255, 0, 255]);
    }

    #[test]
    fn dib_32bit_zero_alpha_is_opaque_and_top_down() {
        let mut dib = Vec::new();
        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&1i32.to_le_bytes());
        dib.extend_from_slice(&(-2i32).to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&32u16.to_le_bytes());
        dib.extend_from_slice(&[0; 24]);
        dib.extend_from_slice(&[0, 0, 255, 0, 255, 0, 0, 0]); // red, blue
        let img = dib_to_rgba(&dib).unwrap();
        assert_eq!(img.pixels, vec![255, 0, 0, 255, 0, 0, 255, 255]);
    }

    #[test]
    fn dib_bitfields_565() {
        let mut dib = Vec::new();
        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&1i32.to_le_bytes());
        dib.extend_from_slice(&1i32.to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&16u16.to_le_bytes());
        dib.extend_from_slice(&BI_BITFIELDS.to_le_bytes());
        dib.extend_from_slice(&[0; 20]);
        dib.extend_from_slice(&0xF800u32.to_le_bytes());
        dib.extend_from_slice(&0x07E0u32.to_le_bytes());
        dib.extend_from_slice(&0x001Fu32.to_le_bytes());
        dib.extend_from_slice(&[0x00, 0xF8, 0, 0]); // pure red, padded
        let img = dib_to_rgba(&dib).unwrap();
        assert_eq!(img.pixels, vec![255, 0, 0, 255]);
    }

    #[test]
    fn dib_rejects_garbage() {
        assert!(dib_to_rgba(&[]).is_err());
        assert!(dib_to_rgba(&[40, 0, 0, 0]).is_err());
        let mut short = rgba_to_dib(&sample(4, 4));
        short.truncate(60);
        assert!(dib_to_rgba(&short).is_err());
    }

    #[test]
    fn png_roundtrip_and_thumbnail() {
        let img = sample(300, 150);
        let png = encode_png(&img).unwrap();
        assert_eq!(decode_png(&png).unwrap(), img);
        let t = thumbnail(&img, THUMB_MAX);
        assert_eq!((t.width, t.height), (120, 60));
        let small = sample(10, 5);
        assert_eq!(thumbnail(&small, THUMB_MAX), small);
    }

    #[test]
    fn hash_and_image_data() {
        let a = image_data(&sample(4, 4)).unwrap();
        let b = image_data(&sample(4, 4)).unwrap();
        let c = image_data(&sample(4, 5)).unwrap();
        assert_eq!(a.hash, b.hash);
        assert_ne!(a.hash, c.hash);
        assert_eq!(a.hash.len(), 64);
    }

    #[test]
    fn dropfiles_layout() {
        let d = build_dropfiles(&["C:\\a.txt", "D:\\ü"]);
        assert_eq!(&d[0..4], &20u32.to_le_bytes());
        assert_eq!(&d[16..20], &1u32.to_le_bytes());
        let list: Vec<u16> = d[20..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let expected: Vec<u16> = "C:\\a.txt\0D:\\ü\0\0".encode_utf16().collect();
        assert_eq!(list, expected);
    }
}
