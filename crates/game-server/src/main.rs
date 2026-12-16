//! Studworks LAN game server (QUIC + authoritative Session).

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use studworks_net_proto::{ClientMessage, ServerMessage, Session, WireEnvelope, TICK_HZ};
use studworks_net_transport::{listen, send_server, Connection, FrameReader, TransportError};
use studworks_player_system::PlayerId;
use tokio::sync::{mpsc, Mutex};

struct Peer {
    tx: mpsc::UnboundedSender<ServerMessage>,
    player: Option<PlayerId>,
}

#[derive(Clone)]
struct Shared {
    session: Arc<Mutex<Session>>,
    peers: Arc<Mutex<HashMap<u64, Peer>>>,
    next_conn: Arc<Mutex<u64>>,
}

#[tokio::main]
async fn main() {
    let bind: SocketAddr = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "0.0.0.0:7777".into())
        .parse()
        .expect("bind address host:port");

    let endpoint = listen(bind).expect("listen");
    println!("studworks game-server listening on {bind} (QUIC, {TICK_HZ} Hz tick)");

    let shared = Shared {
        session: Arc::new(Mutex::new(Session::new())),
        peers: Arc::new(Mutex::new(HashMap::new())),
        next_conn: Arc::new(Mutex::new(1)),
    };

    let tick_shared = shared.clone();
    tokio::spawn(async move {
        let dt = 1.0 / TICK_HZ;
        let mut interval = tokio::time::interval(Duration::from_secs_f32(dt));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let outbound = {
                let mut session = tick_shared.session.lock().await;
                session.tick(dt);
                session.drain_outbound()
            };
            fanout(&tick_shared, outbound).await;
        }
    });

    while let Some(connecting) = endpoint.accept().await {
        let shared = shared.clone();
        tokio::spawn(async move {
            match connecting.await {
                Ok(connection) => {
                    if let Err(e) = handle_connection(shared, connection).await {
                        eprintln!("connection error: {e}");
                    }
                }
                Err(e) => eprintln!("accept failed: {e}"),
            }
        });
    }
}

async fn fanout(shared: &Shared, outbound: Vec<(Option<PlayerId>, ServerMessage)>) {
    let peers = shared.peers.lock().await;
    for (target, msg) in outbound {
        match target {
            None => {
                for peer in peers.values() {
                    let _ = peer.tx.send(msg.clone());
                }
            }
            Some(pid) => {
                for peer in peers.values() {
                    if peer.player == Some(pid) {
                        let _ = peer.tx.send(msg.clone());
                    }
                }
            }
        }
    }
}

async fn handle_connection(shared: Shared, connection: Connection) -> Result<(), TransportError> {
    let remote = connection.remote_address();
    println!("accepted {remote}");

    let (send, mut recv) = connection.accept_bi().await?;
    let conn_id = {
        let mut n = shared.next_conn.lock().await;
        let id = *n;
        *n += 1;
        id
    };

    let (tx, mut rx) = mpsc::unbounded_channel::<ServerMessage>();
    shared
        .peers
        .lock()
        .await
        .insert(conn_id, Peer { tx, player: None });

    let mut writer_send = send;
    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if send_server(&mut writer_send, msg).await.is_err() {
                break;
            }
        }
    });

    let mut reader = FrameReader::new();
    let mut bound_player: Option<PlayerId> = None;

    loop {
        match reader.next_envelope(&mut recv).await? {
            None => break,
            Some(WireEnvelope::Server(_)) => continue,
            Some(WireEnvelope::Client(msg)) => {
                let player = match (&bound_player, &msg) {
                    (Some(id), _) => *id,
                    (None, ClientMessage::Join { player_id, .. }) => *player_id,
                    (None, _) => {
                        eprintln!("{remote}: message before Join ignored");
                        continue;
                    }
                };

                let outbound = {
                    let mut session = shared.session.lock().await;
                    session.handle(player, msg.clone());
                    session.drain_outbound()
                };

                if matches!(msg, ClientMessage::Join { .. }) {
                    bound_player = Some(player);
                    if let Some(peer) = shared.peers.lock().await.get_mut(&conn_id) {
                        peer.player = Some(player);
                    }
                }
                if matches!(msg, ClientMessage::Leave) {
                    bound_player = None;
                    if let Some(peer) = shared.peers.lock().await.get_mut(&conn_id) {
                        peer.player = None;
                    }
                }

                fanout(&shared, outbound).await;
            }
        }
    }

    shared.peers.lock().await.remove(&conn_id);
    if let Some(player) = bound_player {
        let outbound = {
            let mut session = shared.session.lock().await;
            session.handle(player, ClientMessage::Leave);
            session.drain_outbound()
        };
        fanout(&shared, outbound).await;
    }

    writer.abort();
    println!("closed {remote}");
    Ok(())
}
