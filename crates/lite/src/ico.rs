//! PNG → ICO (внутри ICO лежит PNG 128x128): иконки для ярлыков Windows.
use image::{imageops::FilterType, ImageFormat};
use std::io::Cursor;

pub fn png_to_ico(png: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(png).ok()?.resize_exact(128, 128, FilterType::Lanczos3);
    let mut data = Cursor::new(Vec::new());
    img.write_to(&mut data, ImageFormat::Png).ok()?;
    let data = data.into_inner();
    let mut ico = Vec::with_capacity(22 + data.len());
    ico.extend_from_slice(&[0, 0, 1, 0, 1, 0]);            // ICONDIR: reserved, type=1, count=1
    ico.extend_from_slice(&[128, 128, 0, 0, 1, 0, 32, 0]); // 128x128, palette 0, planes 1, bpp 32
    ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(&data);
    Some(ico)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn builds_valid_ico_header() {
        let ico = png_to_ico(crate::blocks::find("grass").unwrap()).unwrap();
        assert_eq!(&ico[..6], &[0, 0, 1, 0, 1, 0]);
        let size = u32::from_le_bytes(ico[14..18].try_into().unwrap()) as usize;
        assert_eq!(ico.len(), 22 + size);
        assert_eq!(&ico[22..26], &[0x89, b'P', b'N', b'G']);
    }
}
