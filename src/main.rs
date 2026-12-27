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

    let socket = tokio::spawn(async move {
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

    // Connect peers

}

