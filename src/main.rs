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

    let writer = Arc::new(socket);
    let reader = writer.clone();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Buffer>(16);

    // Blocking camera loop
    std::thread::spawn(move || {
        let index = CameraIndex::Index(0);
        let requested = RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestFrameRate);
        let mut camera = Camera::new(index, requested).unwrap();
        camera.open_stream().unwrap();

        loop {
            let frame = camera.frame().unwrap();
            tx.blocking_send(frame).unwrap();
        }
    });

    // Async send loop
    tokio::spawn(async move {
        loop {
            while let Some(frame) = rx.recv().await {
                writer.send_to(frame.buffer(), peer).await.unwrap();
            }
        }
    });
    
    // Async recv loop
    tokio::spawn(async move {
        loop {
            let (_, _) = reader.recv_from(&mut buf).await.unwrap();
        }
    });

    // Keep running
    tokio::signal::ctrl_c().await.unwrap();
}

