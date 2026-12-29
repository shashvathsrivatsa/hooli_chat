use crate::*;

// ——— Simple Compression —————————————————————————————————————————————————————————————————————————————————————————————

pub fn simple_compress(resolution: Resolution, pixels: &[u8]) -> Vec<u8> {
    let mut comp = mozjpeg::Compress::new(mozjpeg::ColorSpace::JCS_RGB);
    comp.set_size(resolution.width_x as usize, resolution.height_y as usize);
    comp.set_quality(80.0);

    let mut comp = comp.start_compress(Vec::new()).unwrap();
    comp.write_scanlines(&pixels[..]).unwrap();
    comp.finish().unwrap()
}

