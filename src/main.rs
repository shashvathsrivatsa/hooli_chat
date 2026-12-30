use hooli_chat::*;

// ——— Main ———————————————————————————————————————————————————————————————————————————————————————————————————————————

const INITIAL_QUALITY: i32 = 60;
const METRICS_POLL_FREQ: u32 = 1_000;    // Every X packets
const MAX_PACKET_LOSS: f32 = 0.1;
const QUALITY_CLIMB: i32 = 1;
const QUALITY_DROP: i32 = -5;

#[tokio::main]
async fn main() {
    println!("Client started");
    let socket = UdpSocket::bind("0.0.0.0:6767").await.unwrap();
    let peer = connect_public(&socket).await;

    let socket_1 = Arc::new(socket);
    let socket_2 = socket_1.clone();
    let (tx_camera, mut rx_camera) = tokio::sync::mpsc::channel::<Buffer>(16);
    let (tx_metrics, mut rx_metrics) = tokio::sync::mpsc::channel::<f32>(16);
    let (tx_render, rx_render) = std::sync::mpsc::channel::<Vec<u8>>();

    let mut buf = [0u8; 1450];
    let read_buf = async move |socket: &Arc<UdpSocket>, buf: &mut [u8]| {
        loop {
            let (read, addr) = socket.recv_from(buf).await.unwrap();
            if read == 1450 && addr == peer { return; }
        }
    };

    // —— Camera loop ————————————————————————————————————————————————————————————————————
    let blocking_camera_loop = move || {
        let index = CameraIndex::Index(0);
        let requested = RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestResolution);
        let mut camera = match Camera::new(index, requested) {
            Ok(camera) => camera,
            Err(e) => {
                let why = match e {
                    NokhwaError::OpenDeviceError(..) => "could not open camera",
                    _ => &format!("{e}")
                };
                eprintln!("\x1b[1;31mCamera loop stopped - {why}\x1b[0m");
                return;
            }
        };

        camera.open_stream().unwrap();

        loop {
            let frame = camera.frame().unwrap();
            if tx_camera.capacity() != tx_camera.max_capacity() { eprintln!("\x1b[1;31mCOMPRESSOR STILL WORKING\x1b[0m"); };
            tx_camera.blocking_send(frame).unwrap();
            println!("Frame processed from camera");
        }
    };

    // —— Streaming loop —————————————————————————————————————————————————————————————————
    let async_send_loop = async move {
        let mut compressor = SimpleCompressor::new(INITIAL_QUALITY);
        let mut packet_idx = 0u32;

        // Frame received
        while let Some(frame) = rx_camera.recv().await {

            // adaptive compression
            if let Ok(packet_loss) = rx_metrics.try_recv() {
                match packet_loss.partial_cmp(&MAX_PACKET_LOSS).unwrap() {
                    Ordering::Less | Ordering::Equal => compressor.update_quality(QUALITY_CLIMB),
                    Ordering::Greater => compressor.update_quality(QUALITY_DROP),
                }
                println!("\x1b[1;32mUpdated quality: {}\x1b[0m", compressor.quality);
            }

            // segment & stream frame
            let timestamp: u128 = frame.capture_timestamp().unwrap().as_millis();
            let compressed = compressor.compress(&frame);

            for (i, chunk) in compressed.chunks(1425).enumerate() {
                let mut msg = [0u8; 1450];
                msg[0] = 1;                                                              // Msg type - piece
                msg[1..9].copy_from_slice(&(timestamp as u64).to_be_bytes());            // Timestamp
                msg[9..13].copy_from_slice(&(compressed.len() as u32).to_be_bytes());    // Frame len
                msg[13..17].copy_from_slice(&(i as u32 * 1425).to_be_bytes());           // Offset 
                msg[17..21].copy_from_slice(&(chunk.len() as u32).to_be_bytes());        // Len
                msg[21..25].copy_from_slice(&packet_idx.to_be_bytes());                  // Packet idx
                msg[25..(25 + chunk.len())].copy_from_slice(chunk);                      // Payload - frame bytes
                socket_1.send_to(&msg, peer).await.unwrap();

                packet_idx += 1;
            }

            println!("Frame sent");
        }

        // Closed
        eprintln!("\x1b[1;31mStreaming loop stopped\x1b[0m");
    };


    // —— Packet loop ————————————————————————————————————————————————————————————————————
    let async_recv_loop = async move {

        // Frame bufer
        let mut frame_timestamp = 0;
        let mut frame_len = usize::MAX;
        let mut frame_buf: Vec<u8> = vec![];
        let mut frame_filled = 0;

        // Metrics
        let _ = std::fs::remove_file("out.csv");
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open("out.csv").unwrap();
        writeln!(file, "time,received,delay").unwrap();

        let mut last_packet_polled = 0u32;
        let mut packets_seen = 0u32;        // should be the packet idx of the incoming packet

        // Process packets
        loop {
            read_buf(&socket_2, &mut buf).await;
            let msg_type = buf[0];

            match msg_type {

                // Packet
                1 => {
                    let (timestamp, offset, len, packet_idx) = (
                        u64::from_be_bytes(buf[1..9].try_into().unwrap()),
                        u32::from_be_bytes(buf[13..17].try_into().unwrap()) as usize,
                        u32::from_be_bytes(buf[17..21].try_into().unwrap()) as usize,
                        u32::from_be_bytes(buf[21..25].try_into().unwrap()),
                    );

                    // late frame - near impossible but log if does
                    if timestamp < frame_timestamp {
                        eprintln!("\x1b[1;33mPacket dropped - late frame\x1b[0m");
                        packets_seen += 1; continue;
                    }

                    // new frame - drop old frame
                    if timestamp > frame_timestamp {
                        if frame_filled != 0 { eprintln!("\x1b[1;31mFrame reset - newer frame arrived\x1b[0m"); }
                        frame_timestamp = timestamp;
                        frame_len = usize::MAX; frame_buf.fill(0); frame_filled = 0;
                    }

                    // fill in frame
                    if frame_len == usize::MAX {
                        frame_len = u32::from_be_bytes(buf[9..13].try_into().unwrap()) as usize;
                        frame_buf.resize(frame_len, 0);
                    }

                    frame_buf[offset..(offset + len)].copy_from_slice(&buf[25..(25 + len)]);
                    frame_filled += len;

                    // metrics
                    let time_now = time();
                    let latency = (time_now - timestamp) as u32;

                    let since = packet_idx.saturating_sub(last_packet_polled);
                    if since > METRICS_POLL_FREQ {
                        let lost_packets = packet_idx.saturating_sub(packets_seen);
                        let packet_loss = lost_packets as f32 / since as f32;
                        println!("\x1b[1;32mSelf packet loss: {}\nSelf latency: {latency}ms\x1b[0m", packet_loss.as_percent());

                        let mut msg = [0u8; 1450];
                        msg[0] = 2;                                               // Msg type - metrics
                        msg[1..5].copy_from_slice(&packet_loss.to_be_bytes());    // Packet loss
                        msg[5..9].copy_from_slice(&latency.to_be_bytes());        // Latency
                        socket_2.send_to(&msg, peer).await.unwrap();

                        last_packet_polled = packet_idx; packets_seen = packet_idx;
                    }

                    packets_seen += 1;

                    // if frame completed, send to render channel
                    if frame_filled >= frame_len {
                        tx_render.send(frame_buf.clone()).unwrap();
                        frame_len = usize::MAX; frame_buf.fill(0); frame_filled = 0;
                        println!("Frame received");
                    }
                }

                // Metrics
                2 => {
                    let (packet_loss, latency) = (
                        f32::from_be_bytes(buf[1..5].try_into().unwrap()),
                        u32::from_be_bytes(buf[5..9].try_into().unwrap()),
                    );

                    println!("\x1b[1;32mPeer packet loss: {}\nPeer latency: {latency}ms\x1b[0m", packet_loss.as_percent());
                    tx_metrics.send(packet_loss).await.unwrap();
                }

                _ => { unreachable!(); }
            }
        }
    };

    // —— Render loop ————————————————————————————————————————————————————————————————————
    let blocking_render_loop = move || {
        let _ = std::fs::remove_dir_all("frames");
        std::fs::create_dir_all("frames").unwrap();

        loop {
            let frame = rx_render.recv().unwrap();
            std::fs::write(format!("frames/frame-{}.jpg", time()), frame).unwrap();
            println!("Frame saved to disk");
        }
    };

    // —— Start ——————————————————————————————————————————————————————————————————————————
    std::thread::spawn(blocking_camera_loop);
    tokio::spawn(async_send_loop);
    tokio::spawn(async_recv_loop);
    std::thread::spawn(blocking_render_loop);
    tokio::signal::ctrl_c().await.unwrap();
}

