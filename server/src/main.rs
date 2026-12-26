use std::{
    net::{ Ipv4Addr, SocketAddrV4, UdpSocket },
};

use axum::{
    routing::{ get, post },
    http::StatusCode,
    Json, Router,
};

use serde::{ Deserialize, Serialize };


fn main_old() {
    println!("Hello from the server");
    let mut connections: Vec<SocketAddrV4> = vec![];

    // Receive new connections
    let socket = UdpSocket::bind("0.0.0.0:6767").unwrap();
    println!("UDP server listening on {}", socket.local_addr().unwrap());

    let mut buf = [0u8; 65_536];

    loop {
        let (n, _) = socket.recv_from(&mut buf).unwrap();        // TODO: when hosted, just use src instead of stun server
        if n != 6 { panic!("Malformed request"); }

        // Parse IP & push
        let ip: [u8; 4] = buf[0..4].try_into().unwrap();
        let port = u16::from_be_bytes(buf[4..6].try_into().unwrap());
        let addr = SocketAddrV4::new(Ipv4Addr::from(ip), port);

        match connections.len() {
            0 => connections.push(addr),
            1 => {
                connections.push(addr);

                // Match both clients
                for i in 0..2 {
                    let mut other_bytes = [0u8; 6];
                    other_bytes[0..4].copy_from_slice(&connections[i ^ 1].ip().octets());
                    other_bytes[4..6].copy_from_slice(&connections[i ^ 1].port().to_be_bytes());
                    println!("{:?}", other_bytes);
                    socket.send_to(&other_bytes, connections[i]).unwrap();
                }
            }
            _ => panic!("Connections already full")
        }
    }
}

#[tokio::main]
async fn main() {
    // build our application with a route
    let app = Router::new()
        // `GET /` goes to `root`
        .route("/", get(root))
        // `POST /users` goes to `create_user`
        .route("/users", post(create_user));

    // run our app with hyper, listening globally on port 3000
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

