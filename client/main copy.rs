use nokhwa::{
    Camera,
    pixel_format::RgbFormat,
    utils::{ CameraIndex, RequestedFormat, RequestedFormatType }
};

fn main() {
    let index = CameraIndex::Index(0);
    let requested = RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestFrameRate);
    let mut camera = Camera::new(index, requested).unwrap();
    camera.open_stream().unwrap();

    let frame = camera.frame().unwrap();
    println!("{:#?}", frame);

    let decoded = frame.decode_image::<RgbFormat>().unwrap();
    // decoded.save("capture.png").unwrap();
    // println!("Saved frame: {}x{}", decoded.width(), decoded.height());
}
