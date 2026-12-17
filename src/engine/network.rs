use super::{wire::*, *};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use p256::{
    ecdsa::{signature::Signer, Signature, SigningKey},
    elliptic_curve::rand_core::{OsRng, RngCore},
    SecretKey,
};
use std::collections::HashMap;
fn escape(s: &str) -> String {
    s.bytes()
        .map(|c| {
            if c.is_ascii_alphanumeric() || b"-_.".contains(&c) {
                (c as char).to_string()
            } else {
                format!("%{c:02X}")
            }
        })
        .collect()
}
fn sign(home: &std::path::Path, challenge: &[u8]) -> Result<Vec<u8>> {
    let path = home.join("auth.key");
    let key = match fs::read_to_string(&path) {
        Ok(data) => {
            let fields: Vec<_> = data.trim().split('.').collect();
            if fields.len() != 4 || fields[0] != "idkey" {
                return Err("Clave de identidad inválida".into());
            }
            SecretKey::from_slice(&B64.decode(fields[3])?)?
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => SecretKey::random(&mut OsRng),
        Err(e) => return Err(e.into()),
    };
    let jwk: Value = serde_json::from_str(&key.to_jwk_string())?;
    let (x, y, d) = (strval(&jwk, "x"), strval(&jwk, "y"), strval(&jwk, "d"));
    if !path.exists() {
        fs::write(path, format!("idkey.{x}.{y}.{d}"))?;
    }
    let mut content = W::default();
    content.text(x);
    content.text(y);
    content.raw(challenge);
    let signature: Signature = SigningKey::from(key).sign(&content.0);
    let mut w = W::tag(1);
    w.put(content.0.len() as u16);
    w.raw(&content.0);
    w.raw(&signature.to_bytes());
    Ok(w.0)
}
#[derive(Default)]
pub struct Peer {
    pub channels: u8,
    pub conn: Option<String>,
    pub auth: Option<String>,
    pub player: Option<u16>,
    pub challenge: Vec<u8>,
    pub remote: bool,
    pub candidates: Vec<Value>,
    pub local: Vec<Value>,
    pub sdp: String,
    pub announced: bool,
    pub gathered: bool,
    pub mid: String,
    pub since: Option<Instant>,
}
// Local time and remote time are both expressed in 60 Hz simulation ticks.
// The host echoes the original send timestamp, including its input buffer.
#[derive(Default)]
pub struct MatchClock {
    offset: f64,
    target: f64,
    last: f64,
    samples: std::collections::VecDeque<f64>,
}
impl MatchClock {
    pub fn reset(&mut self, now: f64, tick: u32) {
        let offset = tick as f64 + 4. - now;
        *self = Self {
            offset,
            target: offset,
            last: now,
            ..Self::default()
        };
    }
    pub fn sample(&mut self, frame: f64, sent: f64, now: f64) {
        let offset = frame - sent;
        if !offset.is_finite()
            || !(0.0..=120.).contains(&(now - sent))
            || (offset - self.offset).abs() > 120.
        {
            return;
        }
        if self.samples.len() == 9 {
            self.samples.pop_front();
        }
        self.samples.push_back(offset);
        // Same nine-sample median as before, with no allocation or RTT weighting.
        let mut sorted = [0.; 9];
        let n = self.samples.len();
        sorted[..n].copy_from_slice(self.samples.make_contiguous());
        sorted[..n].sort_unstable_by(f64::total_cmp);
        self.target = sorted[n / 2];
    }
    pub fn lead(&mut self, now: f64, tick: u32) -> f64 {
        let limit = (now - self.last).clamp(0., 6.) * 0.08;
        self.offset += (self.target - self.offset).clamp(-limit, limit);
        self.last = now;
        (now + self.offset - tick as f64).clamp(0., 30.)
    }
}
pub struct Net {
    #[cfg(test)]
    pub relay: Option<Vec<Vec<u8>>>,
    pub io: crate::transport::Transport,
    pub rt: tokio::runtime::Handle,
    pub rx: crossbeam_channel::Receiver<crate::transport::Incoming>,
    pub ready: Option<crate::transport::Incoming>,
    pub peers: HashMap<u64, Peer>,
    pub bans: HashMap<u32, (Option<String>, Option<String>)>,
    pub socket: u64,
    pub client: u64,
    pub reverse: bool,
    pub connected: bool,
    pub url: String,
    pub next_id: u16,
    pub seq: u32,
    pub last_ping: Instant,
    pub probes: std::collections::VecDeque<f64>,
    pub last_sync: u32,
    pub start: Instant,
    pub signal_ready: bool,
    pub expected: Vec<(u32, u32)>,
    pub pending: std::collections::VecDeque<Event>,
    pub predicted: Vec<Event>,
    pub order: u32,
    pub total: u32,
    pub last_data: Instant,
    pub clock: MatchClock,
}
impl Net {
    pub fn new(rt: tokio::runtime::Handle) -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        let now = Instant::now();
        Self {
            #[cfg(test)]
            relay: None,
            io: crate::transport::Transport::new(tx),
            rx,
            ready: None,
            rt,
            peers: HashMap::new(),
            bans: HashMap::new(),
            socket: 1,
            client: 2,
            reverse: false,
            connected: false,
            url: String::new(),
            next_id: 1,
            seq: 0,
            last_ping: now,
            probes: Default::default(),
            last_sync: 0,
            start: now,
            signal_ready: false,
            expected: vec![],
            pending: Default::default(),
            predicted: vec![],
            order: 0,
            total: 0,
            last_data: now,
            clock: MatchClock::default(),
        }
    }
    pub fn call(&mut self, id: u64, op: &str, arg: Value) -> Result<Value> {
        self.rt
            .block_on(self.io.request(json!({"op":op,"id":id,"arg":arg})))
    }
    pub fn ws(&mut self, data: Vec<u8>) -> Result<()> {
        #[cfg(test)]
        if let Some(out) = &mut self.relay {
            out.push(data);
            return Ok(());
        }
        self.call(self.socket, "send", json!(data))?;
        Ok(())
    }
    pub fn send(&mut self, id: u64, index: u8, data: &[u8]) -> Result<()> {
        self.rt.block_on(self.io.send_packet(id, index, data))
    }
    pub fn broadcast(&mut self, index: u8, data: &[u8]) {
        let ids: Vec<_> = self
            .peers
            .iter()
            .filter(|(_, p)| p.player.is_some())
            .map(|(i, _)| *i)
            .collect();
        for id in ids {
            let _ = self.send(id, index, data);
        }
    }
    pub fn peer(&mut self, id: u64, offer: Option<&str>) -> Result<()> {
        self.call(id, "peer", json!({"iceServers":["stun"]}))?;
        for i in 0..3 {
            self.call(id,"channel",json!({"id":i,"label":format!("c{}",i+1),"ordered":i==0,"maxRetransmits":if i==2{Some(0)}else{None}}))?;
        }
        if let Some(sdp) = offer {
            self.call(id, "remote", json!({"type":"offer","sdp":sdp}))?;
        }
        let desc = self.call(
            id,
            if offer.is_some() { "answer" } else { "offer" },
            Value::Null,
        )?;
        let sdp = strval(&desc, "sdp").to_owned();
        let mid = sdp
            .lines()
            .find_map(|s| s.strip_prefix("a=mid:"))
            .unwrap_or("0")
            .to_owned();
        self.call(id, "local", desc)?;
        self.peers.insert(
            id,
            Peer {
                mid,
                remote: offer.is_some(),
                sdp,
                since: Some(Instant::now()),
                ..Default::default()
            },
        );
        Ok(())
    }
    fn signal(&mut self, id: u64, kind: u8, content: &[u8]) -> Result<()> {
        let mut w = W::tag(kind);
        if id >= 100 {
            w.put((id - 100) as u32)
        }
        if !content.is_empty() {
            w.raw(&pack(content)?)
        }
        self.ws(w.0)
    }
    fn ice(&mut self, id: u64, candidate: Value) -> Result<()> {
        if let Some(peer) = self.peers.get_mut(&id) {
            if !peer.remote {
                peer.candidates.push(candidate)
            } else {
                // An unsupported candidate must not discard the remaining routes.
                let _ = self.call(id, "ice", candidate);
            }
        }
        Ok(())
    }
    pub fn announce(&mut self, id: u64, c: &Value) -> Result<()> {
        let peer = self.peers.get_mut(&id).ok_or("Conexión caducada")?;
        let mut w = W::default();
        if id < 100 {
            w.put(self.reverse as u8)
        }
        w.text(&peer.sdp);
        w.text(&serde_json::to_string(&peer.local)?);
        if id < 100 {
            w.put(9u16);
            w.put(optional(c, "password"))
        }
        peer.announced = true;
        let done = peer.gathered;
        self.signal(id, 1, &w.0)?;
        if done {
            self.signal(id, 0, &[])?
        }
        Ok(())
    }
    pub fn candidate(&mut self, id: u64, mut data: Value) -> Result<()> {
        let Some(peer) = self.peers.get_mut(&id) else {
            return Ok(());
        };
        if data.is_null() {
            peer.gathered = true;
            if peer.announced && peer.channels != 7 {
                self.signal(id, 0, &[])?
            }
        } else {
            data["sdpMid"] = json!(peer.mid);
            data["sdpMLineIndex"] = json!(0);
            if !peer.announced {
                peer.local.push(data)
            } else if !peer.gathered && peer.channels != 7 {
                let mut w = W::default();
                w.text(&data.to_string());
                self.signal(id, 4, &w.0)?;
            }
        }
        Ok(())
    }
    pub fn connect(&mut self, c: &Value) -> Result<()> {
        if c["cmd"] == "host" {
            self.call(self.socket,"fetch",json!({"url":"https://www.haxball.com/rs/api/host","body":format!("token={}&rcr=",escape(strval(c,"token")))}))?;
        } else {
            self.peer(self.client, None)?;
            self.url = format!(
                "wss://p2p.haxball.com/client?id={}",
                escape(strval(c, "id"))
            );
            if let Some(token) = optional(c, "token") {
                self.url.push_str(&format!("&token={}", escape(&token)))
            }
            self.call(self.socket, "socket", json!(self.url))?;
        }
        Ok(())
    }
    pub fn signal_packet(&mut self, data: &[u8], c: &Value) -> Result<Option<String>> {
        let mut r = R(data);
        let kind = r.byte()?;
        let host = c["cmd"] == "host";
        if host && kind == 5 {
            let n = r.byte()?;
            return Ok(Some(format!(
                "https://www.haxball.com/play?c={}",
                String::from_utf8_lossy(r.take(n as usize)?)
            )));
        }
        if !matches!(kind, 1 | 4) {
            return Ok(None);
        }
        let id = if host {
            100 + r.int()? as u64
        } else {
            self.client
        };
        let conn = if host && kind == 1 {
            let n = r.byte()?;
            let addr = r.take(n.into())?;
            if addr.is_empty() {
                None
            } else {
                Some(addr.iter().map(|b| format!("{b:02X}")).collect::<String>())
            }
        } else {
            None
        };
        let raw = unpack(r.0)?;
        let mut r = R(&raw);
        if kind == 4 {
            self.ice(id, serde_json::from_str(&r.text()?)?)?;
            return Ok(None);
        }
        if host {
            r.byte()?;
        }
        let sdp = r.text()?;
        let candidates: Vec<Value> = serde_json::from_str(&r.text()?)?;
        if host {
            let code = if conn.is_some() && self.bans.values().any(|(c, _)| *c == conn) {
                4102
            } else if self.peers.len() + usize::from(c["noPlayer"] != true)
                >= c["max"].as_u64().unwrap_or(12) as usize
            {
                4100u16
            } else if r.short()? != 9 {
                4103
            } else if optional(c, "password")
                .is_some_and(|p| r.get::<Option<String>>().ok().flatten() != Some(p))
            {
                4101
            } else {
                0
            };
            if code != 0 {
                let mut w = W::tag(0);
                w.put((id - 100) as u32);
                w.put(code);
                self.ws(w.0)?;
                return Ok(None);
            }
            self.peer(id, Some(&sdp))?;
            self.peers.get_mut(&id).unwrap().conn = conn;
        } else {
            self.call(id, "remote", json!({"type":"answer","sdp":sdp}))?;
            let p = self.peers.get_mut(&id).ok_or("Conexión inválida")?;
            p.remote = true;
            p.since = Some(Instant::now());
        }
        let early = std::mem::take(&mut self.peers.get_mut(&id).unwrap().candidates);
        for cand in candidates.into_iter().chain(early) {
            self.ice(id, cand)?;
        }
        Ok(None)
    }
    pub fn authenticate(&mut self, home: &std::path::Path, c: &Value, r: &mut R) -> Result<()> {
        let proof = sign(home, r.blob()?)?;
        let mut profile = W::default();
        profile.text(strval(c, "nick"));
        profile.text(c["geo"]["flag"].as_str().unwrap_or("xx"));
        profile.put(optional(c, "avatar"));
        let mut packet = W::tag(0);
        packet.blob(&proof);
        packet.blob(&profile.0);
        self.send(self.client, 0, &packet.0)
    }
    pub fn challenge(&mut self, id: u64) -> Result<()> {
        let challenge = OsRng.next_u64().to_be_bytes();
        self.peers.get_mut(&id).unwrap().challenge = challenge.to_vec();
        let mut w = W::tag(0);
        w.blob(&challenge);
        self.send(id, 0, &w.0)
    }
    pub fn close(&mut self, id: u64) {
        self.peers.remove(&id);
        let _ = self.call(id, "close", Value::Null);
    }
}
impl Drop for Net {
    fn drop(&mut self) {
        self.rt.block_on(self.io.shutdown());
    }
}
pub fn verify(proof: &[u8], challenge: &[u8]) -> Result<Option<String>> {
    use p256::{
        ecdsa::{signature::Verifier, VerifyingKey},
        PublicKey,
    };
    if proof.is_empty() {
        return Ok(None);
    }
    let mut r = R(proof);
    if r.byte()? != 1 {
        return Err("Identidad inválida".into());
    }
    let len = r.short()?;
    let signed = r.take(len as usize)?;
    let mut key = R(signed);
    let x = key.text()?;
    let y = key.text()?;
    if key.0 != challenge {
        return Err("Desafío caducado".into());
    }
    let jwk = json!({"kty":"EC","crv":"P-256","x":x,"y":y});
    VerifyingKey::from(PublicKey::from_jwk_str(&jwk.to_string())?)
        .verify(signed, &Signature::from_slice(r.0)?)?;
    Ok(Some(x))
}
