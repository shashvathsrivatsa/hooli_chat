use client::*;

// ——— Client —————————————————————————————————————————————————————————————————————————————————————————————————————————

fn main() {
    println!("Hello from client");

    // Hit STUN server
    let ip = hit_stun().unwrap();
    println!("{:?}", ip);

    // Send IP to matchmaking server, await to receive peer (while waiting, keep port alive by hitting stun every 15 secs)

    // Send & receive video frames to peer

}

fn hit_stun() -> Result<SocketAddr, Error> {
    let socket = UdpSocket::bind("0.0.0.0:0").unwrap();

    let mut req = [0u8; 20];
    req[0] = 0x00;
    req[1] = 0x01;
    req[4] = 0x21;
    req[5] = 0x12;
    req[6] = 0xA4;
    req[7] = 0x42;
    req[8..20].copy_from_slice(&random::<[u8; 12]>());

    socket.send_to(&req, "stun.l.google.com:19302").unwrap();

    let mut buf = [0u8; 128];
    let (len, _) = socket.recv_from(&mut buf).unwrap();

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

            let ip  = SocketAddr::new(IpAddr::from(ip), port);
            return Ok(ip);
        }
        i += 4 + attr_len;
        if attr_len % 4 != 0 { i += 4 - (attr_len % 4); } // padding
    }

    Err(anyhow!("No XOR-MAPPED-ADDRESS found"))
}

