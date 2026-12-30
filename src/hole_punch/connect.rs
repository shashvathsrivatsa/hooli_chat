use crate::*;

// ——— Hole Punch —————————————————————————————————————————————————————————————————————————————————————————————————————

pub async fn connect_public(socket: &UdpSocket) -> SocketAddr {

    // Hit STUN server
    let udp_ip: SocketAddrV4 = req_stun(&socket).await.unwrap();
    println!("Self IP: {:?}", udp_ip);

    // Keep UDP socket open
    let keepalive = async move {
        loop {
            tokio::time::sleep(Duration::from_secs(15)).await;
            hit_stun(&socket).await;
        }
    };

    // Send UDP port to matchmaking server
    let matchmaker = async move {
        let server_ip = "https://hooli-chat.onrender.com";

        let res = reqwest::Client::new()
            .post(format!("{}/connect", server_ip))
            .json(&serde_json::json!({ "udpIp": udp_ip }))
            .send()
            .await.unwrap();

        let json: Value = res.json().await.unwrap();
        json["peer"].as_str().unwrap().parse::<SocketAddr>().unwrap()
    };

    // Start both
    let peer = tokio::select! {
        _ = keepalive => unreachable!(),
        peer = matchmaker => peer,
    };

    // Connect peers
    let mut buf = [0u8; 1024];
    let msg: [u8; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

    for i in 1..100 {
        println!("Connection attempt {}", i);
        socket.send_to(&msg, peer).await.unwrap();

        tokio::select! {
            Ok((_, addr)) = socket.recv_from(&mut buf) => { if addr == peer { break; } }
            _ = tokio::time::sleep(Duration::from_secs(1)) => { hit_stun(&socket).await; }
        };
    }

    println!("Connected to peer");
    peer
}

