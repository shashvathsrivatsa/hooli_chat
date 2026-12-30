use hooli_chat::*;

// ——— Main ———————————————————————————————————————————————————————————————————————————————————————————————————————————

const INITIAL_QUALITY: i32 = 60;

#[tokio::main]
async fn main() {
    println!("Client started");
    let socket = UdpSocket::bind("0.0.0.0:6767").await.unwrap();
    let peer = connect_public(&socket).await;

    let socket_1 = Arc::new(socket);
    let socket_2 = socket_1.clone();
    let (tx_camera, mut rx_camera) = tokio::sync::mpsc::channel::<Buffer>(16);
    let (tx_render, rx_render) = std::sync::mpsc::channel::<Vec<u8>>();

    let mut buf = [0u8; 1450];
    let read_buf = async move |socket: &Arc<UdpSocket>, buf: &mut [u8]| {
        loop {
            let (read, addr) = socket.recv_from(buf).await.unwrap();
            if read == 1450 && addr == peer { return; }
        }
    };

    // —— Camera loop ————————————————————————————————————————————————————————————————————
    let blocking_camera_loop = move || {
        let index = CameraIndex::Index(0);
        let requested = RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestResolution);
        let mut camera = match Camera::new(index, requested) {
            Ok(camera) => camera,
            Err(e) => {
                let why = match e {
                    NokhwaError::OpenDeviceError(..) => "could not open camera",
                    _ => &format!("{e}")
                };
                eprintln!("\x1b[1;31mCamera loop stopped - {why}\x1b[0m");
                return;
            }
        };

        camera.open_stream().unwrap();

        loop {
            let frame = camera.frame().unwrap();
            if tx_camera.capacity() != tx_camera.max_capacity() { eprintln!("\x1b[1;31mCOMPRESSOR STILL WORKING\x1b[0m"); };
            tx_camera.blocking_send(frame).unwrap();
            println!("Frame processed from camera");
        }
    };

    // —— Streaming loop —————————————————————————————————————————————————————————————————
    let async_send_loop = async move {

        // Dynamic compression
        let quality = INITIAL_QUALITY;
        let mut compressor = SimpleCompressor::new(quality);

        // Stream frames
        while let Some(frame) = rx_camera.recv().await {
            let timestamp: u128 = frame.capture_timestamp().unwrap().as_millis();
            let compressed = compressor.compress(&frame);

            for (i, chunk) in compressed.chunks(1430).enumerate() {
                let mut msg = [0u8; 1450];
                msg[0..8].copy_from_slice(&(timestamp as u64).to_be_bytes());            // Timestamp
                msg[8..12].copy_from_slice(&(compressed.len() as u32).to_be_bytes());    // Frame len
                msg[12..16].copy_from_slice(&(i as u32 * 1430).to_be_bytes());           // Offset 
                msg[16..20].copy_from_slice(&(chunk.len() as u32).to_be_bytes());        // Len
                msg[20..(20 + chunk.len())].copy_from_slice(chunk);                      // Payload - frame bytes
                socket_1.send_to(&msg, peer).await.unwrap();
            }

            println!("Frame sent");
        }

        // Closed
        eprintln!("\x1b[1;31mStreaming loop stopped\x1b[0m");
    };


    // —— Receiving loop —————————————————————————————————————————————————————————————————
    let async_recv_loop = async move {
        let mut frame_timestamp = 0;
        let mut frame_len = usize::MAX;
        let mut frame_buf: Vec<u8> = vec![];
        let mut frame_filled = 0;

        let _ = std::fs::remove_file("out.csv");
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("out.csv")
            .unwrap();

        writeln!(file, "time,received,delay").unwrap();

        let time = || -> u64 {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as u64
        };

        // Process frames
        loop {

            // Reconstruct one frame
            while frame_filled < frame_len {
                read_buf(&socket_2, &mut buf).await;
                let timestamp = u64::from_be_bytes(buf[0..8].try_into().unwrap());
                let offset = u32::from_be_bytes(buf[12..16].try_into().unwrap()) as usize;
                let len = u32::from_be_bytes(buf[16..20].try_into().unwrap()) as usize;

                let t = time();
                writeln!(file, "{},{},{}", t, timestamp, t - timestamp).unwrap();

                // Older frame - near impossible but log if does
                if timestamp < frame_timestamp { eprintln!("\x1b[1;33mFrame dropped\x1b[0m"); continue; }

                // Newer frame - drop old frame
                if timestamp > frame_timestamp {
                    if frame_filled != 0 { eprintln!("\x1b[1;31mFrame dropped\x1b[0m"); }
                    frame_timestamp = timestamp;
                    frame_len = usize::MAX; frame_buf.fill(0); frame_filled = 0;
                }

                // Initialize frame buffer
                if frame_len == usize::MAX {
                    frame_len = u32::from_be_bytes(buf[8..12].try_into().unwrap()) as usize;
                    frame_buf.resize(frame_len, 0);
                }

                // Fill in frame
                frame_buf[offset..(offset + len)].copy_from_slice(&buf[20..(20 + len)]);
                frame_filled += len;
            }

            // Send to render channel
            tx_render.send(frame_buf.clone()).unwrap();
            frame_len = usize::MAX; frame_buf.fill(0); frame_filled = 0;
            println!("Frame received");
        }
    };

    // —— Render loop ————————————————————————————————————————————————————————————————————
    let blocking_render_loop = move || {
        let _ = std::fs::remove_dir_all("frames");
        std::fs::create_dir_all("frames").unwrap();

        let time = || -> u128 {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        };

        loop {
            let frame = rx_render.recv().unwrap();
            std::fs::write(format!("frames/frame-{}.jpg", time()), frame).unwrap();
            println!("Frame saved to disk");
        }
    };

    // —— Start ——————————————————————————————————————————————————————————————————————————
    std::thread::spawn(blocking_camera_loop);
    tokio::spawn(async_send_loop);
    tokio::spawn(async_recv_loop);
    std::thread::spawn(blocking_render_loop);
    tokio::signal::ctrl_c().await.unwrap();
}

