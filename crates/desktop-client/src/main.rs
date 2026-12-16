//! Studworks desktop client entrypoint.
//!
//! - Default / `--headless`: in-process session smoke test
//! - `--join host:port [id] [name]`: QUIC join against game-server

mod net_join;

use studworks_net_proto::{ClientMessage, ClientView, Session};
use studworks_player_system::PlayerId;

fn main() {
    let mut args = std::env::args().skip(1);
    if let Some(flag) = args.next() {
        match flag.as_str() {
            "--headless" => run_headless(),
            "--join" => {
                let addr = args.next().unwrap_or_else(|| "127.0.0.1:7777".into());
                let player_id = args.next().and_then(|s| s.parse().ok()).unwrap_or(1);
                let username = args.next().unwrap_or_else(|| "Player".into());
                net_join::run_join(&addr, player_id, &username);
            }
            other => {
                eprintln!("unknown flag {other}; use --headless | --join [host:port] [id] [name]");
                std::process::exit(2);
            }
        }
    } else {
        run_headless();
    }
}

fn run_headless() {
    println!("Studworks headless session smoke test");
    let mut session = Session::new();
    let mut view = ClientView::default();
    let local = PlayerId::new(1).expect("id");

    session.handle(
        local,
        ClientMessage::Join {
            player_id: local,
            username: "Local".into(),
        },
    );
    session.handle(local, ClientMessage::RequestCharacter);
    session.handle(
        local,
        ClientMessage::Input {
            move_x: 1.0,
            move_z: 0.0,
            jump: false,
        },
    );
    session.tick(0.05);

    for (target, message) in session.drain_outbound() {
        if target.is_none() || target == Some(local) {
            view.apply(&message);
        }
    }

    println!(
        "local_player={:?} parts={}",
        view.local_player,
        view.parts.len()
    );
}
