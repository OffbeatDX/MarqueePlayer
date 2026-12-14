//! Release icon generation (Windows `.ico` for Inno Setup, macOS `.icns` PNGs for the bundle),
//! drawn directly from `crates/app/src/tray/icon_art.rs` inside `xtask` so packaging does not
//! have to build `marquee-player` examples under `--profile dist`.

#[allow(dead_code)]
#[path = "../../../app/src/tray/icon_art.rs"]
mod icon_art;

const WINDOWS_SIZES: [u32; 10] = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256];

fn encode_png(rgba: &[u8], size: u32) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, size, size);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| format!("PNG header ({size}x{size}): {e}"))?;
    writer.write_image_data(rgba).map_err(|e| format!("PNG data ({size}x{size}): {e}"))?;
    drop(writer);
    Ok(out)
}

/// BITMAPINFOHEADER (double height), BGRA rows bottom-up, an all-zero AND mask.
fn dib(size: u32) -> Vec<u8> {
    let rgba = icon_art::rgba(size);
    let mask_row = size.div_ceil(32) * 4;
    let mut d = Vec::new();
    for v in [40u32, size, size * 2] {
        d.extend_from_slice(&v.to_le_bytes());
    }
    d.extend_from_slice(&1u16.to_le_bytes());
    d.extend_from_slice(&32u16.to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes());
    d.extend_from_slice(&(size * size * 4 + mask_row * size).to_le_bytes());
    d.extend_from_slice(&[0u8; 16]);
    for y in (0..size).rev() {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            d.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }
    d.resize(d.len() + (mask_row * size) as usize, 0);
    d
}

/// The Windows `.ico` file for Inno Setup: 32-bit DIBs below 256 px and PNG at 256 px.
pub fn windows_ico() -> Result<Vec<u8>, String> {
    let mut images = Vec::with_capacity(WINDOWS_SIZES.len());
    for s in WINDOWS_SIZES {
        let data = if s >= 256 { encode_png(&icon_art::rgba(s), s)? } else { dib(s) };
        images.push((s, data));
    }
    let mut ico = Vec::new();
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, data) in &images {
        let dim = if *size >= 256 { 0 } else { *size as u8 };
        ico.extend_from_slice(&[dim, dim, 0, 0]);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in &images {
        ico.extend_from_slice(data);
    }
    Ok(ico)
}

/// The macOS Dock tile on a transparent `size` square, at 824/1024 of it, encoded as RGBA PNG.
pub fn macos_png(size: u32) -> Result<Vec<u8>, String> {
    let inner = ((size as f32) * 824.0 / 1024.0).round() as u32;
    let off = (size - inner) / 2;
    let tile = icon_art::rgba(inner);
    let mut out = vec![0u8; (size * size * 4) as usize];
    for y in 0..inner {
        let from = (y * inner * 4) as usize;
        let to = (((y + off) * size + off) * 4) as usize;
        out[to..to + (inner * 4) as usize].copy_from_slice(&tile[from..from + (inner * 4) as usize]);
    }
    encode_png(&out, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_windows_ico_and_macos_png() {
        let ico = windows_ico().unwrap();
        assert_eq!(&ico[0..6], &[0, 0, 1, 0, WINDOWS_SIZES.len() as u8, 0]);
        let last_dir = 6 + (WINDOWS_SIZES.len() - 1) * 16;
        assert_eq!(ico[last_dir], 0, "256px entry encodes dimension as 0");
        let off = u32::from_le_bytes(ico[last_dir + 12..last_dir + 16].try_into().unwrap()) as usize;
        assert_eq!(&ico[off..off + 8], b"\x89PNG\r\n\x1a\n");

        let png = macos_png(32).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 32);
        assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 32);
    }
}
