//! LAN join smoke test (QUIC).

use studworks_net_proto::{ClientMessage, ClientView, WireEnvelope};
use studworks_net_transport::{connect, send_client, FrameReader};
use studworks_player_system::PlayerId;

pub fn run_join(addr: &str, player_id: u64, username: &str) {
    let addr: std::net::SocketAddr = addr.parse().expect("host:port");
    let player = PlayerId::new(player_id).expect("player id must be non-zero");
    println!("connecting to {addr} as {username} ({player_id})");
    let rt = tokio::runtime::Runtime::new().expect("tokio");
    rt.block_on(async move {
        let (_conn, mut send, mut recv) = connect(addr).await.expect("connect");
        send_client(
            &mut send,
            ClientMessage::Join {
                player_id: player,
                username: username.to_string(),
            },
        )
        .await
        .expect("join");
        send_client(&mut send, ClientMessage::RequestCharacter)
            .await
            .expect("request character");

        for _ in 0..10 {
            send_client(
                &mut send,
                ClientMessage::Input {
                    move_x: 1.0,
                    move_z: 0.0,
                    jump: false,
                },
            )
            .await
            .expect("input");
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }

        let mut view = ClientView::default();
        let mut reader = FrameReader::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            tokio::select! {
                result = reader.next_envelope(&mut recv) => {
                    match result {
                        Ok(Some(WireEnvelope::Server(msg))) => {
                            println!("server: {msg:?}");
                            view.apply(&msg);
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(e) => {
                            eprintln!("recv: {e}");
                            break;
                        }
                    }
                }
                _ = tokio::time::sleep(std::time::Duration::from_millis(50)) => {}
            }
        }
        let _ = send_client(&mut send, ClientMessage::Leave).await;
        println!(
            "join session done: local={:?} parts={}",
            view.local_player,
            view.parts.len()
        );
    });
}
