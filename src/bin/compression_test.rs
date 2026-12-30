use hooli_chat::*;

// ——— Compression Test ———————————————————————————————————————————————————————————————————————————————————————————————

fn main() {
    let index = CameraIndex::Index(0);
    let requested = RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestResolution);
    let mut camera = Camera::new(index, requested).unwrap();
    camera.open_stream().unwrap();

    for _ in 0..100 { camera.frame().unwrap(); }

    let frame = camera.frame().unwrap();
    let compressed = simple_compress(&frame);
    std::fs::write("test.jpeg", &compressed).unwrap();
}

