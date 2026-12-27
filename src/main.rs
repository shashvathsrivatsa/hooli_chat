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
    let mut buf = [0u8; 2048];
    let msg: [u8; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

    for i in 1..100 {
        println!("Connection attempt {}", i);
        socket.send_to(&msg, peer).await.unwrap();

        tokio::select! {
            _ = socket.recv_from(&mut buf) => { break; }
            _ = tokio::time::sleep(Duration::from_secs(1)) => { hit_stun(&socket).await; }
        };
    }

    assert_eq!(&buf[..8], msg, "Failed to connect to peer");
    println!("Connected to peer");

    // Handshake

    ///////////////////////////////////////////////////////////////////////////////////////////////////////////////////

    let writer = Arc::new(socket);
    let reader = writer.clone();
    let (tx_camera, mut rx_camera) = tokio::sync::mpsc::channel::<Buffer>(16);
    let (tx_format, rx_format) = tokio::sync::oneshot::channel::<usize>();
    let (tx_render, rx_render) = std::sync::mpsc::channel::<Vec<u8>>();

    // Blocking camera loop
    let blocking_camera_loop = move || {
        let index = CameraIndex::Index(0);
        let requested = RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestResolution);
        let mut camera = Camera::new(index, requested).unwrap();
        camera.open_stream().unwrap();

        let formats = camera.compatible_camera_formats().unwrap();
        println!("Camera formats: {:?}", formats);

        let frame = camera.frame().unwrap();
        tx_format.send(frame.buffer().len()).unwrap();

        loop {
            let frame = camera.frame().unwrap();
            tx_camera.blocking_send(frame).unwrap();
        }
    };

    // Async send loop
    let async_send_loop = async move {
        loop {
            while let Some(frame) = rx_camera.recv().await {
                let timestamp: u128 = frame.capture_timestamp().unwrap().as_millis();
                let buffer = frame.buffer();

                for (i, chunk) in buffer.chunks(1430).enumerate() {
                    let mut msg = [0u8; 1450];
                    msg[0..16].copy_from_slice(&timestamp.to_be_bytes());    // Timestamp
                    msg[16..20].copy_from_slice(&i.to_be_bytes());           // Piece
                    msg[20..(20 + chunk.len())].copy_from_slice(chunk);      // Payload - frame bytes
                    writer.send_to(&msg, peer).await.unwrap();
                }
            }
        }
    };
    
    // Async recv loop
    let async_recv_loop = async move {
        let frame_len = rx_format.await.unwrap();    // TODO: WRONG CAMERA - USE PEER'S - NEED TO WRITE HANDSHAKE
        let mut buf_len = 0;

        loop {
            let mut timestamp_cur = 0;
            let mut frame_buf: Vec<u8> = Vec::with_capacity(frame_len);

            // per frame
            while frame_buf.len() < frame_len {
                while buf_len < 1450 {
                    let (read, _) = reader.recv_from(&mut buf[buf_len..]).await.unwrap();
                    buf_len += read;
                }

                // drop old frame
                let timestamp = u128::from_be_bytes(buf[0..16].try_into().unwrap());

                if timestamp > timestamp_cur {
                    timestamp_cur = timestamp;
                    frame_buf.clear();
                }

                // fill in frame
                let piece = u32::from_be_bytes(buf[16..20].try_into().unwrap());
                let start_idx = piece as usize * 1430;
                let end_idx = (start_idx + 1430).min(frame_len);
                frame_buf[start_idx..end_idx].copy_from_slice(&buf[20..(end_idx - start_idx)]);

                // clear buffer
                (0..1450).for_each(|i| buf[i] = 0);
                (1450..buf_len).for_each(|i| buf[i - 1450] = buf[i]);
                buf_len -= 1450;
            }

            // send to render channel
            tx_render.send(frame_buf).unwrap();
        }
    };

    // Blocking render loop
    let blocking_render_loop = move || {
        let frame_buf = rx_render.recv().unwrap();
    };

    // Start
    std::thread::spawn(blocking_camera_loop);
    tokio::spawn(async_send_loop);
    // tokio::spawn(async_recv_loop);
    // std::thread::spawn(blocking_render_loop);
    tokio::signal::ctrl_c().await.unwrap();
}

