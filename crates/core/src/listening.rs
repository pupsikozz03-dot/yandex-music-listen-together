//! «Слушать вместе»: совместимая с модом комната на MQTT + AES-256-GCM.

use aes_gcm::aead::{Aead, Generate, Payload, consts::U12};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use hmac::{Hmac, Mac};
use rumqttc::{Client, Event, MqttOptions, Packet, QoS, TlsConfiguration, Transport};
use serde_json::{json, Value};
use sha2::Sha256;
use std::collections::HashMap;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::api::{Api, Track};
use crate::player::{After, Cmd, ListKind, Player, Source};

const BROKER: &str = "demo.elxmqtt.ru";
const PORT: u16 = 8883;
const USER: &str = "demo";
const PASS: &str = "demo1234";
const SALT: &str = "yandex-music-mod:room:v4";
const ALPHABET: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const MAX_MESSAGE: usize = 768;
const TIMEOUT: Duration = Duration::from_secs(16);
const DEFAULT_LIMIT: usize = 8;
const MAX_LIMIT: usize = 32;
const KEEPALIVE: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Host,
    Guest,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Control {
    Next,
    Previous,
    Play,
    Pause,
    Toggle,
    Seek(f32),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Phase {
    Waiting,
    Preparing,
    Connected,
    Closed,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GuestRole {
    Listener,
    Dj,
}

impl GuestRole {
    fn as_str(self) -> &'static str {
        match self {
            Self::Listener => "listener",
            Self::Dj => "dj",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s {
            "listener" => Some(Self::Listener),
            "dj" => Some(Self::Dj),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Permissions {
    pub can_switch: bool,
    pub can_seek: bool,
    pub can_pause: bool,
}

impl Default for Permissions {
    fn default() -> Self {
        Self { can_switch: true, can_seek: true, can_pause: true }
    }
}

impl Permissions {
    fn allows_action(self, role: GuestRole, action: &str) -> bool {
        if role == GuestRole::Dj {
            return true;
        }
        match action {
            "next" | "previous" => self.can_switch,
            "seek" => self.can_seek,
            "play" | "pause" | "toggle" => self.can_pause,
            _ => false,
        }
    }

    fn allows_control(self, role: GuestRole, c: Control) -> bool {
        self.allows_action(role, action_name(c))
    }

    fn to_json(self) -> Value {
        json!({ "sw": self.can_switch, "sk": self.can_seek, "pp": self.can_pause })
    }

    fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            can_switch: v.get("sw")?.as_bool()?,
            can_seek: v.get("sk")?.as_bool()?,
            can_pause: v.get("pp")?.as_bool()?,
        })
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GuestInfo {
    pub id: String,
    pub label: String,
    pub role: GuestRole,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Status {
    pub phase: Phase,
    pub message: String,
    pub count: usize,
    pub max_count: usize,
    pub code: String,
    pub host: bool,
    pub leader: bool,
    pub permissions: Permissions,
    pub guest_role: GuestRole,
    pub guests: Vec<GuestInfo>,
}

#[derive(Clone, Debug)]
struct Snapshot {
    track: String,
    position: f32,
    playing: bool,
    speed: f32,
}

#[derive(Clone, Debug)]
struct Remote {
    state: Snapshot,
    received_at: Instant,
    latency: f32,
}

#[derive(Clone, Debug)]
struct Guest {
    num: usize,
    role: GuestRole,
    seen: Instant,
    poll: u64,
    command: u64,
    choice: u64,
}

#[derive(Clone, Debug)]
struct PendingChoice {
    seq: u64,
    snapshot: Snapshot,
}

#[derive(Clone, Debug)]
struct LastRequest {
    seq: u64,
    sent_at: Instant,
    replied: bool,
}

enum Command {
    Control(Control),
    SetPermissions(Permissions),
    SetGuestRole(String, GuestRole),
    SetMaxCount(usize),
    Close,
}

pub struct Room {
    tx: Sender<Command>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Room {
    /// `code` обязателен для гостя; для ведущего можно передать `None` — код сгенерируется.
    pub fn start(
        role: Role,
        code: Option<String>,
        player: Player,
        api: Api,
        on_status: impl Fn(Status) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let (code, normalized) = match role {
            Role::Host => (new_code(), true),
            Role::Guest => {
                let c = normalize_code(code.as_deref().unwrap_or(""))?;
                (c, true)
            }
        };
        let _ = normalized;
        let (tx, rx) = mpsc::channel();
        let on_status = Arc::new(on_status);
        let worker = thread::Builder::new()
            .name("room".into())
            .spawn(move || Session::run(role, code, player, api, on_status, rx))
            .map_err(|e| e.to_string())?;
        Ok(Self { tx, worker: Some(worker) })
    }

    pub fn control(&self, c: Control) {
        let _ = self.tx.send(Command::Control(c));
    }

    pub fn set_permissions(&self, perms: Permissions) {
        let _ = self.tx.send(Command::SetPermissions(perms));
    }

    pub fn set_guest_role(&self, guest_id: String, role: GuestRole) {
        let _ = self.tx.send(Command::SetGuestRole(guest_id, role));
    }

    pub fn set_max_count(&self, max_count: usize) {
        let _ = self.tx.send(Command::SetMaxCount(max_count));
    }

    pub fn close(&self) {
        let _ = self.tx.send(Command::Close);
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Close);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

pub fn format_room_code(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .take(12)
        .collect();
    clean
        .as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("-")
}

fn normalize_code(raw: &str) -> Result<String, String> {
    let mut code = String::with_capacity(12);
    for ch in raw.chars().flat_map(char::to_uppercase) {
        if ch.is_whitespace() || ch == '-' {
            continue;
        }
        let ch = match ch {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        if ALPHABET.contains(&(ch as u8)) {
            code.push(ch);
        } else {
            return Err("В коде есть неподходящие символы.".into());
        }
    }
    if code.len() != 12 {
        return Err("Введите код из 12 символов.".into());
    }
    Ok(code)
}

fn display_code(code: &str) -> String {
    code.as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("-")
}

fn rand_bytes<const N: usize>() -> [u8; N] {
    <[u8; N] as Generate>::generate()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn new_code() -> String {
    rand_bytes::<12>()
        .iter()
        .map(|b| ALPHABET[(*b & 31) as usize] as char)
        .collect()
}

fn uuid() -> String {
    let b = rand_bytes::<16>();
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

fn mqtt_transport() -> Transport {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let cfg = rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    Transport::Tls(TlsConfiguration::Rustls(Arc::new(cfg)))
}

fn derive_key(code: &str) -> [u8; 32] {
    let params = scrypt::Params::new(14, 8, 1).expect("scrypt params");
    let mut out = [0u8; 32];
    scrypt::scrypt(code.as_bytes(), SALT.as_bytes(), &params, &mut out).expect("scrypt");
    out
}

fn room_id(key: &[u8; 32]) -> String {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("hmac key");
    mac.update(b"topic");
    hex(&mac.finalize().into_bytes())[..32].to_string()
}

fn seal(key: &[u8; 32], topic: &str, plain: &[u8]) -> Option<Vec<u8>> {
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    let nonce = Nonce::<U12>::generate();
    let sealed = cipher
        .encrypt(&nonce, Payload { msg: plain, aad: topic.as_bytes() })
        .ok()?;
    let tag_at = sealed.len().checked_sub(16)?;
    let mut out = Vec::with_capacity(28 + tag_at);
    out.extend_from_slice(&nonce[..]);
    out.extend_from_slice(&sealed[tag_at..]);
    out.extend_from_slice(&sealed[..tag_at]);
    Some(out)
}

fn open(key: &[u8; 32], topic: &str, packet: &[u8]) -> Option<Vec<u8>> {
    if packet.len() < 29 || packet.len() > MAX_MESSAGE + 28 {
        return None;
    }
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    let mut ct_tag = Vec::with_capacity(packet.len() - 12);
    ct_tag.extend_from_slice(&packet[28..]);
    ct_tag.extend_from_slice(&packet[12..28]);
    let nonce = Nonce::<U12>::try_from(&packet[..12]).ok()?;
    cipher
        .decrypt(
            &nonce,
            Payload { msg: &ct_tag, aad: topic.as_bytes() },
        )
        .ok()
}

fn valid_track_key(track: &str) -> bool {
    let mut parts = track.split(':');
    let ok = |p: &str| !p.is_empty() && p.len() <= 18 && p.bytes().all(|b| b.is_ascii_digit());
    match (parts.next(), parts.next(), parts.next()) {
        (Some(a), None, None) => ok(a),
        (Some(a), Some(b), None) => ok(a) && ok(b),
        _ => false,
    }
}

fn same_track(a: &str, b: &str) -> bool {
    a.split(':').next() == b.split(':').next()
}

fn live_position(s: &crate::player::Shared) -> f32 {
    if s.playing {
        let dt = s.position_at.map(|t| t.elapsed().as_secs_f32()).unwrap_or(0.0).clamp(0.0, 0.35);
        (s.position + dt).max(0.0)
    } else {
        s.position.max(0.0)
    }
}

fn snapshot_from_player(player: &Player) -> Option<Snapshot> {
    let s = player.state();
    let position = live_position(&s);
    let track = s.track?;
    Some(Snapshot {
        track: track.full_id(),
        position,
        playing: s.playing,
        speed: 1.0,
    })
}

fn snapshot_valid(s: &Snapshot) -> bool {
    valid_track_key(&s.track) && s.position.is_finite() && (0.0..=86400.0).contains(&s.position) && s.speed.is_finite() && s.speed > 0.0 && s.speed <= 5.0
}

fn control_valid(action: &str, position: Option<f32>) -> bool {
    matches!(action, "next" | "previous" | "play" | "pause" | "toggle")
        || (action == "seek" && position.is_some_and(|p| p.is_finite() && (0.0..=86400.0).contains(&p)))
}

fn action_name(c: Control) -> &'static str {
    match c {
        Control::Next => "next",
        Control::Previous => "previous",
        Control::Play => "play",
        Control::Pause => "pause",
        Control::Toggle => "toggle",
        Control::Seek(_) => "seek",
    }
}

struct Session {
    role: Role,
    uid: String,
    code: String,
    key: [u8; 32],
    outgoing: String,
    incoming: String,
    client: Client,
    player: Player,
    api: Api,
    on_status: Arc<dyn Fn(Status) + Send + Sync>,
    online: bool,
    connected: bool,
    count: usize,
    max_count: usize,
    next_guest_num: usize,
    permissions: Permissions,
    guest_role: GuestRole,
    last_message: String,
    host_uid: Option<String>,
    leader: String,
    revision: u64,
    sequence: u64,
    host_seq: u64,
    last_host_seq: u64,
    guests: HashMap<String, Guest>,
    remote: Option<Remote>,
    latest: Option<(Snapshot, Instant, f32)>,
    last_broadcast: Option<(Snapshot, Instant)>,
    last_seen: Instant,
    last_hello: Instant,
    last_request: Option<LastRequest>,
    last_command: u64,
    last_control: Instant,
    choosing: u64,
    choice_id: u64,
    pending_choice: Option<PendingChoice>,
    controlling: bool,
    applying: bool,
    expecting: Option<String>,
    initial_seek: bool,
    verify_sync_at: Option<Instant>,
    last_auto_seek: Instant,
    play_sync_until: Instant,
    drift_hits: u8,
    control_grace_until: Instant,
    one_way_latency: f32,
    failed_track: Option<String>,
    retry_at: Instant,
    reported_waiting: bool,
    closed: bool,
}

impl Session {
    fn run(role: Role, code: String, player: Player, api: Api, on_status: Arc<dyn Fn(Status) + Send + Sync>, rx: mpsc::Receiver<Command>) {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let key = derive_key(&code);
        let id = room_id(&key);
        let base = format!("yandex-music-mod/room/v4/{id}");
        let (outgoing, incoming) = match role {
            Role::Host => (format!("{base}/host"), format!("{base}/guest")),
            Role::Guest => (format!("{base}/guest"), format!("{base}/host")),
        };
        let uid = uuid();
        let mut options = MqttOptions::new(format!("ym-{}", hex(&rand_bytes::<12>())), BROKER, PORT);
        options
            .set_credentials(USER, PASS)
            .set_keep_alive(KEEPALIVE)
            .set_clean_session(true)
            .set_transport(mqtt_transport());
        let (client, mut connection) = Client::new(options, 32);
        let _ = client.subscribe(incoming.clone(), QoS::AtLeastOnce);
        let (mqtt_tx, mqtt_rx) = mpsc::channel();
        let _ = thread::Builder::new().name("room-mqtt".into()).spawn(move || {
            for ev in connection.iter() {
                let err = ev.is_err();
                if mqtt_tx.send(ev).is_err() {
                    break;
                }
                if err {
                    thread::sleep(Duration::from_millis(400));
                }
            }
        });
        let mut s = Self {
            role,
            uid,
            code,
            key,
            outgoing,
            incoming,
            client,
            player,
            api,
            on_status,
            online: false,
            connected: false,
            count: 1,
            max_count: DEFAULT_LIMIT,
            next_guest_num: 1,
            permissions: Permissions::default(),
            guest_role: GuestRole::Listener,
            last_message: String::new(),
            host_uid: None,
            leader: String::new(),
            revision: 0,
            sequence: 0,
            host_seq: 0,
            last_host_seq: 0,
            guests: HashMap::new(),
            remote: None,
            latest: None,
            last_broadcast: None,
            last_seen: Instant::now(),
            last_hello: Instant::now() - Duration::from_secs(2),
            last_request: None,
            last_command: 0,
            last_control: Instant::now() - Duration::from_secs(1),
            choosing: 0,
            choice_id: 0,
            pending_choice: None,
            controlling: false,
            applying: false,
            expecting: None,
            initial_seek: false,
            verify_sync_at: None,
            last_auto_seek: Instant::now() - Duration::from_secs(5),
            play_sync_until: Instant::now() - Duration::from_secs(5),
            drift_hits: 0,
            control_grace_until: Instant::now() - Duration::from_secs(5),
            one_way_latency: 0.08,
            failed_track: None,
            retry_at: Instant::now(),
            reported_waiting: false,
            closed: false,
        };
        if role == Role::Host {
            s.leader = s.uid.clone();
            s.host_uid = Some(s.uid.clone());
        }
        s.report(Phase::Preparing, if role == Role::Host { "Подключаемся к релею…" } else { "Ищем комнату по коду…" });
        loop {
            while let Ok(cmd) = rx.try_recv() {
                match cmd {
                    Command::Control(c) => s.control(c),
                    Command::SetPermissions(p) => s.set_permissions(p),
                    Command::SetGuestRole(id, role) => s.set_guest_role(&id, role),
                    Command::SetMaxCount(n) => s.set_max_count(n),
                    Command::Close => {
                        s.close("Сеанс завершён.");
                        return;
                    }
                }
            }
            match mqtt_rx.recv_timeout(Duration::from_millis(50)) {
                Ok(Ok(Event::Incoming(Packet::ConnAck(_)))) => {
                    crate::config::log("комната: CONNACK получен");
                    s.online = true;
                    s.last_seen = Instant::now();
                    let _ = s.client.subscribe(s.incoming.clone(), QoS::AtLeastOnce);
                    if s.role == Role::Host && !s.connected && !s.reported_waiting {
                        s.reported_waiting = true;
                        s.report(Phase::Waiting, &format!("Отправьте код друзьям. В комнате до {} участников.", s.max_count));
                    } else if s.role == Role::Guest && s.host_uid.is_none() {
                        s.report(Phase::Preparing, "Ищем комнату по коду…");
                    } else if s.connected {
                        s.report(Phase::Connected, "Связь с релеем восстановлена.");
                    }
                    s.tick();
                }
                Ok(Ok(Event::Incoming(Packet::Publish(p)))) => {
                    if p.topic == s.incoming && !p.retain {
                        if let Some(plain) = open(&s.key, &s.incoming, &p.payload) {
                            if let Ok(v) = serde_json::from_slice::<Value>(&plain) {
                                s.handle_message(v);
                            }
                        }
                    }
                }
                Ok(Ok(_)) => {}
                Ok(Err(e)) => {
                    crate::config::log(format!("комната mqtt: {e}"));
                    let was_online = s.online;
                    s.online = false;
                    if was_online {
                        s.last_seen = Instant::now();
                    }
                    if s.connected {
                        s.report(Phase::Preparing, "Связь с релеем прервалась. Переподключаемся…");
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            s.tick();
            if s.closed {
                break;
            }
        }
    }

    fn current_phase(&self) -> Phase {
        if self.closed {
            Phase::Closed
        } else if self.connected {
            Phase::Connected
        } else if self.reported_waiting {
            Phase::Waiting
        } else {
            Phase::Preparing
        }
    }

    fn guest_list(&self) -> Vec<GuestInfo> {
        let mut list: Vec<(&String, &Guest)> = self.guests.iter().collect();
        list.sort_by_key(|(_, g)| g.num);
        list.into_iter()
            .map(|(id, g)| GuestInfo {
                id: id.clone(),
                label: format!("Участник {}", g.num),
                role: g.role,
            })
            .collect()
    }

    fn report(&mut self, phase: Phase, message: &str) {
        self.last_message = message.to_string();
        (self.on_status)(Status {
            phase,
            message: message.to_string(),
            count: self.count,
            max_count: self.max_count,
            code: display_code(&self.code),
            host: self.role == Role::Host,
            leader: !self.leader.is_empty() && self.leader == self.uid,
            permissions: self.permissions,
            guest_role: self.guest_role,
            guests: if self.role == Role::Host { self.guest_list() } else { Vec::new() },
        });
    }

    fn report_current(&mut self) {
        let phase = self.current_phase();
        let msg = self.last_message.clone();
        self.report(phase, &msg);
    }

    fn guest_can_switch(&self, uid: &str) -> bool {
        self.guests.get(uid).is_some_and(|g| self.permissions.allows_action(g.role, "next"))
    }

    fn guest_allowed(&self, uid: &str, action: &str) -> bool {
        self.guests.get(uid).is_some_and(|g| self.permissions.allows_action(g.role, action))
    }

    fn can_control(&self, c: Control) -> bool {
        self.role == Role::Host || self.permissions.allows_control(self.guest_role, c)
    }

    fn send_push(&mut self, to: Option<String>, role: Option<GuestRole>) {
        if self.role != Role::Host || !self.online {
            return;
        }
        let snap = self.state_for_guest();
        if to.is_none() {
            if let Some(cur) = &snap {
                self.last_broadcast = Some((cur.clone(), Instant::now()));
            }
        }
        self.host_seq += 1;
        let mut out = serde_json::Map::new();
        out.insert("type".into(), json!("push"));
        out.insert("hostSeq".into(), json!(self.host_seq));
        out.insert("leader".into(), json!(self.leader));
        out.insert("revision".into(), json!(self.revision));
        out.insert("count".into(), json!(self.count));
        out.insert("maxCount".into(), json!(self.max_count));
        out.insert("perms".into(), self.permissions.to_json());
        if let Some(r) = role {
            out.insert("role".into(), json!(r.as_str()));
        }
        out.insert("snapshot".into(), snap.as_ref().map(Self::snapshot_json).unwrap_or(Value::Null));
        let _ = self.send(Value::Object(out), to);
    }

    fn set_permissions(&mut self, perms: Permissions) {
        if self.role != Role::Host || self.permissions == perms {
            return;
        }
        self.permissions = perms;
        if self.leader != self.uid && !self.guest_can_switch(&self.leader) {
            self.set_leader(self.uid.clone(), self.revision + 1);
            self.remote = None;
        }
        self.send_push(None, None);
        self.report_current();
    }

    fn set_guest_role(&mut self, guest_id: &str, role: GuestRole) {
        if self.role != Role::Host {
            return;
        }
        let Some(g) = self.guests.get_mut(guest_id) else { return };
        if g.role == role {
            return;
        }
        g.role = role;
        if self.leader == guest_id && !self.guest_can_switch(guest_id) {
            self.set_leader(self.uid.clone(), self.revision + 1);
            self.remote = None;
        }
        self.send_push(Some(guest_id.to_string()), Some(role));
        self.report_current();
    }

    fn maybe_broadcast(&mut self) {
        if self.role != Role::Host || !self.connected || self.guests.is_empty() {
            return;
        }
        let Some(cur) = self.state_for_guest() else { return };
        let changed = match &self.last_broadcast {
            None => true,
            Some((prev, prev_at)) => {
                if prev.track != cur.track || prev.playing != cur.playing {
                    true
                } else {
                    let expected = prev.position + if prev.playing { prev_at.elapsed().as_secs_f32() * prev.speed } else { 0.0 };
                    (expected - cur.position).abs() > 0.65
                }
            }
        };
        if !changed {
            return;
        }
        self.send_push(None, None);
    }

    fn set_max_count(&mut self, max_count: usize) {
        if self.role != Role::Host {
            return;
        }
        let clamped = max_count.clamp(2, MAX_LIMIT).max(self.count);
        if self.max_count == clamped {
            return;
        }
        self.max_count = clamped;
        self.send_push(None, None);
        if !self.connected && self.reported_waiting {
            let msg = format!("Отправьте код друзьям. В комнате до {} участников.", self.max_count);
            self.report(Phase::Waiting, &msg);
        } else {
            self.report_current();
        }
    }

    fn send(&self, mut msg: Value, to: Option<String>) -> bool {
        if !self.online {
            return false;
        }
        if let Some(obj) = msg.as_object_mut() {
            obj.insert("from".into(), json!(self.uid));
            obj.insert("to".into(), to.map_or(Value::Null, |t| json!(t)));
        }
        let Ok(plain) = serde_json::to_vec(&msg) else { return false };
        if plain.len() > MAX_MESSAGE {
            return false;
        }
        let Some(packet) = seal(&self.key, &self.outgoing, &plain) else { return false };
        let mtype = msg.get("type").and_then(Value::as_str);
        let urgent = matches!(mtype, Some("control" | "bye" | "push"));
        self.client
            .publish(self.outgoing.clone(), if urgent { QoS::AtLeastOnce } else { QoS::AtMostOnce }, false, packet)
            .is_ok()
    }

    fn read_snapshot(&self) -> Option<Snapshot> {
        snapshot_from_player(&self.player).filter(snapshot_valid)
    }

    fn set_leader(&mut self, next: String, epoch: u64) {
        if self.leader == next && self.revision == epoch {
            return;
        }
        self.leader = next;
        self.revision = epoch;
        self.latest = None;
        self.pending_choice = None;
    }

    fn accept_snapshot(&mut self, snap: Snapshot, latency: f32) {
        self.remote = Some(Remote { state: snap.clone(), received_at: Instant::now(), latency });
        if self.leader == self.uid {
            return;
        }
        self.latest = Some((snap, Instant::now(), latency));
    }

    fn state_for_guest(&self) -> Option<Snapshot> {
        if self.leader == self.uid {
            return self.read_snapshot();
        }
        let remote = self.remote.as_ref()?;
        if !remote.state.playing {
            return Some(remote.state.clone());
        }
        let elapsed = remote.received_at.elapsed().as_secs_f32() + remote.latency;
        let mut s = remote.state.clone();
        s.position = (s.position + elapsed.max(0.0) * s.speed).min(86400.0);
        Some(s)
    }

    fn begin_sync(&mut self) {
        self.connected = true;
        if self.role == Role::Host {
            self.report(Phase::Connected, "Комната подключена. Включите любой трек.");
        } else {
            self.report(Phase::Connected, "Подключено к комнате.");
        }
    }

    fn run_control(&mut self, action: Control, position: Option<f32>) {
        if self.controlling || self.last_control.elapsed() < Duration::from_millis(200) {
            return;
        }
        self.controlling = true;
        self.last_control = Instant::now();
        match action {
            Control::Next => self.player.send(Cmd::Next),
            Control::Previous => self.player.send(Cmd::Prev),
            Control::Seek(p) => {
                let _ = self.player.seek(p);
            }
            Control::Toggle => self.player.send(Cmd::PlayPause),
            Control::Pause => self.player.send(Cmd::Pause),
            Control::Play => self.player.send(Cmd::Resume),
        }
        let _ = position;
        self.controlling = false;
    }

    fn forward_control(&mut self, action: Control, position: Option<f32>) {
        if self.leader == self.uid {
            self.run_control(action, position);
            return;
        }
        let seq = {
            self.sequence += 1;
            self.sequence
        };
        let mut obj = serde_json::Map::new();
        obj.insert("type".into(), json!("control"));
        obj.insert("action".into(), json!(action_name(action)));
        obj.insert("seq".into(), json!(seq));
        obj.insert("revision".into(), json!(self.revision));
        if let Some(p) = position {
            obj.insert("position".into(), json!(p));
        }
        let _ = self.send(Value::Object(obj), Some(self.leader.clone()));
    }

    fn control(&mut self, c: Control) {
        if !self.online || !self.connected {
            return;
        }
        let (action, position) = match c {
            Control::Seek(p) => ("seek", Some(p)),
            other => (action_name(other), None),
        };
        if !control_valid(action, position) || !self.can_control(c) {
            return;
        }
        if self.leader == self.uid || self.pending_choice.is_some() {
            self.run_control(c, position);
            return;
        }
        if self.role == Role::Host {
            self.forward_control(c, position);
            return;
        }
        if matches!(c, Control::Play | Control::Toggle) && self.remote.is_none() && self.read_snapshot().is_some() && self.pending_choice.is_none() {
            let snap = self.read_snapshot().unwrap();
            self.choice_id += 1;
            self.pending_choice = Some(PendingChoice { seq: self.choice_id, snapshot: snap });
            self.sequence += 1;
            let seq = self.sequence;
            self.send(json!({ "type": "poll", "seq": seq, "revision": self.revision, "snapshot": self.state_for_guest().map(|s| Self::snapshot_json(&s)).unwrap_or(Value::Null), "choice": { "seq": self.pending_choice.as_ref().unwrap().seq, "snapshot": Self::snapshot_json(&self.pending_choice.as_ref().unwrap().snapshot) } }), self.host_uid.clone());
            self.last_request = Some(LastRequest { seq, sent_at: Instant::now(), replied: false });
            return;
        }
        self.sequence += 1;
        let seq = self.sequence;
        let mut obj = serde_json::Map::new();
        obj.insert("type".into(), json!("control"));
        obj.insert("action".into(), json!(action));
        obj.insert("seq".into(), json!(seq));
        obj.insert("revision".into(), json!(self.revision));
        if let Some(p) = position {
            obj.insert("position".into(), json!(p));
        }
        let _ = self.send(Value::Object(obj), self.host_uid.clone());
        if matches!(c, Control::Play | Control::Pause | Control::Toggle | Control::Seek(_)) {
            self.control_grace_until = Instant::now() + Duration::from_millis(450);
            if matches!(c, Control::Play | Control::Toggle) {
                self.verify_sync_at = Some(Instant::now() + Duration::from_millis(600));
            }
            self.run_control(c, position);
        }
    }

    fn apply_latest(&mut self) {
        if self.applying || self.choosing > 0 || self.pending_choice.is_some() || !self.connected || self.leader == self.uid {
            return;
        }
        let Some((snap, received_at, latency)) = self.latest.take() else { return };
        self.applying = true;
        self.apply_snapshot(&snap, received_at, latency);
        self.applying = false;
    }

    fn target_position(snap: &Snapshot, received_at: Instant, latency: f32) -> f32 {
        let output_offset = if cfg!(target_os = "android") { 0.18 } else { 0.03 };
        let elapsed = received_at.elapsed().as_secs_f32() + latency.max(0.0);
        snap.position + if snap.playing { (elapsed.max(0.0) + output_offset) * snap.speed } else { 0.0 }
    }

    fn apply_snapshot(&mut self, snap: &Snapshot, received_at: Instant, latency: f32) {
        let target = Self::target_position(snap, received_at, latency);
        let cur = self.player.state();
        let cur_pos = live_position(&cur);
        let cur_key = cur.track.as_ref().map(Track::full_id);
        let same = cur_key.as_deref().is_some_and(|k| same_track(k, &snap.track));
        if !same {
            if self.expecting.as_deref() == Some(snap.track.as_str()) {
                self.latest = Some((snap.clone(), received_at, latency));
                return;
            }
            if self.failed_track.as_deref() == Some(snap.track.as_str()) && Instant::now() < self.retry_at {
                self.latest = Some((snap.clone(), received_at, latency));
                return;
            }
            self.expecting = Some(snap.track.clone());
            let ids = vec![snap.track.clone()];
            let mut tracks = self.api.tracks(&ids).ok().unwrap_or_default();
            if tracks.is_empty() {
                let id = snap.track.split(':').next().unwrap_or("");
                tracks = self.api.tracks(&[id.to_string()]).ok().unwrap_or_default();
            }
            let fetched = if tracks.is_empty() { None } else { Some(tracks) };
            if let Some(mut tracks) = fetched {
                if !tracks.is_empty() {
                    let track = tracks.remove(0);
                    self.failed_track = None;
                    self.player.send(Cmd::PlayList {
                        source: Source::List { kind: ListKind::Tracks, id: snap.track.clone(), title: track.title.clone() },
                        tracks: vec![track],
                        start: 0,
                        after: After::Wave(Source::Wave),
                    });
                    self.initial_seek = true;
                    self.latest = Some((snap.clone(), received_at, latency));
                    self.report(Phase::Connected, "Загружаем трек из комнаты…");
                    return;
                }
            }
            self.expecting = None;
            self.failed_track = Some(snap.track.clone());
            self.retry_at = Instant::now() + Duration::from_secs(3);
            self.report(Phase::Connected, "Не удалось открыть этот трек. Проверим его ещё раз.");
            self.latest = Some((snap.clone(), received_at, latency));
            return;
        }
        self.expecting = None;
        self.failed_track = None;
        if cur.loading || cur.duration <= 0.0 {
            self.latest = Some((snap.clone(), received_at, latency));
            return;
        }
        if self.last_message == "Загружаем трек из комнаты…" {
            self.report(Phase::Connected, "Подключено к комнате.");
        }
        let resuming = snap.playing && !cur.playing;
        let seek_lead = if cfg!(target_os = "android") { 0.14 } else { 0.04 };
        if self.initial_seek {
            self.initial_seek = false;
            self.drift_hits = 0;
            if (cur_pos - target).abs() > 0.14 {
                let dest = target + if snap.playing { seek_lead } else { 0.0 };
                let _ = self.player.seek(dest.min(86400.0));
                self.last_auto_seek = Instant::now();
            }
            if snap.playing {
                self.verify_sync_at = Some(Instant::now() + Duration::from_millis(500));
            }
        } else if resuming {
            self.drift_hits = 0;
            if (cur_pos - target).abs() > 0.06 {
                let _ = self.player.seek((target + seek_lead).min(86400.0));
                self.last_auto_seek = Instant::now();
            }
            self.verify_sync_at = Some(Instant::now() + Duration::from_millis(500));
        } else if !snap.playing {
            self.drift_hits = 0;
            self.verify_sync_at = None;
            if cur.playing {
                self.player.send(Cmd::Pause);
                self.play_sync_until = Instant::now() + Duration::from_millis(250);
            }
            if (cur_pos - target).abs() > 0.08 {
                let _ = self.player.seek(target.min(86400.0));
                self.last_auto_seek = Instant::now();
            }
        } else if (cur_pos - target).abs() > 0.65 {
            if self.last_auto_seek.elapsed() >= Duration::from_millis(6000) {
                self.drift_hits = self.drift_hits.saturating_add(1);
                if self.drift_hits >= 5 {
                    self.drift_hits = 0;
                    let _ = self.player.seek(target.min(86400.0));
                    self.last_auto_seek = Instant::now();
                }
            }
        } else {
            self.drift_hits = 0;
        }
        if Instant::now() >= self.play_sync_until {
            if snap.playing && !cur.playing {
                self.player.send(Cmd::Resume);
                self.play_sync_until = Instant::now() + Duration::from_millis(250);
            } else if !snap.playing && cur.playing {
                self.player.send(Cmd::Pause);
                self.play_sync_until = Instant::now() + Duration::from_millis(250);
            }
        }
    }

    fn snapshot_json(s: &Snapshot) -> Value {
        json!({ "track": s.track, "position": s.position, "playing": s.playing, "speed": s.speed })
    }

    fn parse_snapshot(v: &Value) -> Option<Snapshot> {
        let track = v.get("track")?.as_str()?.to_string();
        let position = v.get("position")?.as_f64()? as f32;
        let playing = v.get("playing")?.as_bool()?;
        let speed = v.get("speed")?.as_f64().unwrap_or(1.0) as f32;
        let s = Snapshot { track, position, playing, speed };
        snapshot_valid(&s).then_some(s)
    }

    fn remove_guest(&mut self, guest: &str) {
        self.guests.remove(guest);
        self.count = self.guests.len() + 1;
        if self.leader == guest {
            self.set_leader(self.uid.clone(), self.revision + 1);
            self.remote = None;
        }
        if self.count > 1 {
            self.report(Phase::Connected, "Один участник вышел. Комната открыта.");
        } else {
            self.report(Phase::Waiting, "Все участники вышли. Отправьте код друзьям.");
        }
    }

    fn receive_host(&mut self, msg: Value) {
        let Some(from) = msg.get("from").and_then(Value::as_str).map(String::from) else { return };
        let mtype = msg.get("type").and_then(Value::as_str).unwrap_or("");
        let to = msg.get("to").and_then(Value::as_str).map(String::from);
        let now = Instant::now();
        if mtype == "hello" && to.is_none() {
            if !self.guests.contains_key(&from) {
                if self.guests.len() >= self.max_count.saturating_sub(1) {
                    let _ = self.send(json!({ "type": "busy" }), Some(from));
                    return;
                }
                let num = self.next_guest_num;
                self.next_guest_num += 1;
                self.guests.insert(from.clone(), Guest { num, role: GuestRole::Listener, seen: now, poll: 0, command: 0, choice: 0 });
                self.count = self.guests.len() + 1;
                if self.connected {
                    self.report(Phase::Connected, "Подключился ещё один участник.");
                } else {
                    self.report_current();
                }
            }
            let role = self.guests.get(&from).map(|g| g.role).unwrap_or(GuestRole::Listener);
            let _ = self.send(json!({
                "type": "welcome",
                "count": self.count,
                "maxCount": self.max_count,
                "perms": self.permissions.to_json(),
                "role": role.as_str()
            }), Some(from));
            return;
        }
        if !self.guests.contains_key(&from) || to.as_deref() != Some(self.uid.as_str()) {
            return;
        }
        match mtype {
            "bye" => self.remove_guest(&from),
            "control" => {
                let seq = msg.get("seq").and_then(Value::as_u64).unwrap_or(0);
                let revision = msg.get("revision").and_then(Value::as_u64).unwrap_or(u64::MAX);
                let action = msg.get("action").and_then(Value::as_str).unwrap_or("");
                let position = msg.get("position").and_then(Value::as_f64).map(|p| p as f32);
                if revision == self.revision
                    && seq > self.guests.get(&from).map(|g| g.command).unwrap_or(0)
                    && control_valid(action, position)
                    && self.guest_allowed(&from, action)
                {
                    if let Some(g) = self.guests.get_mut(&from) { g.command = seq; }
                    if self.leader != from {
                        let c = match action {
                            "next" => Control::Next,
                            "previous" => Control::Previous,
                            "play" => Control::Play,
                            "pause" => Control::Pause,
                            "toggle" => Control::Toggle,
                            "seek" => Control::Seek(position.unwrap_or(0.0)),
                            _ => return,
                        };
                        self.forward_control(c, position);
                    }
                }
            }
            "poll" => {
                let seq = msg.get("seq").and_then(Value::as_u64).unwrap_or(0);
                if seq == 0 || seq <= self.guests.get(&from).map(|g| g.poll).unwrap_or(0) {
                    return;
                }
                if let Some(g) = self.guests.get_mut(&from) {
                    g.poll = seq;
                    g.seen = now;
                }
                if !self.connected {
                    self.begin_sync();
                }
                let mut choice_ack = self.guests.get(&from).map(|g| g.choice).unwrap_or(0);
                if let Some(choice) = msg.get("choice") {
                    let cseq = choice.get("seq").and_then(Value::as_u64).unwrap_or(0);
                    if cseq > self.guests.get(&from).map(|g| g.choice).unwrap_or(0) {
                        if let Some(g) = self.guests.get_mut(&from) { g.choice = cseq; }
                        choice_ack = cseq;
                        if self.guest_can_switch(&from) {
                            if let Some(snap) = choice.get("snapshot").and_then(Self::parse_snapshot) {
                                self.set_leader(from.clone(), self.revision + 1);
                                self.accept_snapshot(snap, 0.0);
                            }
                        }
                    }
                } else if self.leader == from && msg.get("revision").and_then(Value::as_u64) == Some(self.revision) {
                    if let Some(snap) = msg.get("snapshot").and_then(Self::parse_snapshot) {
                        self.accept_snapshot(snap, 0.0);
                    }
                }
                let guest_role = self.guests.get(&from).map(|g| g.role).unwrap_or(GuestRole::Listener);
                let snapshot = self.state_for_guest().map(|s| Self::snapshot_json(&s)).unwrap_or(Value::Null);
                self.host_seq += 1;
                let mut out = serde_json::Map::new();
                out.insert("type".into(), json!("state"));
                out.insert("seq".into(), json!(seq));
                out.insert("hostSeq".into(), json!(self.host_seq));
                out.insert("leader".into(), json!(self.leader));
                out.insert("revision".into(), json!(self.revision));
                out.insert("count".into(), json!(self.count));
                out.insert("maxCount".into(), json!(self.max_count));
                out.insert("perms".into(), self.permissions.to_json());
                out.insert("role".into(), json!(guest_role.as_str()));
                out.insert("choiceAck".into(), json!(choice_ack));
                out.insert("snapshot".into(), snapshot);
                let _ = self.send(Value::Object(out), Some(from));
            }
            _ => {}
        }
    }

    fn apply_room_meta(&mut self, msg: &Value, leader: &str, revision: u64) {
        let previous = self.count;
        let prev_max = self.max_count;
        let prev_perms = self.permissions;
        let prev_role = self.guest_role;
        self.max_count = msg.get("maxCount").and_then(Value::as_u64).unwrap_or(self.max_count as u64).clamp(2, MAX_LIMIT as u64) as usize;
        self.count = msg.get("count").and_then(Value::as_u64).unwrap_or(self.count as u64).clamp(2, self.max_count as u64) as usize;
        if let Some(p) = msg.get("perms").and_then(Permissions::from_json) {
            self.permissions = p;
        }
        if let Some(r) = msg.get("role").and_then(Value::as_str).and_then(GuestRole::parse) {
            self.guest_role = r;
        }
        if revision > self.revision {
            self.last_host_seq = 0;
        }
        self.set_leader(leader.to_string(), revision);
        if self.count != previous
            || self.max_count != prev_max
            || self.permissions != prev_perms
            || self.guest_role != prev_role
            || self.leader == self.uid
        {
            let text = if self.leader == self.uid {
                "Другие участники следуют за вашим плеером."
            } else if self.guest_role != prev_role {
                if self.guest_role == GuestRole::Dj { "Вам выдана роль диджея." } else { "Ваша роль изменена на слушателя." }
            } else if self.permissions != prev_perms {
                "Права доступа в комнате обновлены."
            } else {
                "Состав комнаты изменился."
            };
            self.report(Phase::Connected, text);
        }
    }

    fn receive_guest(&mut self, msg: Value) {
        let Some(from) = msg.get("from").and_then(Value::as_str).map(String::from) else { return };
        let mtype = msg.get("type").and_then(Value::as_str).unwrap_or("");
        let to = msg.get("to").and_then(Value::as_str).map(String::from);
        if let Some(host) = &self.host_uid {
            if &from != host {
                return;
            }
        }
        if mtype == "bye" && self.host_uid.is_some() && to.is_none() {
            self.close("Ведущий завершил сеанс.");
            return;
        }
        if to.as_deref() != Some(self.uid.as_str())
            && !(mtype == "welcome" && self.host_uid.is_none() && to.is_none())
            && !(mtype == "push" && self.host_uid.is_some() && to.is_none())
        {
            return;
        }
        match mtype {
            "busy" => self.close("Комната заполнена."),
            "welcome" if self.host_uid.is_none() => {
                self.host_uid = Some(from.clone());
                self.leader = from;
                self.max_count = msg.get("maxCount").and_then(Value::as_u64).unwrap_or(DEFAULT_LIMIT as u64).clamp(2, MAX_LIMIT as u64) as usize;
                self.count = msg.get("count").and_then(Value::as_u64).unwrap_or(2).clamp(2, self.max_count as u64) as usize;
                if let Some(p) = msg.get("perms").and_then(Permissions::from_json) {
                    self.permissions = p;
                }
                if let Some(r) = msg.get("role").and_then(Value::as_str).and_then(GuestRole::parse) {
                    self.guest_role = r;
                }
                self.last_seen = Instant::now();
                self.begin_sync();
                self.poll_guest();
            }
            "control" if self.leader == self.uid && self.pending_choice.is_none() => {
                let seq = msg.get("seq").and_then(Value::as_u64).unwrap_or(0);
                let revision = msg.get("revision").and_then(Value::as_u64).unwrap_or(u64::MAX);
                let action = msg.get("action").and_then(Value::as_str).unwrap_or("");
                let position = msg.get("position").and_then(Value::as_f64).map(|p| p as f32);
                if revision == self.revision && seq > self.last_command && control_valid(action, position) {
                    self.last_command = seq;
                    let c = match action {
                        "next" => Control::Next,
                        "previous" => Control::Previous,
                        "play" => Control::Play,
                        "pause" => Control::Pause,
                        "toggle" => Control::Toggle,
                        "seek" => Control::Seek(position.unwrap_or(0.0)),
                        _ => return,
                    };
                    self.run_control(c, position);
                }
            }
            "push" => {
                let leader = msg.get("leader").and_then(Value::as_str).unwrap_or("");
                let revision = msg.get("revision").and_then(Value::as_u64).unwrap_or(0);
                if leader.is_empty() || revision < self.revision {
                    return;
                }
                let snap_value = msg.get("snapshot");
                let snapshot = match snap_value {
                    Some(Value::Null) | None => None,
                    Some(v) => Self::parse_snapshot(v),
                };
                if snap_value.is_some_and(|v| !v.is_null()) && snapshot.is_none() {
                    return;
                }
                self.last_seen = Instant::now();
                if let Some(r) = self.last_request.as_mut() { r.replied = true; }
                let host_seq = msg.get("hostSeq").and_then(Value::as_u64).unwrap_or(0);
                if host_seq > 0 {
                    if host_seq < self.last_host_seq {
                        return;
                    }
                    self.last_host_seq = host_seq;
                }
                self.apply_room_meta(&msg, leader, revision);
                if Instant::now() < self.control_grace_until {
                    return;
                }
                if let Some(snap) = snapshot {
                    let lat = self.one_way_latency;
                    self.accept_snapshot(snap, lat);
                    self.apply_latest();
                }
            }
            "state" => {
                let Some(req) = &self.last_request else { return };
                let seq = msg.get("seq").and_then(Value::as_u64).unwrap_or(0);
                if seq != req.seq || req.replied {
                    return;
                }
                let leader = msg.get("leader").and_then(Value::as_str).unwrap_or("");
                let revision = msg.get("revision").and_then(Value::as_u64).unwrap_or(0);
                if leader.is_empty() || revision < self.revision {
                    return;
                }
                let snap_value = msg.get("snapshot");
                let snapshot = match snap_value {
                    Some(Value::Null) => None,
                    Some(v) => Self::parse_snapshot(v),
                    None => return,
                };
                if snap_value.is_some_and(|v| !v.is_null()) && snapshot.is_none() {
                    return;
                }
                self.last_seen = Instant::now();
                if let Some(r) = self.last_request.as_mut() { r.replied = true; }
                let host_seq = msg.get("hostSeq").and_then(Value::as_u64).unwrap_or(0);
                if host_seq > 0 && host_seq < self.last_host_seq {
                    return;
                }
                if host_seq > 0 {
                    self.last_host_seq = host_seq;
                }
                let choice_ack = msg.get("choiceAck").and_then(Value::as_u64).unwrap_or(0);
                if let Some(p) = &self.pending_choice {
                    if choice_ack == p.seq {
                        self.pending_choice = None;
                    }
                }
                self.apply_room_meta(&msg, leader, revision);
                if Instant::now() < self.control_grace_until {
                    return;
                }
                match snapshot {
                    Some(snap) => {
                        let rtt = self.last_request.as_ref().map(|r| r.sent_at.elapsed().as_secs_f32()).unwrap_or(0.16);
                        let sample = (rtt * 0.5).min(0.5);
                        if sample < self.one_way_latency {
                            self.one_way_latency = self.one_way_latency * 0.5 + sample * 0.5;
                        } else {
                            self.one_way_latency = self.one_way_latency * 0.85 + sample * 0.15;
                        }
                        self.accept_snapshot(snap, self.one_way_latency);
                    }
                    None => {
                        self.remote = None;
                        self.latest = None;
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_message(&mut self, msg: Value) {
        let Some(from) = msg.get("from").and_then(Value::as_str) else { return };
        if from.len() != 36 || !from.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
            return;
        }
        match self.role {
            Role::Host => self.receive_host(msg),
            Role::Guest => self.receive_guest(msg),
        }
    }

    fn poll_guest(&mut self) {
        if self.host_uid.is_none() {
            return;
        }
        if let Some(req) = &self.last_request {
            if (!req.replied && req.sent_at.elapsed() < Duration::from_millis(1500))
                || (req.replied && req.sent_at.elapsed() < Duration::from_millis(400))
            {
                return;
            }
        }
        self.sequence += 1;
        let seq = self.sequence;
        let snapshot = if self.leader == self.uid || self.pending_choice.is_some() {
            self.read_snapshot().map(|s| Self::snapshot_json(&s)).unwrap_or(Value::Null)
        } else {
            Value::Null
        };
        let choice = self.pending_choice.as_ref().map(|p| json!({ "seq": p.seq, "snapshot": Self::snapshot_json(&p.snapshot) }));
        let mut obj = serde_json::Map::new();
        obj.insert("type".into(), json!("poll"));
        obj.insert("seq".into(), json!(seq));
        obj.insert("revision".into(), json!(self.revision));
        obj.insert("snapshot".into(), snapshot);
        if let Some(c) = choice { obj.insert("choice".into(), c); }
        self.send(Value::Object(obj), self.host_uid.clone());
        self.last_request = Some(LastRequest { seq, sent_at: Instant::now(), replied: false });
    }

    fn tick(&mut self) {
        if self.closed {
            return;
        }
        if !self.online {
            if self.last_seen.elapsed() > TIMEOUT {
                self.close("Релей недоступен. Проверьте интернет и попробуйте ещё раз.");
            }
            return;
        }
        let now = Instant::now();
        if self.role == Role::Host {
            let stale: Vec<String> = self.guests.iter().filter(|(_, g)| now.duration_since(g.seen) > TIMEOUT).map(|(id, _)| id.clone()).collect();
            for id in stale { self.remove_guest(&id); }
            self.maybe_broadcast();
        } else {
            if now.duration_since(self.last_seen) > TIMEOUT {
                self.close(if self.connected { "Связь с комнатой прервалась. Подключитесь снова." } else { "Комната не ответила. Проверьте код и версию." });
                return;
            }
            if self.host_uid.is_none() {
                if now.duration_since(self.last_hello) >= Duration::from_secs(1) {
                    self.last_hello = now;
                    let _ = self.send(json!({ "type": "hello" }), None);
                }
                return;
            }
            self.poll_guest();
        }
        self.apply_latest();
        self.verify_post_start_sync();
    }

    fn verify_post_start_sync(&mut self) {
        let Some(at) = self.verify_sync_at else { return };
        if Instant::now() < at {
            return;
        }
        self.verify_sync_at = None;
        if self.applying || self.choosing > 0 || self.pending_choice.is_some() || !self.connected || self.leader == self.uid {
            return;
        }
        let Some(remote) = &self.remote else { return };
        if !remote.state.playing {
            return;
        }
        let cur = self.player.state();
        if !cur.playing {
            return;
        }
        let Some(cur_key) = cur.track.as_ref().map(Track::full_id) else { return };
        if !same_track(&cur_key, &remote.state.track) {
            return;
        }
        let target = Self::target_position(&remote.state, remote.received_at, remote.latency);
        let cur_pos = live_position(&cur);
        let seek_lead = if cfg!(target_os = "android") { 0.10 } else { 0.03 };
        if (cur_pos - target).abs() > 0.08 && self.last_auto_seek.elapsed() >= Duration::from_millis(450) {
            let _ = self.player.seek((target + seek_lead).min(86400.0));
            self.last_auto_seek = Instant::now();
        }
    }

    fn close(&mut self, message: &str) {
        if self.closed {
            return;
        }
        self.closed = true;
        if self.connected {
            if self.role == Role::Host {
                let _ = self.send(json!({ "type": "bye" }), None);
            } else {
                let _ = self.send(json!({ "type": "bye" }), self.host_uid.clone());
            }
        }
        let _ = self.client.disconnect();
        self.report(Phase::Closed, message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissions_and_roles_enforce_actions() {
        let restricted = Permissions { can_switch: false, can_seek: false, can_pause: true };
        assert!(restricted.allows_action(GuestRole::Listener, "toggle"));
        assert!(restricted.allows_action(GuestRole::Listener, "pause"));
        assert!(restricted.allows_action(GuestRole::Listener, "play"));
        assert!(!restricted.allows_action(GuestRole::Listener, "next"));
        assert!(!restricted.allows_action(GuestRole::Listener, "previous"));
        assert!(!restricted.allows_action(GuestRole::Listener, "seek"));

        // Диджей может всё независимо от ограничений для слушателей.
        assert!(restricted.allows_action(GuestRole::Dj, "next"));
        assert!(restricted.allows_action(GuestRole::Dj, "previous"));
        assert!(restricted.allows_action(GuestRole::Dj, "seek"));
        assert!(restricted.allows_action(GuestRole::Dj, "toggle"));
    }

    #[test]
    fn permissions_json_roundtrip() {
        let p = Permissions { can_switch: true, can_seek: false, can_pause: true };
        let parsed = Permissions::from_json(&p.to_json()).unwrap();
        assert_eq!(p, parsed);
        assert_eq!(GuestRole::parse(GuestRole::Dj.as_str()), Some(GuestRole::Dj));
        assert_eq!(GuestRole::parse(GuestRole::Listener.as_str()), Some(GuestRole::Listener));
        assert_eq!(GuestRole::parse("unknown"), None);
    }

    #[test]
    fn room_code_formats_uppercase_with_dashes() {
        assert_eq!(format_room_code("ke0j3sv3sne1"), "KE0J-3SV3-SNE1");
        assert_eq!(format_room_code("ke0j-3"), "KE0J-3");
        assert_eq!(format_room_code("KE0J-"), "KE0J");
        assert_eq!(format_room_code("ab12!@#cd34ef5678"), "AB12-CD34-EF56");
    }

    #[test]
    #[ignore]
    fn room_host_connects_and_waits() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut options = MqttOptions::new(format!("ym-{}", hex(&rand_bytes::<12>())), BROKER, PORT);
        options
            .set_credentials(USER, PASS)
            .set_keep_alive(KEEPALIVE)
            .set_clean_session(true)
            .set_transport(mqtt_transport());
        let (_client, mut connection) = Client::new(options, 32);
        let (tx, rx) = mpsc::channel();
        let _ = thread::spawn(move || {
            for ev in connection.iter() {
                if tx.send(ev).is_err() {
                    break;
                }
            }
        });
        let ev = rx.recv_timeout(Duration::from_secs(5)).expect("mqtt event");
        assert!(matches!(ev, Ok(Event::Incoming(Packet::ConnAck(_)))), "unexpected event: {ev:?}");
    }
}
