use hooli_chat::*;

// ——— Main ———————————————————————————————————————————————————————————————————————————————————————————————————————————

#[tokio::main]
async fn main() {
    println!("Client started");
    let socket = UdpSocket::bind("0.0.0.0:0").await.unwrap();

    // Hit STUN server
    let udp_ip: SocketAddrV4 = req_stun(&socket).await.unwrap();
    println!("Self IP: {:?}", udp_ip);

    // Keep UDP socket open
    let keepalive_token = CancellationToken::new();
    let keepalive_token_clone = keepalive_token.clone();

    let keepalive = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = keepalive_token_clone.cancelled() => { break; }
                _ = tokio::time::sleep(Duration::from_secs(15)) => { hit_stun(&socket).await; }
            };
        }

        socket
    });

    // Send UDP port to matchmaking server
    let server_ip = "https://hooli-chat.onrender.com";

    let res = reqwest::Client::new()
        .post(format!("{}/connect", server_ip))
        .json(&serde_json::json!({ "udpIp": udp_ip }))
        .send()
        .await.unwrap();

    let json: Value = res.json().await.unwrap();
    let peer: SocketAddrV4 = json["peer"].as_str().unwrap().parse().unwrap();
    println!("Peer IP: {}", peer);

    keepalive_token.cancel();
    let socket = keepalive.await.unwrap();

    // Connect peers
    let mut buf = [0u8; 1024];
    let msg: [u8; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

    for i in 1..100 {
        println!("Connection attempt {}", i);
        socket.send_to(&msg, peer).await.unwrap();

        tokio::select! {
            _ = socket.recv_from(&mut buf) => { break; }
            _ = tokio::time::sleep(Duration::from_secs(1)) => { hit_stun(&socket).await; }
        };
    }

    // assert_eq!(&buf[..8], msg, "Failed to connect to peer");
    println!("Connected to peer");

    ///////////////////////////////////////////////////////////////////////////////////////////////////////////////////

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
    struct RenderType {
        width: u32,
        height: u32,
        format: FrameFormat
    }

    let mut buf = [0u8; 16_384];

    let read_buf = async move |buf: &mut [u8], buf_len: &mut usize, desired_bytes: usize| {
        while *buf_len < desired_bytes {
            let (read, _) = reader.recv_from(&mut buf[*buf_len..]).await.unwrap();
            if read == 0 { continue; }
            *buf_len += read;
            println!("Bytes received: {read}");
        }
    };

    let clear_buf = |buf: &mut [u8], buf_len: &mut usize, bytes_used: usize| {
        (0..bytes_used).for_each(|i| buf[i] = 0);
        (bytes_used..*buf_len).for_each(|i| buf[i - bytes_used] = buf[i]);
        *buf_len -= bytes_used;
    };

    // Blocking camera loop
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
            println!("Camera frame processed");
        }
    };

    // Async send loop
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

                    println!("Camera frame sent");
                }
            }
        }
    };

    // Async recv loop
    let async_recv_loop = async move {
        let mut buf_len = 0;
        let frame_size;

        let mut timestamp_cur = 0;
        let mut frame_buf: Vec<u8>;
        let mut frame_filled = 0;

        // until handshake received
        loop {
            read_buf(&mut buf, &mut buf_len, 1450).await;

            let msg_type = buf[0];
            if msg_type != 0 { continue; }

            frame_size = u32::from_be_bytes(buf[1..5].try_into().unwrap()) as usize;
            frame_buf = vec![0u8; frame_size];

            let width = u32::from_be_bytes(buf[5..9].try_into().unwrap());
            let height = u32::from_be_bytes(buf[9..13].try_into().unwrap());
            let format = FrameFormat::from_bytes(buf[13..19].try_into().unwrap());
            let msg = RenderMsgType::Handshake(RenderType { width, height, format });
            tx_render.send(msg).unwrap();
            println!("Handshake processed");

            clear_buf(&mut buf, &mut buf_len, 1450);
            break;
        }

        // frame by frame
        loop {

            // reconstruct each frame
            while frame_filled < frame_size {
                read_buf(&mut buf, &mut buf_len, 1450).await;

                // drop old frame
                let timestamp = u128::from_be_bytes(buf[1..17].try_into().unwrap());
                if timestamp > timestamp_cur {
                    timestamp_cur = timestamp;
                    frame_buf.fill(0);
                }

                // fill in frame
                let piece = u32::from_be_bytes([&[0u8], &buf[17..20]].concat().try_into().unwrap());
                let start_idx = piece as usize * 1430;
                let end_idx = (start_idx + 1430).min(frame_size);
                frame_buf[start_idx..end_idx].copy_from_slice(&buf[20..(end_idx - start_idx + 20)]);
                frame_filled += 1450;

                clear_buf(&mut buf, &mut buf_len, 1450);
            }

            // send to render channel
            tx_render.send(RenderMsgType::Frame(frame_buf.clone())).unwrap();
            frame_buf.fill(0);
            println!("Frame received");
        }
    };

    // Blocking render loop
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
                    println!("Frame saved");
                }
            }
        }
    };

    // Start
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

