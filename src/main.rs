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
    let (tx_render, rx_render) = std::sync::mpsc::channel::<RenderMsgType>();

    enum CameraMsgType {
        Handshake { frame_size: u32, resolution: Resolution, format: FrameFormat },
        Frame(Buffer)
    }

    enum RenderMsgType {
        Handshake(RenderType),
        Frame(Vec<u8>)
    }

    #[derive(Clone, Copy)]
    struct RenderType { width: u32, height: u32, format: FrameFormat }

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

        let formats = camera.compatible_camera_formats().unwrap();
        println!("Available camera formats: {:?}", formats);

        let frame = camera.frame().unwrap();
        let frame_size = frame.buffer().len() as u32;
        let resolution = frame.resolution();
        let format = frame.source_frame_format();
        tx_camera.blocking_send(CameraMsgType::Handshake { frame_size, resolution, format }).unwrap();

        loop {
            let frame = camera.frame().unwrap();
            tx_camera.blocking_send(CameraMsgType::Frame(frame)).unwrap();
            println!("Frame processed from camera");
        }
    };

    // —— Async send loop ————————————————————————————————————————————————————————————————
    let async_send_loop = async move {
        while let Some(camera_msg) = rx_camera.recv().await {
            match camera_msg {
                CameraMsgType::Handshake { frame_size, resolution, format } => {
                    let mut msg = [0u8; 1450];
                    msg[0] = 0;                                                        // Msg type - handshake
                    msg[1..5].copy_from_slice(&frame_size.to_be_bytes());              // Frame size
                    msg[5..9].copy_from_slice(&resolution.width_x.to_be_bytes());      // Width
                    msg[9..13].copy_from_slice(&resolution.height_y.to_be_bytes());    // Height
                    msg[13..19].copy_from_slice(&format.to_bytes());                   // Format
                    writer.send_to(&msg, peer).await.unwrap();
                    println!("Handshake sent");
                }
                CameraMsgType::Frame(frame) => {
                    let timestamp: u128 = frame.capture_timestamp().unwrap().as_millis();
                    let buffer = frame.buffer();

                    for (i, chunk) in buffer.chunks(1430).enumerate() {
                        let mut msg = [0u8; 1450];
                        msg[0] = 1;                                                     // Msg type - piece
                        msg[1..17].copy_from_slice(&timestamp.to_be_bytes());           // Timestamp
                        msg[17..20].copy_from_slice(&(i as u32).to_be_bytes()[1..]);    // Piece
                        msg[20..(20 + chunk.len())].copy_from_slice(chunk);             // Payload - frame bytes
                        writer.send_to(&msg, peer).await.unwrap();
                    }

                    println!("Frame sent");
                    std::fs::write("buffer", format!("{buffer:#?}")).unwrap();
                }
            }
        }
    };


    // —— Async recv loop ————————————————————————————————————————————————————————————————
    let async_recv_loop = async move {
        let frame_size;

        let mut timestamp_cur = 0;
        let mut frame_buf: Vec<u8>;
        let mut frame_filled = 0;

        // Until handshake received
        loop {
            read_buf(&mut buf).await;

            let msg_type = buf[0];
            if msg_type != 0 { continue; }

            frame_size = u32::from_be_bytes(buf[1..5].try_into().unwrap()) as usize;
            frame_buf = vec![0u8; frame_size];

            let width = u32::from_be_bytes(buf[5..9].try_into().unwrap());
            let height = u32::from_be_bytes(buf[9..13].try_into().unwrap());
            let format = FrameFormat::from_bytes(buf[13..19].try_into().unwrap());
            let msg = RenderMsgType::Handshake(RenderType { width, height, format });
            tx_render.send(msg).unwrap();
            println!("Handshake received");

            break;
        }

        // TEMP //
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

        // Frame by frame
        loop {

            // Reconstruct each frame
            while frame_filled < frame_size {
                read_buf(&mut buf).await;
                let timestamp = u128::from_be_bytes(buf[1..17].try_into().unwrap());
                writeln!(file, "{},{}", time(), timestamp).unwrap();

                match timestamp.cmp(&timestamp_cur) {

                    // Stale frame - drop
                    std::cmp::Ordering::Less => { continue; }

                    // Newer frame - drop old buffer & update
                    std::cmp::Ordering::Greater => {
                        if timestamp > timestamp_cur {
                            timestamp_cur = timestamp;
                            frame_buf.fill(0);
                            frame_filled = 0;
                            println!("Frame dropped");
                        }
                    }

                    // Current frame - fill in frame
                    std::cmp::Ordering::Equal => {
                        let piece = u32::from_be_bytes([0u8, buf[17], buf[18], buf[19]].try_into().unwrap());
                        let start_idx = piece as usize * 1430;
                        let end_idx = (start_idx + 1430).min(frame_size);
                        frame_buf[start_idx..end_idx].copy_from_slice(&buf[20..(end_idx - start_idx + 20)]);
                        frame_filled += 1430;
                    }
                }
            }

            // Send to render channel
            tx_render.send(RenderMsgType::Frame(frame_buf.clone())).unwrap();
            std::fs::write("buffer", format!("{:#?}", frame_buf.clone())).unwrap();
            frame_buf.fill(0);
            frame_filled = 0;
            println!("Frame received");
        }
    };

    // —— Blocking render loop ———————————————————————————————————————————————————————————
    let blocking_render_loop = move || {
        let mut render_type: Option<RenderType> = None;

        loop {
            match rx_render.recv().unwrap() {
                RenderMsgType::Handshake(render_type_new) => { render_type = Some(render_type_new); }
                RenderMsgType::Frame(frame_buf) => {
                    let Some(render_type) = render_type else { continue; };

                    let resolution = Resolution::new(render_type.width, render_type.height);
                    let frame = Buffer::new(resolution, &frame_buf, render_type.format);

                    let decoded = frame.decode_image::<RgbFormat>().unwrap();
                    decoded.save("capture.png").unwrap();
                    println!("Frame saved to disk");
                }
            }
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

