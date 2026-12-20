//! Studworks desktop client: sky, grass, R6 avatar, HUD.
//! Run from repo root so `content/` resolves.
//! Default: windowed. `--headless` / `--join` for smoke tests.
//! Arrow keys look around. Esc or close window to quit.

mod hud;
mod mesh;
mod net_join;
mod windowed;

use studworks_net_proto::{ClientMessage, ClientView, Session};
use studworks_player_system::PlayerId;

fn apply_outbound(session: &mut Session, view: &mut ClientView, for_player: PlayerId) {
    for (target, message) in session.drain_outbound() {
        if target.is_none() || target == Some(for_player) {
            view.apply(&message);
        }
    }
}

fn run_headless() {
    println!("Studworks headless loopback client");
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
    apply_outbound(&mut session, &mut view, local);
    println!(
        "local_player={:?} parts={}",
        view.local_player,
        view.parts.len()
    );
    session.handle(
        local,
        ClientMessage::Input {
            move_x: 1.0,
            move_z: 0.0,
            jump: false,
        },
    );
    session.tick(0.05);
    apply_outbound(&mut session, &mut view, local);
    println!("after input/tick: parts={}", view.parts.len());
    println!("Done.");
}

fn main() {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--headless") => run_headless(),
        Some("--join") => {
            let addr = args.next().unwrap_or_else(|| "127.0.0.1:7777".into());
            let player_id = args.next().and_then(|s| s.parse().ok()).unwrap_or(1);
            let username = args.next().unwrap_or_else(|| "Player".into());
            net_join::run_join(&addr, player_id, &username);
        }
        Some(other) => {
            eprintln!(
                "unknown flag {other}; use (default windowed) | --headless | --join [host:port] [id] [name]"
            );
            std::process::exit(2);
        }
        None => windowed::run_windowed(),
    }
}
