use super::wire::*;
use serde_json::Value;
#[derive(Clone, Debug)]
pub struct Event {
    pub tick: u32,
    pub order: u32,
    pub by: u16,
    pub seq: u32,
    pub data: Vec<u8>,
}
impl Event {
    pub fn new(by: u16, data: Vec<u8>) -> Self {
        Self {
            tick: 0,
            order: 0,
            by,
            seq: 0,
            data,
        }
    }
    pub fn read(r: &mut R) -> Result<Self> {
        Ok(Self {
            tick: r.int()?,
            order: r.var()?,
            by: r.short()?,
            seq: r.int()?,
            data: payload(r)?,
        })
    }
    pub fn write(&self, w: &mut W) {
        w.put(self.tick);
        w.var(self.order);
        w.put(self.by);
        w.put(self.seq);
        w.raw(&self.data)
    }
}
pub fn payload(r: &mut R) -> Result<Vec<u8>> {
    let raw = r.0;
    match r.byte()? {
        0 => {
            r.blob()?;
            r.take(6)?;
        }
        1 | 9 | 13 | 16 => {
            r.byte()?;
        }
        2 | 4 => {
            r.blob()?;
        }
        3 | 22 | 18 => match raw[0] {
            3 => {
                r.int()?;
            }
            _ => {
                r.get::<Option<String>>()?;
                if raw[0] == 22 {
                    r.int()?;
                }
            }
        },
        5 => {
            r.int()?;
            for _ in 0..3 {
                r.get::<Option<String>>()?;
            }
        }
        6 => {
            r.int()?;
            r.get::<Option<String>>()?;
            r.byte()?;
        }
        7 | 8 | 15 => {}
        10 => {
            r.take(8)?;
        }
        11 => {
            let n = r.short()?;
            r.take(n.into())?;
        }
        12 | 14 => {
            r.take(5)?;
        }
        17 => {
            let n = r.var()?;
            if n > 255 {
                return Err("Lista de ping inválida".into());
            }
            for _ in 0..n {
                r.var()?;
            }
        }
        19 => {
            r.byte()?;
            r.get::<Colors>()?;
        }
        20 => {
            r.byte()?;
            let n = r.byte()?;
            r.take(n as usize * 4)?;
        }
        21 => {
            r.take(12)?;
        }
        23 => {
            r.take(5)?;
            let mask = r.short()?;
            r.take((mask & 8191).count_ones() as usize * 4)?;
        }
        24 | 26 => {
            r.int()?;
            r.blob()?;
        }
        25 => {
            let n = r.int()?;
            r.take(n as usize)?;
        }
        n => return Err(format!("Evento de sala desconocido ({n})").into()),
    }
    Ok(raw[..raw.len() - r.0.len()].to_vec())
}
pub fn action(v: &Value) -> Result<Vec<u8>> {
    let cmd = v["cmd"].as_str().unwrap_or("");
    let id = v["id"].as_u64().unwrap_or(0) as u32;
    let mut w = W::default();
    match cmd {
        "typing" => {
            w.put(1u8);
            // ChatIndicator uses 0 for active and 1 for inactive.
            w.put((v["on"] != true) as u8)
        }
        "keys" | "bot" | "reset" => {
            w.put(3u8);
            w.put(v["bits"].as_u64().unwrap_or(0) as u32 & 31)
        }
        "chat" => {
            let s = v["text"].as_str().unwrap_or("").trim();
            if !s.is_empty() && !s.starts_with('/') {
                w.put(4u8);
                let mut units = 0;
                let end = s
                    .char_indices()
                    .find(|(_, c)| {
                        units += c.len_utf16();
                        units > 140
                    })
                    .map_or(s.len(), |(i, _)| i);
                w.text(&s[..end])
            }
        }
        "avatar" => {
            w.put(18u8);
            w.put(Some(v["value"].as_str().unwrap_or("").to_owned()));
        }
        "colors" => {
            w.put(19u8);
            w.put(v["team"].as_u64().unwrap_or(1) as u8);
            w.put(Colors {
                angle: v["angle"].as_u64().unwrap_or(0) as u8,
                text: v["text"].as_i64().unwrap_or(0xffffff) as i32,
                inner: serde_json::from_value(v["bands"].clone())?,
            });
        }
        "kick_ratelimit" => {
            w.put(21u8);
            for key in ["min", "rate", "burst"] {
                w.put(v[key].as_u64().unwrap_or(0) as u32);
            }
        }
        "kick" => {
            w.put(6u8);
            w.put(id);
            w.put(Some(v["reason"].as_str().unwrap_or_default().to_owned()));
            w.put((v["ban"] == true) as u8)
        }
        "start" => w.put(7u8),
        "stop" => w.put(8u8),
        "time" | "score" => {
            w.put(10u8);
            w.put((cmd == "time") as u32);
            w.put(v["value"].as_u64().unwrap_or(0) as u32)
        }
        "team" => {
            w.put(12u8);
            w.put(id);
            w.put(v["team"].as_u64().unwrap_or(0).min(2) as u8)
        }
        "admin" => {
            w.put(14u8);
            w.put(id);
            w.put((v["value"] == true) as u8)
        }
        "auto" => w.put(15u8),
        _ => {}
    }
    Ok(w.0)
}
impl Room {
    pub fn can_pause(&self, id: u32) -> bool {
        id == 0 || self.index(id).is_some_and(|i| self.players[i].admin != 0)
    }
    pub fn index(&self, id: u32) -> Option<usize> {
        self.players.iter().position(|p| p.id.0 == id)
    }
    pub fn team(&mut self, i: usize, team: u8) {
        if team > 2 || self.players[i].team == team {
            return;
        }
        self.remove_disc(i);
        let mut player = self.players.remove(i);
        player.team = team;
        player.number = 0;
        let i = self.players.len();
        self.players.push(player);
        if team == 0 || self.game.is_none() {
            return;
        }
        let n = (0..=i)
            .find(|&n| {
                !self.players[..i]
                    .iter()
                    .any(|p| p.team == team && p.number == n as i32 + 1)
            })
            .unwrap_or(i);
        self.spawn(i, n);
        // Mid-game entries use the last explicit spawn or the edge of the field.
        let m = &self.arena.1;
        let (points, x) = if team == 1 {
            (&m.red, -m.width)
        } else {
            (&m.blue, m.width)
        };
        if let Some(body) = self
            .game
            .as_mut()
            .and_then(|g| g.discs.get_mut(self.players[i].disc as usize))
        {
            body.p = points.last().copied().unwrap_or(V { x, y: 0. });
        }
    }
    pub fn apply(&mut self, e: &Event) -> Result<()> {
        let mut r = R(&e.data);
        let by = e.by as u32;
        let kind = r.byte()?;
        match kind {
            3 => {
                let input = r.int()?;
                if let Some(i) = self.index(by) {
                    let p = &mut self.players[i];
                    if input & 16 != 0 && p.input & 16 == 0 {
                        p.kicking = 1
                    }
                    p.input = input;
                }
            }
            5 => {
                let id = r.int()?;
                if self.index(id).is_none() && self.players.len() < 255 {
                    self.players.push(Player {
                        id: Id(id),
                        name: r.get()?,
                        flag: r.get()?,
                        avatar: r.get()?,
                        disc: -1,
                        ..Default::default()
                    })
                }
            }
            6 => {
                if let Some(i) = self.index(r.int()?) {
                    self.remove_disc(i);
                    self.players.remove(i);
                }
            }
            7 => {
                if self.game.is_none() {
                    self.start()
                }
            }
            8 => {
                self.game = None;
                for p in &mut self.players {
                    p.disc = -1;
                    p.number = 0
                }
            }
            9 => {
                // Broadcast events still count for sync even if the sender
                // lacks permission when this tick is applied.
                if !self.can_pause(by) {
                    return Ok(());
                }
                if let Some(g) = &mut self.game {
                    if r.byte()? != 0 {
                        g.pause = 120;
                    } else if g.pause == 120 {
                        g.pause = 119;
                    }
                }
            }
            10 => {
                let k = r.int()?;
                let n = r.get::<i32>()?.clamp(0, 999);
                if k == 1 {
                    self.time = n
                } else {
                    self.score = n
                }
            }
            11 => {
                let len = r.short()?;
                self.arena = R(&unpack(r.take(len as usize)?)?).get()?;
            }
            12 | 14 => {
                let id = r.int()?;
                let n = r.byte()?;
                if let Some(i) = self.index(id) {
                    if kind == 12 {
                        self.team(i, n)
                    } else {
                        self.players[i].admin = n
                    }
                }
            }
            13 => self.locked = r.byte()?,
            15 => {
                let mut red = self.players.iter().filter(|p| p.team == 1).count();
                let mut blue = self.players.iter().filter(|p| p.team == 2).count();
                while let Some(i) = self.players.iter().position(|p| p.team == 0) {
                    if red <= blue {
                        self.team(i, 1);
                        red += 1
                    } else {
                        self.team(i, 2);
                        blue += 1
                    }
                    if red == blue {
                        break;
                    }
                }
            }
            16 => {
                if let Some(i) = self.index(by) {
                    self.players[i].sync = r.byte()?
                }
            }
            18 | 22 => {
                let a = r.get()?;
                let id = if kind == 22 { r.int()? } else { by };
                if let Some(i) = self.index(id) {
                    if kind == 22 {
                        self.players[i].override_avatar = a
                    } else {
                        self.players[i].avatar = a
                    }
                }
            }
            19 => {
                if r.byte()? == 1 {
                    self.red = r.get()?
                } else {
                    self.blue = r.get()?
                }
            }
            20 => {
                let top = r.byte()? != 0;
                let ids: Vec<u32> = r.get()?;
                self.players.sort_by_key(|p| {
                    ids.iter()
                        .position(|&v| v == p.id.0)
                        .map_or(if top { usize::MAX } else { 0 }, |i| i + 1)
                })
            }
            21 => {
                self.min = r.int()?.min(255) as u8;
                self.rate = r.int()?.min(255) as u8;
                self.burst = (r.int()?.min(100) * self.rate as u32).min(32767) as i16;
            }
            23 => {
                let id = r.int()?;
                let k = if r.byte()? != 0 {
                    self.index(id)
                        .map_or(usize::MAX, |i| self.players[i].disc as usize)
                } else {
                    id as usize
                };
                let mask = r.short()?;
                if let Some(b) = self.game.as_mut().and_then(|g| g.discs.get_mut(k)) {
                    for (i, x) in [
                        &mut b.p.x,
                        &mut b.p.y,
                        &mut b.v.x,
                        &mut b.v.y,
                        &mut b.gravity.x,
                        &mut b.gravity.y,
                        &mut b.r,
                        &mut b.bounce,
                        &mut b.mass,
                        &mut b.damping,
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if mask & (1 << i) != 0 {
                            *x = r.get::<f32>()? as f64
                        }
                    }
                    for (i, x) in [&mut b.color, &mut b.mask, &mut b.group]
                        .into_iter()
                        .enumerate()
                    {
                        if mask & (1024 << i) != 0 {
                            *x = r.get()?
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}
