use std::{
    net::{ Ipv4Addr, SocketAddr, SocketAddrV4 },
    time::Duration,
};

use tokio::net::UdpSocket;

use anyhow::{ anyhow, Error };
use rand::random;


// ——— Client —————————————————————————————————————————————————————————————————————————————————————————————————————————

#[tokio::main]
async fn main() {
    println!("Hello from the client");
    let server: SocketAddr = "127.0.0.1:6767".parse().unwrap();

    // Send IP to matchmaking server
    ping_server(server).await;

    // Wait to receive peer
    loop {
        tokio::select! {
            // result = socket.recv_from(&mut buf) => {
            //     let (_, src) = result.unwrap();
            //     if src != server { continue; }

            //     let ip = Ipv4Addr::from(<[u8; 4]>::try_from(&buf[0..4]).unwrap());
            //     let port = u16::from_be_bytes(buf[4..6].try_into().unwrap());
            //     let addr = SocketAddrV4::new(ip, port);
            //     println!("{}", addr);
            //     break;
            // }
            _ = tokio::time::sleep(Duration::from_secs(15)) => {
                ping_server(server).await;
            }
        }
    }

    // Send & receive video frames to peer

    // Handle other guy drops - send something to server to reset
}

async fn ping_server(server: SocketAddr) {

}

async fn await_peer(server: SocketAddr) {

}

