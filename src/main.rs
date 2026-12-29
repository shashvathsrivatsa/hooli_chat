use hooli_chat::*;

// ——— Main ———————————————————————————————————————————————————————————————————————————————————————————————————————————

#[tokio::main]
async fn main() {
    println!("Client started");
    let socket = UdpSocket::bind("0.0.0.0:6767").await.unwrap();

    // let peer: SocketAddrV4 = "192.168.0.182:6767".parse().unwrap();
    let (peer, socket) = connect_public(socket).await;

    let writer = Arc::new(socket);
    let reader = writer.clone();
    let (tx_camera, mut rx_camera) = tokio::sync::mpsc::channel::<CameraMsgType>(16);
    let (tx_render, rx_render) = std::sync::mpsc::channel::<Vec<u8>>();

    enum CameraMsgType {
        Init(Resolution),
        Frame(Buffer)
    }

    let mut buf = [0u8; 1450];

    let read_buf = async move |buf: &mut [u8]| {
        loop {
            let (read, addr) = reader.recv_from(buf).await.unwrap();
            if read == 1450 && addr == SocketAddr::V4(peer) { return; }
        }
    };

    // —— Blocking camera loop ———————————————————————————————————————————————————————————
    let blocking_camera_loop = move || {
        let index = CameraIndex::Index(0);
        let requested = RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestResolution);
        let mut camera = Camera::new(index, requested).unwrap();
        camera.open_stream().unwrap();

        let frame = camera.frame().unwrap();
        let resolution = frame.resolution();
        tx_camera.blocking_send(CameraMsgType::Init(resolution)).unwrap();

        loop {
            let frame = camera.frame().unwrap();
            tx_camera.blocking_send(CameraMsgType::Frame(frame)).unwrap();
            println!("Frame processed from camera");
        }
    };

    // —— Async send loop ————————————————————————————————————————————————————————————————
    let async_send_loop = async move {

        // Wait for camera initialization
        let resolution = loop {
            match rx_camera.recv().await {
                Some(CameraMsgType::Init(resolution)) => break resolution,
                _ => {}
            }
        };

        // Stream frames
        while let Some(camera_msg) = rx_camera.recv().await {
            let CameraMsgType::Frame(frame) = camera_msg else { continue; };
            let timestamp: u128 = frame.capture_timestamp().unwrap().as_millis();
            let pixels = frame.decode_image::<RgbFormat>().unwrap().into_raw();
            let compressed = simple_compress(resolution, &pixels);

            for (i, chunk) in compressed.chunks(1430).enumerate() {
                let mut msg = [0u8; 1450];
                msg[0..8].copy_from_slice(&(timestamp as u64).to_be_bytes());            // Timestamp
                msg[8..12].copy_from_slice(&(compressed.len() as u32).to_be_bytes());    // Frame len
                msg[12..16].copy_from_slice(&(i as u32 * 1430).to_be_bytes());           // Offset 
                msg[16..20].copy_from_slice(&(chunk.len() as u32).to_be_bytes());        // Len
                msg[20..(20 + chunk.len())].copy_from_slice(chunk);                      // Payload - frame bytes
                writer.send_to(&msg, peer).await.unwrap();
            }

            println!("Frame sent");
        }
    };


    // —— Async recv loop ————————————————————————————————————————————————————————————————
    let async_recv_loop = async move {
        let mut frame_timestamp = 0;
        let mut frame_len = usize::MAX;
        let mut frame_buf: Vec<u8> = vec![];
        let mut frame_filled = 0;

        //----------TEMP----------//
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("out.csv")
            .unwrap();

        writeln!(file, "time,received").unwrap();

        let time = || -> u128 {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        };
        //------------------------//

        // Process frames
        loop {

            // Reconstruct one frame
            while frame_filled < frame_len {
                read_buf(&mut buf).await;
                let timestamp = u64::from_be_bytes(buf[0..8].try_into().unwrap());
                let offset = u32::from_be_bytes(buf[12..16].try_into().unwrap()) as usize;
                let len = u32::from_be_bytes(buf[16..20].try_into().unwrap()) as usize;

                writeln!(file, "{},{}", time(), timestamp).unwrap();

                // Newer frame - drop old buffer & update
                if timestamp > frame_timestamp {
                    frame_timestamp = timestamp;
                    frame_len = usize::MAX; frame_buf.fill(0); frame_filled = 0;
                    println!("Frame dropped");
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

    // —— Blocking render loop ———————————————————————————————————————————————————————————
    let blocking_render_loop = move || {
        loop {
            let frame = rx_render.recv().unwrap();

            //----------TEMP----------//
            std::fs::remove_dir("frames").unwrap();
            std::fs::create_dir("frames").unwrap();

            let time = || -> u128 {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis()
            };
            //------------------------//

            std::fs::write(format!("capture-{}.jpg", time()), frame).unwrap();
            println!("Frame saved to disk");
        }
    };

    // —— Start ——————————————————————————————————————————————————————————————————————————
    let a = || {
        std::thread::spawn(blocking_camera_loop);
        tokio::spawn(async_send_loop);
    };

    let b = || {
        tokio::spawn(async_recv_loop);
        std::thread::spawn(blocking_render_loop);
    };

    a();
    tokio::signal::ctrl_c().await.unwrap();
}

