use crate::*;

// ——— Simple Compression —————————————————————————————————————————————————————————————————————————————————————————————

pub fn simple_compress(frame: &Buffer, quality: f32) -> Vec<u8> {
    let pixels = frame.decode_image::<RgbFormat>().unwrap().into_raw();
    let resolution = frame.resolution();

    let mut comp = mozjpeg::Compress::new(mozjpeg::ColorSpace::JCS_RGB);
    comp.set_size(resolution.width_x as usize, resolution.height_y as usize);
    comp.set_quality(quality);

    let mut comp = comp.start_compress(Vec::new()).unwrap();
    comp.write_scanlines(&pixels[..]).unwrap();
    comp.finish().unwrap()
}

