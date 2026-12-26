mod stun;
use stun::*;

use std::{
    net::{ Ipv4Addr, SocketAddrV4 },
    time::Duration,
};

use tokio::net::UdpSocket;
use tokio_util::sync::CancellationToken;

use anyhow::{ anyhow, Error };
use rand::random;

// ——— Client —————————————————————————————————————————————————————————————————————————————————————————————————————————

#[tokio::main]
async fn main() {
    println!("Hello from the client");
    let socket = UdpSocket::bind("0.0.0.0:0").await.unwrap();

    // Hit STUN server
    let udp_ip = req_stun(&socket).await.unwrap();
    println!("UDP IP: {:?}", udp_ip);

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
    let server_ip = "127.0.0.1:6767";

    let res = reqwest::Client::new()
        .post(format!("http://{}/connect", server_ip))
        .json(&serde_json::json!({ "udp-ip": udp_ip }))
        .send()
        .await.unwrap();

    keepalive_token.cancel();

    // Connect peers
}

