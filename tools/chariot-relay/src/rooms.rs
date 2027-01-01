//! The rooms, shared by every instance through Redis (rooms.lua), and the
//! channel on which an instance hears about the connections it holds.
use crate::log;
use futures_util::StreamExt;
use redis::aio::{ConnectionManager, ConnectionManagerConfig};
use redis::{RedisResult, Script};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio_util::sync::CancellationToken;

/// A connection nobody has refreshed for this long is gone.
pub const TTL: u64 = 45;
/// A challenge for a polling client lasts this long unanswered.
const NONCE_TTL: u64 = 60;
/// A polling client that signed in and stopped polling is forgotten after this.
const SIGNED_TTL: u64 = 120;

/// Where a polling connection's sign-in is kept (in its room's hash slot).
fn signed_key(who: &Who) -> String {
    format!("vr:{{{}}}:a:{}", who.room, who.conn)
}
/// An instance hears its own beat on its channel this often, or the channel is dead.
const BEAT: Duration = Duration::from_secs(2);
const DEAF: Duration = Duration::from_secs(7);
/// Kind byte and name in front of what the channel carries.
const HEAD: usize = 1 + 29;

/// What the channel brings a connection held here.
#[derive(Debug, PartialEq)]
pub enum Event {
    Message(Vec<u8>),
    Up(String),
    Down(String),
    Replaced,
    Wake,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Held,
    /// Not in the room (never joined, or expired).
    Absent,
    /// Another connection has taken the role.
    Replaced,
}
impl State {
    fn from(n: i64) -> State {
        match n {
            1 => State::Held,
            -1 => State::Replaced,
            _ => State::Absent,
        }
    }
}

pub enum Forwarded {
    /// Delivered or, without a peer, dropped. The peer and its undelivered bytes.
    To(String, i64),
    /// The peer's instance has died.
    PeerLost(String),
    /// The sender no longer holds its role.
    Out,
}

#[derive(Default)]
pub struct Stats {
    pub connections: AtomicU64,
    /// Joins of fixed (v1) rooms, and of signed (v2) rooms, whose names in Redis start with "2".
    pub legacy: AtomicU64,
    pub signed: AtomicU64,
    /// Connections to a signed room that did not answer its challenge.
    pub refused: AtomicU64,
    pub forwarded: AtomicU64,
    pub bytes: AtomicU64,
}

struct Scripts {
    join: Script,
    leave: Script,
    touch: Script,
    forward: Script,
    load: Script,
    take: Script,
}

pub struct Rooms {
    pub instance: String,
    pub stats: Stats,
    redis: ConnectionManager,
    scripts: Scripts,
    local: Mutex<HashMap<String, UnboundedSender<Event>>>,
    hearing: AtomicBool,
    /// Cancelled when the channel breaks: what it carried meanwhile is lost.
    epoch: Mutex<CancellationToken>,
}

/// A place in the instance's table, given up when dropped.
pub struct Seat {
    pub name: String,
    pub events: UnboundedReceiver<Event>,
    pub lost: CancellationToken,
    rooms: Arc<Rooms>,
}
impl Drop for Seat {
    fn drop(&mut self) {
        self.rooms.local.lock().unwrap().remove(&self.name);
    }
}

/// Who asks: a connection in its role in a room.
#[derive(Clone)]
pub struct Who {
    pub room: String,
    pub role: &'static str,
    pub conn: String,
}

fn script(body: &str) -> Script {
    Script::new(&format!("{}\n{body}", include_str!("rooms.lua")))
}

fn random(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    getrandom::fill(&mut b).expect("the system's random numbers");
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn parse(data: &[u8]) -> Option<(&str, Event)> {
    if data.len() < HEAD {
        return None;
    }
    let name = std::str::from_utf8(&data[1..HEAD]).ok()?;
    let rest = &data[HEAD..];
    let peer = || String::from_utf8_lossy(rest).into_owned();
    Some((name, match data[0] {
        b'm' => Event::Message(rest.to_vec()),
        b'u' => Event::Up(peer()),
        b'd' => Event::Down(peer()),
        b'x' => Event::Replaced,
        b'w' => Event::Wake,
        _ => return None,
    }))
}

impl Rooms {
    pub async fn open(url: &str) -> RedisResult<Arc<Rooms>> {
        let client = redis::Client::open(url)?;
        let config = ConnectionManagerConfig::new()
            .set_connection_timeout(Some(Duration::from_secs(2)))
            .set_response_timeout(Some(Duration::from_secs(3)))
            .set_max_delay(Duration::from_millis(250));
        let redis = ConnectionManager::new_lazy_with_config(client.clone(), config)?;
        let rooms = Arc::new(Rooms {
            instance: random(6),
            stats: Stats::default(),
            redis,
            scripts: Scripts {
                join: script(include_str!("join.lua")),
                leave: script(include_str!("leave.lua")),
                touch: script(include_str!("touch.lua")),
                forward: script(include_str!("forward.lua")),
                load: script(include_str!("load.lua")),
                take: script(include_str!("take.lua")),
            },
            local: Mutex::default(),
            hearing: AtomicBool::new(false),
            epoch: Mutex::default(),
        });
        tokio::spawn(rooms.clone().listen(client));
        tokio::spawn(rooms.clone().beat());
        Ok(rooms)
    }

    /// Whether this instance reaches Redis and hears its channel.
    pub fn ready(&self) -> bool {
        self.hearing.load(Relaxed)
    }

    async fn beat(self: Arc<Self>) {
        let channel = format!("vr:i:{}", self.instance);
        loop {
            let mut c = self.redis.clone();
            let _: RedisResult<i64> = redis::cmd("PUBLISH").arg(&channel).arg("beat").query_async(&mut c).await;
            // Often until the first is heard, so that Redis coming back is noticed at once.
            tokio::time::sleep(if self.ready() { BEAT } else { BEAT / 20 }).await;
        }
    }

    async fn listen(self: Arc<Self>, client: redis::Client) {
        loop {
            let why = match self.hear(&client).await {
                Ok(()) => "the channel went quiet".to_string(),
                Err(e) => e.to_string(),
            };
            if self.hearing.swap(false, Relaxed) {
                log(&format!("Redis: {why}; closing every connection here so they join again"));
            } else {
                log(&format!("Redis: {why}"));
            }
            std::mem::take(&mut *self.epoch.lock().unwrap()).cancel();
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    async fn hear(&self, client: &redis::Client) -> RedisResult<()> {
        let quiet = |_| redis::RedisError::from((redis::ErrorKind::Io, "timed out"));
        let mut channel = tokio::time::timeout(DEAF, client.get_async_pubsub()).await.map_err(quiet)??;
        tokio::time::timeout(DEAF, channel.subscribe(format!("vr:i:{}", self.instance))).await.map_err(quiet)??;
        let mut messages = channel.into_on_message();
        while let Ok(Some(m)) = tokio::time::timeout(DEAF, messages.next()).await {
            // The first beat proves that commands get through as well.
            if !self.hearing.swap(true, Relaxed) {
                log("Redis: connected");
            }
            if let Some((name, event)) = parse(m.get_payload_bytes()) {
                if let Some(to) = self.local.lock().unwrap().get(name) {
                    let _ = to.send(event);
                }
            }
        }
        Ok(())
    }

    /// A place for a WebSocket (`w`) or a waiting recv (`r`); None while Redis is away.
    pub fn seat(self: &Arc<Self>, kind: char) -> Option<Seat> {
        let lost = self.epoch.lock().unwrap().clone();
        if !self.ready() {
            return None;
        }
        let name = format!("{kind}{}{}", self.instance, random(8));
        let (tx, events) = unbounded_channel();
        self.local.lock().unwrap().insert(name.clone(), tx);
        Some(Seat { name, events, lost, rooms: self.clone() })
    }

    /// A challenge for a polling client of a signed room, good once within `NONCE_TTL` on any instance.
    pub async fn challenge(&self) -> RedisResult<[u8; 32]> {
        let mut nonce = [0u8; 32];
        getrandom::fill(&mut nonce).expect("the system's random numbers");
        let mut c = self.redis.clone();
        let _: () = redis::cmd("SET").arg(format!("vr:n:{}", crate::signed::hex(&nonce))).arg(1).arg("EX").arg(NONCE_TTL).query_async(&mut c).await?;
        Ok(nonce)
    }

    /// True once for a challenge this service issued: a replayed answer is refused.
    pub async fn spend(&self, nonce: &[u8; 32]) -> RedisResult<bool> {
        let mut c = self.redis.clone();
        let n: i64 = redis::cmd("DEL").arg(format!("vr:n:{}", crate::signed::hex(nonce))).query_async(&mut c).await?;
        Ok(n == 1)
    }

    /// A polling connection of a signed room answered its challenge: its id may poll there.
    pub async fn sign_in(&self, who: &Who) -> RedisResult<()> {
        let mut c = self.redis.clone();
        redis::cmd("SET").arg(signed_key(who)).arg(1).arg("EX").arg(SIGNED_TTL).query_async(&mut c).await
    }

    /// Whether a polling connection signed in (and, if so, it stays signed in for another `SIGNED_TTL`).
    pub async fn signed_in(&self, who: &Who) -> RedisResult<bool> {
        let mut c = self.redis.clone();
        let n: i64 = redis::cmd("EXPIRE").arg(signed_key(who)).arg(SIGNED_TTL).query_async(&mut c).await?;
        Ok(n == 1)
    }

    /// Takes the role; Ok(Some) names the connection it replaced.
    pub async fn join(&self, who: &Who) -> RedisResult<(State, Option<String>)> {
        let mut c = self.redis.clone();
        let (state, old): (i64, String) = self.scripts.join.key(&who.room).arg(who.role).arg(&who.conn).arg(TTL).invoke_async(&mut c).await?;
        self.stats.connections.fetch_add(1, Relaxed);
        if who.room.starts_with('2') { &self.stats.signed } else { &self.stats.legacy }.fetch_add(1, Relaxed);
        Ok((State::from(state), Some(old).filter(|o| !o.is_empty())))
    }

    pub async fn leave(&self, who: &Who) -> RedisResult<()> {
        let mut c = self.redis.clone();
        let _: i64 = self.scripts.leave.key(&who.room).arg(who.role).arg(&who.conn).invoke_async(&mut c).await?;
        Ok(())
    }

    /// Keeps the role, and counts `delivered` bytes as gone from the backlog. Answers the peer, or "".
    pub async fn touch(&self, who: &Who, delivered: usize) -> RedisResult<(State, String)> {
        let mut c = self.redis.clone();
        let (state, peer): (i64, String) =
            self.scripts.touch.key(&who.room).arg(who.role).arg(&who.conn).arg(TTL).arg(delivered).invoke_async(&mut c).await?;
        Ok((State::from(state), peer))
    }

    pub async fn forward(&self, who: &Who, message: &[u8]) -> RedisResult<Forwarded> {
        let mut c = self.redis.clone();
        let (state, peer, waiting): (i64, String, i64) =
            self.scripts.forward.key(&who.room).arg(who.role).arg(&who.conn).arg(message).invoke_async(&mut c).await?;
        Ok(match (state, waiting) {
            (0, _) => Forwarded::Out,
            (_, n) if n < 0 => Forwarded::PeerLost(peer),
            _ => {
                if !peer.is_empty() {
                    self.stats.forwarded.fetch_add(1, Relaxed);
                    self.stats.bytes.fetch_add(message.len() as u64, Relaxed);
                }
                Forwarded::To(peer, waiting)
            }
        })
    }

    /// The peer (or "") and what it has not taken yet.
    pub async fn load(&self, who: &Who) -> RedisResult<(String, i64)> {
        let mut c = self.redis.clone();
        self.scripts.load.key(&who.room).arg(who.role).arg(&who.conn).invoke_async(&mut c).await
    }

    /// A polling client's frames; with none, `waiter` is woken by the next.
    pub async fn take(&self, who: &Who, most: usize, waiter: &str) -> RedisResult<(State, Vec<u8>)> {
        let mut c = self.redis.clone();
        let (state, frames): (i64, Vec<u8>) =
            self.scripts.take.key(&who.room).arg(who.role).arg(&who.conn).arg(TTL).arg(most).arg(waiter).invoke_async(&mut c).await?;
        Ok((State::from(state), frames))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_channels_messages_are_read_back() {
        let name = "w0123456789ab0123456789abcdef";
        let say = |kind: &str, data: &[u8]| [kind.as_bytes(), name.as_bytes(), data].concat();
        assert_eq!(parse(&say("m", &[2, 0, 255])), Some((name, Event::Message(vec![2, 0, 255]))));
        assert_eq!(parse(&say("u", b"pm12")), Some((name, Event::Up("pm12".into()))));
        assert_eq!(parse(&say("x", b"")), Some((name, Event::Replaced)));
        assert_eq!(parse(b"beat"), None);
        assert_eq!(parse(&say("?", b"")), None);
        assert_eq!(1 + random(6).len() + random(8).len(), HEAD - 1);
    }
}
