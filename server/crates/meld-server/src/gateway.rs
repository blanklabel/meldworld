//! Realtime WebSocket gateway (docs/interfaces/realtime-protocol.md §Connection
//! lifecycle). Validates the ticket handshake, then bridges the socket to the
//! game loop: inbound frames → `ServerEvent::Client`, and a per-connection
//! outbound channel the loop writes authoritative messages to.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use meld_api::Tickets;
use meld_db::Db;
use meld_proto::realtime::movement::MoveIntent;
use meld_proto::realtime::session as ws;
use meld_proto::realtime::Message as _;
use meld_proto::{Envelope, RawEnvelope};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::game::{GameHandle, ServerEvent};

#[derive(Clone)]
pub struct GatewayState {
    pub db: Db,
    pub tickets: Tickets,
    pub game: GameHandle,
    pub heartbeat_interval_ms: i32,
    pub grace_window_ms: i32,
    pub auth_timeout_ms: u64,
    pub moves_per_sec: f64,
    pub move_burst: f64,
}

/// How many moves a connection may still send: each one is a step, so more of them a second
/// is a faster walk. Moves held up on a slow line arrive together, which the burst allows.
struct Pace {
    left: f64,
    at: std::time::Instant,
}

impl Pace {
    fn takes(&mut self, now: std::time::Instant, per_sec: f64, burst: f64) -> bool {
        let since = now.saturating_duration_since(self.at).as_secs_f64();
        self.at = now;
        self.left = (self.left + since * per_sec).min(burst);
        if self.left < 1.0 {
            return false;
        }
        self.left -= 1.0;
        true
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// `GET /v1/realtime` — upgrade to WebSocket.
pub async fn realtime_handler(ws: WebSocketUpgrade, State(gw): State<GatewayState>) -> Response {
    ws.on_upgrade(move |socket| handle_socket(socket, gw))
}

fn envelope_json<M: meld_proto::realtime::Message>(seq: u32, payload: &M) -> String {
    let env = Envelope::new(M::TYPE, seq, now_ms(), payload);
    serde_json::to_string(&env).expect("envelope serializes")
}

async fn handle_socket(socket: WebSocket, gw: GatewayState) {
    let (mut sink, mut stream) = socket.split();

    // --- auth handshake: first frame must be session.authenticate ----------
    let first =
        tokio::time::timeout(Duration::from_millis(gw.auth_timeout_ms), stream.next()).await;
    let text = match first {
        Ok(Some(Ok(Message::Text(t)))) => t,
        _ => {
            let _ = sink
                .send(Message::Text(envelope_json(
                    1,
                    &ws::Error {
                        code: meld_proto::enums::ErrorCode::Unauthorized,
                        message: "Expected session.authenticate.".into(),
                        client_seq: None,
                    },
                )))
                .await;
            return;
        }
    };

    let raw: RawEnvelope = match serde_json::from_str::<RawEnvelope>(&text) {
        Ok(r) if r.msg_type == ws::Authenticate::TYPE => r,
        _ => {
            let _ = sink
                .send(Message::Text(unauthorized(
                    "First message must be session.authenticate.",
                )))
                .await;
            return;
        }
    };
    let auth: ws::Authenticate = match serde_json::from_value(raw.payload) {
        Ok(a) => a,
        Err(_) => {
            let _ = sink
                .send(Message::Text(unauthorized(
                    "Malformed authenticate payload.",
                )))
                .await;
            return;
        }
    };

    // Consume the single-use ticket.
    let Some(player_id) = gw.tickets.consume(&auth.ticket) else {
        let _ = sink
            .send(Message::Text(unauthorized("Invalid or expired ticket.")))
            .await;
        return;
    };

    let username = match gw.db.get_player(player_id).await {
        Ok(Some(p)) => p.username,
        _ => {
            let _ = sink
                .send(Message::Text(unauthorized("Account not found.")))
                .await;
            return;
        }
    };

    let player_id = player_id.to_string();
    let session_id = Uuid::now_v7().to_string();

    // Handshake success — seq 1 (fresh session; counters reset).
    let authed = ws::Authenticated {
        client_seq: raw.seq,
        session_id: session_id.clone(),
        player_id: player_id.clone(),
        resumed: false,
        heartbeat_interval_ms: gw.heartbeat_interval_ms,
        grace_window_ms: gw.grace_window_ms,
        server_ts: now_ms(),
        last_client_seq: 0,
    };
    if sink
        .send(Message::Text(envelope_json(1, &authed)))
        .await
        .is_err()
    {
        return;
    }

    // --- steady state ------------------------------------------------------
    // Bounded so a slow client's queue can't grow without limit; the game loop
    // `try_send`s and drops a client that overflows (see game.rs `dispatch`).
    let (out_tx, mut out_rx) = mpsc::channel::<String>(crate::game::OUT_CHANNEL_CAP);

    // Writer task: forward loop output to the socket.
    let mut writer = tokio::spawn(async move {
        while let Some(text) = out_rx.recv().await {
            if sink.send(Message::Text(text)).await.is_err() {
                break;
            }
        }
    });

    gw.game
        .send(ServerEvent::Connected {
            player_id: player_id.clone(),
            username,
            session_id: session_id.clone(),
            out: out_tx,
        })
        .await;

    // Reader loop: parse frames and forward to the game loop.
    let mut pace = Pace { left: gw.move_burst, at: std::time::Instant::now() };
    let reader = async {
        while let Some(msg) = stream.next().await {
            match msg {
                Ok(Message::Text(t)) => {
                    if let Ok(raw) = serde_json::from_str::<RawEnvelope>(&t) {
                        if raw.msg_type == MoveIntent::TYPE
                            && !pace.takes(std::time::Instant::now(), gw.moves_per_sec, gw.move_burst)
                        {
                            continue;
                        }
                        gw.game
                            .send(ServerEvent::Client {
                                player_id: player_id.clone(),
                                raw,
                            })
                            .await;
                    }
                }
                Ok(Message::Close(_)) | Err(_) => break,
                _ => {}
            }
        }
    };

    tokio::select! {
        _ = reader => {},
        _ = &mut writer => {},
    }
    writer.abort();

    gw.game.send(ServerEvent::Disconnected { player_id, session_id }).await;
}

fn unauthorized(msg: &str) -> String {
    envelope_json(
        1,
        &ws::Error {
            code: meld_proto::enums::ErrorCode::Unauthorized,
            message: msg.to_string(),
            client_seq: None,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sending_moves_faster_does_not_walk_faster() {
        let start = std::time::Instant::now();
        let mut pace = Pace { left: 60.0, at: start };
        let took = (0..10_000u64)
            .filter(|ms| pace.takes(start + Duration::from_millis(*ms), 20.0, 60.0))
            .count();
        assert!((255..=261).contains(&took), "ten seconds of a thousand moves a second took {took}");

        let mut honest = Pace { left: 60.0, at: start };
        assert!((0..2_000u64).all(|n| honest.takes(start + Duration::from_millis(n * 50), 20.0, 60.0)));
    }
}
