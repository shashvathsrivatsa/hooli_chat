use client::*;

// ——— Client —————————————————————————————————————————————————————————————————————————————————————————————————————————

#[tokio::main]
async fn main() {
    println!("Hello from the client");
    let socket = UdpSocket::bind("0.0.0.0:0").await.unwrap();

    // Hit STUN server
    let self_ip = hit_stun(&socket).await.unwrap();
    println!("{:?}", self_ip);

    // Send IP to matchmaking server
    let middle_server: SocketAddr = "127.0.0.1:6767".parse().unwrap();

    let mut req = [0u8; 6];
    req[0..4].copy_from_slice(&self_ip.ip().octets());
    req[4..6].copy_from_slice(&self_ip.port().to_be_bytes());
    socket.send_to(&req, middle_server).await.unwrap();

    // Wait to receive peer
    let mut buf = [0u8; 65_536];

    loop {
        tokio::select! {
            result = socket.recv_from(&mut buf) => {
                let (_, src) = result.unwrap();
                if src != middle_server { continue; }

                let ip = Ipv4Addr::from(<[u8; 4]>::try_from(&buf[0..4]).unwrap());
                let port = u16::from_be_bytes(buf[4..6].try_into().unwrap());
                let addr = SocketAddrV4::new(ip, port);
                println!("{}", addr);
                break;
            }
            _ = tokio::time::sleep(Duration::from_secs(15)) => {
                hit_and_forget(&socket).await;
            }
        }
    }

    // Send & receive video frames to peer

    // Handle other guy drops - send something to server to reset
}

