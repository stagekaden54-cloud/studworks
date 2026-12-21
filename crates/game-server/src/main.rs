//! Studworks LAN game server (QUIC + authoritative Session).

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use studworks_net_proto::{
    ClientMessage, JoinRejectReason, ServerMessage, Session, WireEnvelope, TICK_HZ,
};
use studworks_net_transport::{listen, send_server, Connection, FrameReader, TransportError};
use studworks_player_system::PlayerId;
use subtle::ConstantTimeEq;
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
    join_token: Arc<Vec<u8>>,
}

#[tokio::main]
async fn main() {
    let bind: SocketAddr = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "0.0.0.0:7777".into())
        .parse()
        .expect("bind address host:port");

    let join_token =
        std::env::var("STUDWORKS_JOIN_TOKEN").expect("STUDWORKS_JOIN_TOKEN must be configured");
    if join_token.as_bytes().len() < 32 {
        panic!("STUDWORKS_JOIN_TOKEN must contain at least 32 bytes");
    }

    let endpoint =
        listen(bind).expect("listen (configure STUDWORKS_TLS_CERT_DER and STUDWORKS_TLS_KEY_DER)");
    println!("studworks game-server listening on {bind} (QUIC, {TICK_HZ} Hz tick)");

    let shared = Shared {
        session: Arc::new(Mutex::new(Session::new())),
        peers: Arc::new(Mutex::new(HashMap::new())),
        next_conn: Arc::new(Mutex::new(1)),
        join_token: Arc::new(join_token.into_bytes()),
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
        *n = n.checked_add(1).expect("connection ID space exhausted");
        id
    };
    let assigned_player = PlayerId::new(conn_id).expect("connection IDs start at one");

    let (tx, mut rx) = mpsc::unbounded_channel::<ServerMessage>();
    shared.peers.lock().await.insert(
        conn_id,
        Peer {
            tx: tx.clone(),
            player: None,
        },
    );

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
                if bound_player.is_some() && matches!(&msg, ClientMessage::Join { .. }) {
                    eprintln!("{remote}: duplicate Join rejected");
                    break;
                }

                if bound_player.is_none() {
                    let ClientMessage::Join { ref join_token, .. } = msg else {
                        eprintln!("{remote}: message before authenticated Join ignored");
                        continue;
                    };
                    let supplied = join_token.as_bytes();
                    let expected = shared.join_token.as_slice();
                    if supplied.len() != expected.len() || !bool::from(supplied.ct_eq(expected)) {
                        let _ = tx.send(ServerMessage::JoinRejected {
                            reason: JoinRejectReason::Unauthorized,
                        });
                        break;
                    }
                }

                let player = bound_player.unwrap_or(assigned_player);
                let is_join = matches!(&msg, ClientMessage::Join { .. });
                let is_leave = matches!(&msg, ClientMessage::Leave);
                let outbound = {
                    let mut session = shared.session.lock().await;
                    session.handle(player, msg);
                    session.drain_outbound()
                };

                if is_join {
                    let accepted = shared.session.lock().await.players().get(player).is_some();
                    if accepted {
                        bound_player = Some(player);
                        if let Some(peer) = shared.peers.lock().await.get_mut(&conn_id) {
                            peer.player = Some(player);
                        }
                    } else {
                        let _ = tx.send(ServerMessage::JoinRejected {
                            reason: JoinRejectReason::InvalidUsername,
                        });
                    }
                }

                fanout(&shared, outbound).await;

                if is_leave {
                    bound_player = None;
                    if let Some(peer) = shared.peers.lock().await.get_mut(&conn_id) {
                        peer.player = None;
                    }
                }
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
