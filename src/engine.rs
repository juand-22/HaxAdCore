mod events;
mod host;
mod network;
mod online;
mod physics;
mod render;
mod replay;
mod stadium;
mod wire;
use crate::{Field, Frame, InputController, Latest};
use events::Event;
use network::Net;
use replay::Tape;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
use wire::*;
fn strval<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn optional(v: &Value, k: &str) -> Option<String> {
    v[k].as_str().filter(|s| !s.is_empty()).map(String::from)
}
struct Session {
    home: PathBuf,
    c: Value,
    events: mpsc::Sender<Value>,
    latest: Latest,
    room: Room,
    field: Arc<Field>,
    next_positions: Vec<V>,
    prediction: Option<render::Prediction>,
    net: Net,
    guest: bool,
    host: bool,
    headless: bool,
    game_actor: Option<u32>,
    joining_peer: Option<(u16, u64)>,
    services: Option<Arc<crate::headless::Services>>,
    open: bool,
    playing: bool,
    quit: bool,
    me: u32,
    tick: u32,
    link: String,
    typing: HashSet<u32>,
    typing_sent: bool,
    pings: HashMap<u32, u32>,
    ping: f64,
    manual: u32,
    input_ns: u64,
    bits: u32,
    extra: f64,
    handicap: u32,
    controller: Box<dyn InputController>,
    record: Option<Tape>,
    replay: Option<Tape>,
    speed: f64,
    fraction: f64,
}
impl Session {
    fn new(
        home: PathBuf,
        c: Value,
        events: mpsc::Sender<Value>,
        latest: Latest,
        rt: tokio::runtime::Handle,
        extra: f64,
    ) -> Result<Self> {
        let guest = c["cmd"] == "join";
        let host = c["cmd"] == "host";
        let headless = host && c["headless"] == true;
        let replay = if c["cmd"] == "replay" {
            Some(Tape::read(&fs::read(strval(&c, "path"))?)?)
        } else {
            None
        };
        let mut room = Room {
            name: optional(&c, "name").or_else(|| Some("Sandbox".into())),
            arena: R(&[0]).get()?,
            time: if host { 3 } else { 0 },
            score: if host { 3 } else { 0 },
            min: 2,
            burst: 1,
            red: Colors {
                text: 0xffffff,
                inner: vec![0xe56e56],
                ..Default::default()
            },
            blue: Colors {
                text: 0xffffff,
                inner: vec![0x5689e5],
                ..Default::default()
            },
            ..Default::default()
        };
        if let Some(t) = &replay {
            room = t.initial.clone()
        } else if !guest && !(host && c["noPlayer"] == true) {
            room.players.push(Player {
                id: Id(0),
                admin: 1,
                name: optional(&c, "nick"),
                avatar: optional(&c, "avatar"),
                flag: optional(&c["geo"], "flag"),
                disc: -1,
                team: if host { 0 } else { 1 },
                sync: 1,
                ..Default::default()
            });
            if !host {
                for i in 1..c["count"].as_u64().unwrap_or(1).min(30) {
                    room.players.push(Player {
                        id: Id(i as u32),
                        name: Some(format!("CPU {i}")),
                        team: (i % 2 + 1) as u8,
                        disc: -1,
                        ..Default::default()
                    })
                }
                room.start();
            }
        }
        let field = Arc::new(room.arena.1.field());
        Ok(Self {
            home,
            c,
            events,
            latest,
            room,
            field,
            next_positions: Vec::new(),
            prediction: None,
            net: Net::new(rt),
            guest,
            host,
            headless,
            game_actor: None,
            joining_peer: None,
            services: None,
            open: false,
            playing: false,
            quit: false,
            me: if replay.is_some() { u32::MAX } else { 0 },
            tick: 0,
            link: String::new(),
            typing: HashSet::new(),
            typing_sent: false,
            pings: HashMap::new(),
            ping: 0.,
            manual: 0,
            input_ns: 0,
            bits: 0,
            extra,
            handicap: 0,
            controller: Box::new(()),
            record: None,
            replay,
            speed: 1.,
            fraction: 0.,
        })
    }
    fn now(&self) -> f64 {
        self.net.start.elapsed().as_secs_f64() * 1000.
    }
    fn emit(&self, v: Value) {
        let _ = self.events.send(v);
    }
    fn enter(&mut self) {
        if self.open {
            return;
        }
        self.open = true;
        self.field = self.room.arena.1.field().into();
        self.emit(json!({"event":"open","name":self.room.name.as_deref().unwrap_or("Sala")}));
        self.roster();
    }
    fn apply(&mut self, e: Event) -> Result<()> {
        let mut r = R(&e.data);
        let kind = r.byte()?;
        let id = e.by as u32;
        match kind {
            0 | 4 => {
                let text = r.text()?;
                let p = self.room.players.iter().find(|p| p.id.0 == id && kind == 4);
                let announcement = if kind == 0 {
                    Some((r.get::<i32>()?, r.byte()?))
                } else {
                    None
                };
                self.emit(json!({"event":"chat","by":id,"text":text,"announcement":announcement,"who":p.and_then(|p|p.name.as_ref()),"team":p.map_or(0,|p|p.team)}));
                self.emit(json!({"event":"sound","name":"chat"}))
            }
            1 => {
                if r.byte()? == 0 {
                    self.typing.insert(id);
                } else {
                    self.typing.remove(&id);
                }
            }
            5 | 6 => {
                let target = r.int()?;
                let mut name = self
                    .room
                    .players
                    .iter()
                    .find(|p| p.id.0 == target)
                    .and_then(|p| p.name.clone());
                if kind == 5 {
                    name = r.get()?
                } else {
                    self.typing.remove(&target);
                }
                self.emit(json!({"event":"sound","name":if kind==5{"join"}else{"leave"}}));
                if let Some(name) = name {
                    self.emit(json!({"event":"chat","text":format!("{name} {}",if kind==5{"entró a la sala"}else{"salió de la sala"})}))
                }
            }
            17 => {
                let n = r.var()?;
                for p in self.room.players.iter().take(n as usize) {
                    self.pings.insert(p.id.0, r.var()?);
                }
            }
            _ => {}
        }
        if !matches!(kind, 0 | 1 | 2 | 4 | 16 | 17 | 18 | 19 | 22) {
            self.prediction = None;
        }
        let was_paused = kind == 9 && self.room.game.as_ref().is_some_and(|g| g.pause == 120);
        self.room.apply(&e)?;
        if kind == 9 && self.open && self.replay.is_none() {
            let paused = self.room.game.as_ref().is_some_and(|g| g.pause == 120);
            if was_paused != paused {
                if self.headless {
                    self.emit(json!({"event":"pause","by":id,"paused":paused}));
                }
                let actor = if id == 0 {
                    "El anfitrión".to_owned()
                } else {
                    let name = self
                        .room
                        .index(id)
                        .and_then(|i| self.room.players[i].name.as_deref())
                        .unwrap_or("Admin");
                    format!("{name} (#{id})")
                };
                let action = if paused { "pausó" } else { "reanudó" };
                self.emit(json!({"event":"chat","text":format!("{actor} {action} la partida.")}));
            }
        }
        if kind == 11 {
            self.field = self.room.arena.1.field().into()
        }
        if !matches!(kind, 0 | 2 | 3 | 4 | 16) && self.open {
            self.roster_by(Some(id))
        }
        if self.headless {
            if matches!(kind, 7 | 8) && self.playing != self.room.game.is_some() {
                self.game_actor = Some(id);
            }
            self.after_host_event(&e)?;
        }
        if let Some(rec) = &mut self.record {
            rec.events.push(e)
        }
        Ok(())
    }
    fn submit(&mut self, by: u16, data: Vec<u8>, seq: u32) -> Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        if self.guest {
            self.net.seq = self.net.seq.wrapping_add(1);
            let mut w = W::tag(1);
            let t = if data[0] == 3 {
                self.tick.saturating_add(
                    (self.net.clock.lead(self.now() * 0.06, self.tick) as u32 + self.handicap)
                        .min(20),
                )
            } else {
                0
            };
            w.put(t);
            w.put(self.net.seq);
            w.raw(&data);
            self.net.send(self.net.client, 0, &w.0)?;
            if data[0] == 3 {
                self.prediction = None;
                self.net.predicted.push(Event {
                    tick: t,
                    by,
                    seq: self.net.seq,
                    order: u32::MAX,
                    data,
                })
            }
        } else {
            let e = Event {
                by,
                data,
                seq,
                tick: self.tick,
                order: self.net.order,
            };
            if self.host {
                let mut packet = W::tag(2);
                e.write(&mut packet);
                self.net.broadcast(1, &packet.0);
                if e.data[0] == 6 {
                    let target = R(&e.data[1..]).int()?;
                    let peer = self
                        .net
                        .peers
                        .iter()
                        .find(|(_, p)| p.player.map(u32::from) == Some(target))
                        .map(|(&k, _)| k);
                    if let Some(id) = peer {
                        let mut r = R(&e.data[5..]);
                        let reason = r.get::<Option<String>>()?.unwrap_or_default();
                        let ban = r.byte()? != 0;
                        if ban {
                            let p = &self.net.peers[&id];
                            self.net
                                .bans
                                .insert(target, (p.conn.clone(), p.auth.clone()));
                        }
                        let mut message = W::tag(5);
                        message.put(ban as u8);
                        message.text(&reason);
                        let _ = self.net.send(id, 0, &message.0);
                        self.net.close(id)
                    }
                }
            }
            let kicked = self.host && e.data[0] == 6;
            self.net.order += 1;
            self.apply(e)?;
            if kicked && self.net.signal_ready {
                self.listing()?;
            }
        }
        Ok(())
    }
    fn advance(&mut self) -> Result<()> {
        let previous = self.room.game.as_ref().map(|g| (g.phase, g.pause));
        let mut kicks = Vec::new();
        let sound = if self.headless {
            self.room.step_with_kicks(1., |id| kicks.push(id))
        } else {
            self.room.step(1.)
        };
        if self.headless {
            self.host_tick(previous, &kicks);
        }
        if let Some(sound) = sound {
            self.emit(json!({"event":"sound","name":sound}));
            if sound == "goal" {
                if self.headless {
                    if let Some(g) = &self.room.game {
                        self.emit(json!({"event":"goal","team":3u8.saturating_sub(g.conceded),"red":g.red,"blue":g.blue}));
                    }
                }
                if let (Some(t), Some(g)) = (&mut self.record, &self.room.game) {
                    t.goals.push((self.tick, 3u8.saturating_sub(g.conceded)))
                }
            }
        }
        self.net.total = self.net.total.wrapping_add(self.net.order);
        self.net.order = 0;
        self.tick = self.tick.wrapping_add(1);
        if self.host {
            while self
                .net
                .pending
                .front()
                .is_some_and(|e| e.tick == self.tick)
            {
                let e = self.net.pending.pop_front().unwrap();
                self.apply(e)?;
                self.net.order += 1;
            }
        }
        if self.host && self.tick.wrapping_sub(self.net.last_sync) >= 7 {
            let mut w = W::tag(3);
            w.put(self.tick);
            w.put(self.net.total);
            self.net.broadcast(2, &w.0);
            self.net.last_sync = self.tick;
        }
        Ok(())
    }
    fn input(&mut self) -> Result<()> {
        let bits = self.manual | if self.controller.kick() { 16 } else { 0 };
        if bits != self.bits {
            self.bits = bits;
            let mut w = W::tag(3);
            w.put(bits);
            self.submit(self.me as u16, w.0, 0)?
        }
        Ok(())
    }
    fn playback(&mut self) -> Result<()> {
        while let Some(e) = self
            .replay
            .as_ref()
            .and_then(|t| t.events.get(t.cursor))
            .filter(|e| e.tick <= self.tick)
            .cloned()
        {
            self.replay.as_mut().unwrap().cursor += 1;
            self.apply(e)?;
        }
        if self
            .replay
            .as_ref()
            .is_some_and(|t| self.tick >= t.duration)
        {
            self.speed = 0.;
            self.emit(json!({"event":"ended"}))
        } else {
            self.advance()?
        }
        Ok(())
    }
    fn command(&mut self, v: Value) -> Result<()> {
        let cmd = strval(&v, "cmd");
        if cmd == "leave" {
            self.quit = true;
            return Ok(());
        }
        if cmd == "config" {
            self.extra = v["extrapolation"].as_f64().unwrap_or(0.);
            return Ok(());
        }
        if !self.open {
            return Ok(());
        }
        if let Some(tape) = &mut self.replay {
            if cmd == "speed" {
                self.speed = v["value"].as_f64().unwrap_or(1.).clamp(0., 4.)
            }
            if cmd == "seek" {
                self.prediction = None;
                let target = (self.tick as i64 + v["value"].as_i64().unwrap_or(0) * 60 / 1000)
                    .clamp(0, tape.duration as i64) as u32;
                if target < self.tick {
                    self.room = tape.initial.clone();
                    self.field = self.room.arena.1.field().into();
                    self.tick = 0;
                    tape.cursor = 0;
                    self.typing.clear();
                    self.pings.clear()
                }
                while self.tick < target {
                    self.playback()?
                }
                self.roster();
            }
            return Ok(());
        }
        if self.headless && self.host_command(cmd, &v)? {
            return Ok(());
        }
        match cmd {
            "handicap" if self.guest => {
                self.handicap = (v["ms"].as_u64().unwrap_or(0).min(300) * 60 / 1000) as u32;
            }
            "password" if self.host => {
                self.c["password"] = v["value"].clone();
                self.listing()?;
                let text = if optional(&self.c, "password").is_some() {
                    "Contraseña actualizada."
                } else {
                    "Contraseña eliminada."
                };
                self.emit(json!({"event":"chat","text":text}));
            }
            "checksum" => {
                let arena = &self.room.arena;
                let name = arena.1.name.as_deref().unwrap_or("Estadio");
                let text = if arena.0 == 255 {
                    let mut w = W::default();
                    arena.write(&mut w);
                    let mut hash = 0u32;
                    for byte in w.0 {
                        hash = hash.wrapping_add(byte as u32);
                        hash = hash.wrapping_add(hash << 10);
                        hash ^= hash >> 6;
                    }
                    hash = hash.wrapping_add(hash << 3);
                    hash ^= hash >> 11;
                    hash = hash.wrapping_add(hash << 15);
                    format!("{name} · {hash:08X}")
                } else {
                    format!("{name} · Estadio original")
                };
                self.emit(json!({"event":"chat","text":text}));
            }
            "record" => {
                if let Some(t) = self.record.take() {
                    let name = format!(
                        "Partida-{}.hbr2",
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)?
                            .as_millis()
                    );
                    let path = self.home.join(name);
                    fs::write(&path, t.encode(self.tick)?)?;
                    self.emit(
                        json!({"event":"chat","text":format!("Guardada en {}",path.display())}),
                    );
                } else {
                    self.record = Some(Tape::new(&self.room, self.tick))
                }
                self.roster();
            }
            "typing" => {
                let active = v["on"] == true;
                if active != self.typing_sent {
                    self.submit(self.me as u16, events::action(&v)?, 0)?;
                    self.typing_sent = active;
                }
            }
            "keys" | "reset" => {
                self.input_ns = v["input_ns"].as_u64().unwrap_or_default();
                self.manual = v["bits"].as_u64().unwrap_or(0) as u32 & 31;
                if cmd == "reset" || self.manual & 16 != 0 {
                    self.controller.cancel()
                }
                self.input()?;
                if cmd == "reset" && self.typing_sent {
                    self.submit(self.me as u16, vec![1, 1], 0)?;
                    self.typing_sent = false;
                }
            }
            "controller" => {
                if self.manual & 16 == 0
                    && self
                        .room
                        .players
                        .iter()
                        .any(|p| p.id.0 == self.me && p.disc >= 0)
                    && self.room.game.as_ref().is_some_and(|g| g.pause == 0)
                {
                    self.input_ns = v["input_ns"].as_u64().unwrap_or_default();
                    self.controller.start(self.me, self.now());
                    self.input()?
                }
            }
            "restart" if !self.guest && !self.host => {
                self.prediction = None;
                self.room.start()
            }
            "pause" => {
                let admin = self.room.can_pause(self.me);
                if let Some(g) = self.room.game.as_ref().filter(|_| admin) {
                    // A second click during the resume countdown must not pause again.
                    let paused = g.pause == 120;
                    let requested = v["paused"].as_bool().unwrap_or(!paused);
                    if matches!(g.pause, 0 | 120) && requested != paused {
                        self.submit(self.me as u16, vec![9, requested as u8], 0)?;
                    }
                }
            }
            "lock" => {
                let locked=v["value"].as_bool().unwrap_or(self.room.locked==0);
                self.submit(self.me as u16, vec![13,locked as u8],0)?;
            }
            "announce" | "host_chat" if self.host => {
                let mut w=W::tag(if cmd=="host_chat"{4}else{0});
                w.text(strval(&v,"text"));
                if cmd=="announce" {
                    w.put(v["color"].as_i64().unwrap_or(-1) as i32);
                    w.put(v["style"].as_u64().unwrap_or(0) as u8);
                    w.put(v["sound"].as_u64().unwrap_or(1) as u8);
                }
                if let Some(target)=v["target"].as_u64() {
                    if target==0 {
                        // A private message to the host must not enter a shared replay.
                        self.emit(json!({"event":"chat","text":v["text"],"by":0,"announcement":if cmd=="announce"{json!([v["color"],v["style"]])}else{Value::Null}}));
                    }
                    else if let Some((&peer,_))=self.net.peers.iter().find(|(_,p)| p.player.map(u64::from)==Some(target)) {
                        let mut msg=W::tag(6);
                        msg.raw(&w.0);
                        let _=self.net.send(peer,0,&msg.0);
                    }
                } else {self.submit(0,w.0,0)?;}
            }
            "stadium" | "default_stadium" if self.headless && self.room.game.is_some() => {
                self.emit(json!({"event":"command_error","text":"Deten el partido antes de cambiar el estadio."}));
            }
            "default_stadium" if self.host => {
                if let Some(id)=v["id"].as_u64().filter(|i| *i<10) {
                    let body=pack(&[id as u8])?;
                    let mut w=W::tag(11);
                    w.put(u16::try_from(body.len())?);
                    w.raw(&body);
                    self.submit(0,w.0,0)?;
                }
            }
            "stadium" => match stadium::load(strval(&v, "path")) {
                Ok(data) => self.submit(self.me as u16, data, 0)?,
                Err(e) => self.emit(json!({"event":if self.headless {"command_error"}else{"chat"},"text":e.to_string()})),
            },
            _ => {
                let by = if cmd == "bot" {
                    v["id"].as_u64().unwrap_or(0) as u16
                } else {
                    self.me as u16
                };
                self.submit(by, events::action(&v)?, 0)?
            }
        }
        Ok(())
    }
    fn run(&mut self, rx: &crossbeam_channel::Receiver<Value>) -> Result<()> {
        let online = self.guest || (self.host && self.c["offline"] != true);
        if online {
            self.net.connect(&self.c)?
        } else {
            self.enter()
        }
        let mut clock = Instant::now();
        let mut accum = 0.;
        let mut draw = clock;
        let mut roster = clock;
        let mut command = None;
        let period = Duration::from_secs_f64(if self.headless { 1. / 60. } else { 1. / 120. });
        while !self.quit {
            if online {
                self.network()?
            }
            let now = Instant::now();
            if !self.guest {
                accum += (now - clock).as_secs_f64().min(0.25) * 60. * self.speed;
                while accum >= 1. {
                    if self.replay.is_some() {
                        self.playback()?
                    } else {
                        self.advance()?
                    }
                    accum -= 1.;
                }
                self.fraction = accum;
            }
            clock = now;
            let changed = command.is_some();
            if let Some(value) = command.take() {
                self.command(value)?;
                if self.quit {
                    break;
                }
            }
            if changed || now.duration_since(draw) >= period {
                self.publish()?;
                draw = now
            }
            if self.open && now.duration_since(roster) >= Duration::from_millis(250) {
                self.roster();
                roster = now
            }
            // Both the keyboard and WebRTC wake the simulation immediately.
            let mut wait = period.saturating_sub(draw.elapsed());
            if !self.guest && self.speed > 0. {
                let until_tick = Duration::from_secs_f64((1. - accum).max(0.) / (60. * self.speed));
                wait = wait.min(until_tick.saturating_sub(now.elapsed()));
            }
            crossbeam_channel::select_biased! {
                recv(rx)->v=>match v {Ok(v)=>command=Some(v),Err(_)=>break},
                recv(self.net.rx)->event=>self.net.ready=event.ok(),
                default(wait)=>{}
            }
        }
        Ok(())
    }
}
pub(crate) fn spawn<C: InputController + Default>(
    home: PathBuf,
    latest: Latest,
) -> (crossbeam_channel::Sender<Value>, mpsc::Receiver<Value>) {
    spawn_inner::<C>(home, latest, None)
}
pub(crate) fn spawn_host(
    home: PathBuf,
    latest: Latest,
    services: Arc<crate::headless::Services>,
) -> (crate::Commands, crate::Events) {
    spawn_inner::<()>(home, latest, Some(services))
}
fn spawn_inner<C: InputController + Default>(
    home: PathBuf,
    latest: Latest,
    services: Option<Arc<crate::headless::Services>>,
) -> (crate::Commands, crate::Events) {
    let (tx, rx) = crossbeam_channel::unbounded::<Value>();
    let (events, reader) = mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .build()
            .unwrap();
        let mut extra = 0.;
        let _ = events.send(json!({"event":"ready"}));
        while let Ok(first) = rx.recv() {
            match strval(&first, "cmd") {
                "config" => {
                    extra = first["extrapolation"].as_f64().unwrap_or(0.);
                    continue;
                }
                "host" | "join" | "sandbox" | "replay" => {}
                _ => continue,
            }
            let result = Session::new(
                home.clone(),
                first,
                events.clone(),
                latest.clone(),
                rt.handle().clone(),
                extra,
            )
            .and_then(|mut session| {
                session.controller = Box::new(C::default());
                session.services = services.clone();
                let result = session.run(&rx);
                extra = session.extra;
                result
            });
            *latest.lock().unwrap() = None;
            if let Err(err) = result {
                let msg = err.to_string();
                let code = if msg == "La sala ya está cerrada." {
                    3
                } else {
                    0
                };
                let _ = events.send(json!({"event":"error","text":msg,"code":code}));
            }
        }
    });
    (tx, reader)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wait(rx: &mpsc::Receiver<Value>, name: &str) -> Value {
        let end = Instant::now() + Duration::from_secs(18);
        loop {
            let v = rx
                .recv_timeout(end.saturating_duration_since(Instant::now()))
                .unwrap();
            eprintln!("{} {} {}", v["event"], v["text"], v["state"]);
            assert_ne!(v["event"], "error", "{v}");
            if v["event"] == name {
                return v;
            }
        }
    }
    use p256::elliptic_curve::rand_core::OsRng;
    #[test]
    #[ignore = "contacts the public directory using an unlisted random room ID"]
    fn closed_room() {
        use p256::elliptic_curve::rand_core::RngCore;
        let mut rng = OsRng;
        let id: String = (0..10)
            .map(|_| (b'a' + (rng.next_u32() % 26) as u8) as char)
            .chain(std::iter::once('A'))
            .collect();
        let home = std::env::temp_dir().join(format!("hax-test-{id}"));
        fs::create_dir(&home).unwrap();
        let (tx, rx) = spawn::<()>(home.clone(), Latest::default());
        tx.send(json!({"cmd":"join","id":id,"nick":"LocalTest"}))
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(32);
        let result = loop {
            let v = rx
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap();
            eprintln!("{} {} {}", v["event"], v["state"], v["text"]);
            if v["event"] == "error" || v["event"] == "open" {
                break v;
            }
        };
        tx.send(json!({"cmd":"leave"})).unwrap();
        assert!(
            !home.join("auth.key").exists(),
            "No identity should be generated without a peer challenge"
        );
        fs::remove_dir(home).unwrap();
        assert_eq!(result["code"], 3);
    }
    #[test]
    fn record_and_replay() {
        let latest = Latest::default();
        let (tx, rx) = spawn::<()>(std::env::temp_dir(), latest.clone());
        tx.send(json!({"cmd":"sandbox","nick":"Local"})).unwrap();
        wait(&rx, "playing");
        tx.send(json!({"cmd":"record"})).unwrap();
        std::thread::sleep(Duration::from_millis(680));
        tx.send(json!({"cmd":"record"})).unwrap();
        let msg = wait(&rx, "chat");
        let path = msg["text"]
            .as_str()
            .unwrap()
            .strip_prefix("Guardada en ")
            .unwrap();
        tx.send(json!({"cmd":"leave"})).unwrap();
        tx.send(json!({"cmd":"replay","path":path})).unwrap();
        wait(&rx, "open");
        wait(&rx, "playing");
        fs::remove_file(path).unwrap();
    }
}

#[cfg(test)]
mod integration;
