//! Lootopia dedicated server.
//!
//! WebSocket endpoint at `/play`: rooms keyed by playlist, 10 Hz roster
//! relay, authoritative PvP hit checks and storm damage. Same wire
//! shapes as the original Node server (`src/shared/wire.ts`).

mod rooms;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use lootopia_protocol::ClientMessage;
use rooms::Rooms;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
use tokio_tungstenite::tungstenite::Message;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(4173);
    let rooms = Arc::new(Rooms::new());
    let listener = TcpListener::bind(("0.0.0.0", port)).await?;
    println!("Lootopia server ready on 0.0.0.0:{port} (WebSocket /play)");

    // Roster + storm tick at 10 Hz.
    {
        let rooms = rooms.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(100));
            loop {
                interval.tick().await;
                rooms.tick();
            }
        });
    }

    loop {
        let (stream, addr) = listener.accept().await?;
        let rooms = rooms.clone();
        tokio::spawn(async move {
            if let Err(e) = handle_connection(stream, addr, rooms).await {
                println!("[net] {addr} connection error: {e}");
            }
        });
    }
}

async fn handle_connection(
    stream: TcpStream,
    addr: SocketAddr,
    rooms: Arc<Rooms>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Only upgrade /play; capture the request path via the handshake hook.
    let mut path: Option<String> = None;
    let ws = tokio_tungstenite::accept_hdr_async(stream, |req: &Request, resp: Response| {
        path = Some(req.uri().path().to_string());
        Ok(resp)
    })
    .await?;
    if path.as_deref() != Some("/play") {
        return Ok(());
    }
    let (mut write, mut read) = ws.split();

    // First frame must be a join; anything else just drops the socket.
    let mut join = None;
    while let Some(msg) = read.next().await {
        match msg? {
            Message::Text(text) => {
                if let Ok(ClientMessage::Join(j)) = serde_json::from_str::<ClientMessage>(&text) {
                    join = Some(j);
                    break;
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
    let Some(join) = join else { return Ok(()) };
    let (conn, mut rx) = rooms.join(join);
    println!("[net] {addr} joined as #{conn}");

    // Writer task: broadcast rosters → socket.
    let writer = tokio::spawn(async move {
        while let Ok(outgoing) = rx.recv().await {
            if write.send(Message::Text(outgoing.into())).await.is_err() {
                break;
            }
        }
    });

    // Reader loop: state heartbeats + shots.
    while let Some(msg) = read.next().await {
        match msg? {
            Message::Text(text) => match serde_json::from_str::<ClientMessage>(&text) {
                Ok(ClientMessage::State(st)) => rooms.update_state(conn, st),
                Ok(ClientMessage::Shot(sh)) => rooms.handle_shot(conn, sh),
                Ok(ClientMessage::Join(_)) => {}
                Err(_) => println!("[net] {addr} sent an unparseable frame"),
            },
            Message::Close(_) => break,
            _ => {}
        }
    }

    rooms.leave(conn);
    writer.abort();
    println!("[net] {addr} left (#{conn})");
    Ok(())
}
