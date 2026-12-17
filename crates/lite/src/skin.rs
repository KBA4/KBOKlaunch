use eframe::egui::ColorImage;

pub const DEFAULT_SKIN: &[u8] = include_bytes!("../assets/steve.png");

/// Вид спереди из PNG-скина (64x64 или старый 64x32): 16x32 пикселя, слои головы и тела наложены.
pub fn front_preview(bytes: &[u8]) -> Option<ColorImage> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    if w != 64 || (h != 64 && h != 32) { return None; }
    let legacy = h == 32;
    let mut out = vec![0u8; 16 * 32 * 4];
    let mut blit = |sx: u32, sy: u32, sw: u32, sh: u32, dx: u32, dy: u32, flip: bool| {
        for y in 0..sh {
            for x in 0..sw {
                let src_x = if flip { sx + sw - 1 - x } else { sx + x };
                let px = img.get_pixel(src_x, sy + y).0;
                if px[3] < 128 { continue; }
                let i = (((dy + y) * 16 + dx + x) * 4) as usize;
                out[i..i + 3].copy_from_slice(&px[..3]);
                out[i + 3] = 255;
            }
        }
    };
    blit(8, 8, 8, 8, 4, 0, false);          // голова
    blit(20, 20, 8, 12, 4, 8, false);       // тело
    blit(44, 20, 4, 12, 0, 8, false);       // правая рука
    blit(4, 20, 4, 12, 4, 20, false);       // правая нога
    if legacy {
        blit(44, 20, 4, 12, 12, 8, true);
        blit(4, 20, 4, 12, 8, 20, true);
    } else {
        blit(36, 52, 4, 12, 12, 8, false);  // левая рука
        blit(20, 52, 4, 12, 8, 20, false);  // левая нога
        blit(20, 36, 8, 12, 4, 8, false);   // куртка
        blit(44, 36, 4, 12, 0, 8, false);
        blit(52, 52, 4, 12, 12, 8, false);
        blit(4, 36, 4, 12, 4, 20, false);   // штаны
        blit(4, 52, 4, 12, 8, 20, false);
    }
    blit(40, 8, 8, 8, 4, 0, false);         // шапка/волосы
    Some(ColorImage::from_rgba_unmultiplied([16, 32], &out))
}

/// Голова 8x8 (с наложенным слоем) для аватара в боковой панели.
pub fn head(bytes: &[u8]) -> Option<ColorImage> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    if img.width() != 64 || img.height() < 32 { return None; }
    let mut out = vec![0u8; 8 * 8 * 4];
    for (sx, sy) in [(8u32, 8u32), (40, 8)] {
        for y in 0..8 { for x in 0..8 {
            let p = img.get_pixel(sx + x, sy + y).0;
            if p[3] < 128 { continue; }
            let i = ((y * 8 + x) * 4) as usize;
            out[i..i + 3].copy_from_slice(&p[..3]); out[i + 3] = 255;
        } }
    }
    Some(ColorImage::from_rgba_unmultiplied([8, 8], &out))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_skin_renders() {
        let img = front_preview(DEFAULT_SKIN).expect("steve.png должен быть 64x64");
        assert_eq!(img.size, [16, 32]);
        assert!(img.pixels.iter().filter(|p| p.a() > 0).count() > 300);
    }
    #[test]
    fn rejects_wrong_size() { assert!(front_preview(include_bytes!("../assets/icons/gear.png")).is_none()); }
}
