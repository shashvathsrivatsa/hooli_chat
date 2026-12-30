use crate::*;
use turbojpeg::{ Image, PixelFormat, Subsamp };

// ——— Simple Compression —————————————————————————————————————————————————————————————————————————————————————————————

pub struct SimpleCompressor {
    pub quality: i32,
    compressor: turbojpeg::Compressor
}

impl SimpleCompressor {
    pub fn new(quality: i32) -> Self {
        let mut compressor = turbojpeg::Compressor::new().unwrap();
        compressor.set_quality(quality).unwrap();
        compressor.set_subsamp(Subsamp::Sub2x2).unwrap();

        Self { quality, compressor }
    }

    pub fn update_quality(&mut self, quality_change: i32) {
        self.quality += quality_change;
        self.compressor.set_quality(self.quality).unwrap();
    }

    pub fn compress(&mut self, frame: &Buffer) -> Vec<u8> {
        let pixels = frame.decode_image::<RgbFormat>().unwrap().into_raw();
        let resolution = frame.resolution();

        let image = Image {
            pixels: pixels.as_slice(),
            width: resolution.width_x as usize,
            pitch: resolution.width_x as usize * 3,
            height: resolution.height_y as usize,
            format: PixelFormat::RGB,
        };

        self.compressor.compress_to_vec(image).unwrap()
    }
}
