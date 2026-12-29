use crate::*;

// ——— Stun ———————————————————————————————————————————————————————————————————————————————————————————————————————————

async fn stun_addr() -> Result<std::net::SocketAddr, Error> {
    tokio::net::lookup_host("stun.l.google.com:19302")
        .await?
        .find(|a| a.is_ipv4())
        .ok_or_else(|| anyhow!("No IPv4 address for STUN server"))
}

pub async fn req_stun(socket: &UdpSocket) -> Result<SocketAddrV4, Error> {
    println!("Requesting from stun...");

    let mut req = [0u8; 20];
    req[0] = 0x00;
    req[1] = 0x01;
    req[4] = 0x21;
    req[5] = 0x12;
    req[6] = 0xA4;
    req[7] = 0x42;
    req[8..20].copy_from_slice(&random::<[u8; 12]>());
    socket.send_to(&req, stun_addr().await?).await?;

    let mut buf = [0u8; 128];
    let (len, _) = socket.recv_from(&mut buf).await?;

    let mut i = 20;
    while i + 4 <= len {
        let attr_type = u16::from_be_bytes([buf[i], buf[i + 1]]);
        let attr_len = u16::from_be_bytes([buf[i + 2], buf[i + 3]]) as usize;

        if attr_type == 0x0020 {
            let port = u16::from_be_bytes([buf[i + 6], buf[i + 7]]) ^ 0x2112;

            let ip = [
                buf[i + 8] ^ 0x21,
                buf[i + 9] ^ 0x12,
                buf[i + 10] ^ 0xA4,
                buf[i + 11] ^ 0x42,
            ];

            let addr  = SocketAddrV4::new(Ipv4Addr::from(ip), port);

            // Drain the socket
            std::thread::sleep(std::time::Duration::from_secs(1));

            return Ok(addr)
        }
        i += 4 + attr_len;
        if attr_len % 4 != 0 { i += 4 - (attr_len % 4); }
    }

    Err(anyhow!("No XOR-MAPPED-ADDRESS found"))
}

pub async fn hit_stun(socket: &UdpSocket) {
    let mut req = [0u8; 20];
    req[0] = 0x00;
    req[1] = 0x01;
    req[4] = 0x21;
    req[5] = 0x12;
    req[6] = 0xA4;
    req[7] = 0x42;
    req[8..20].copy_from_slice(&random::<[u8; 12]>());
    socket.send_to(&req, stun_addr().await.unwrap()).await.unwrap();
    println!("Hit stun (keepalive)");
}

