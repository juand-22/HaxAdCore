use super::*;
use crate::headless::{DiscPatch, DiscProperties, Scores};
use std::sync::atomic::Ordering;

impl Session {
    fn scores(&self) -> Option<Scores> {
        self.room.game.as_ref().map(|g| Scores {
            red: g.red,
            blue: g.blue,
            time: g.time,
            score_limit: self.room.score.max(0) as u32,
            time_limit: self.room.time as f64 * 60.,
        })
    }
    fn snapshot_host(&self) {
        let Some(services) = &self.services else {
            return;
        };
        let mut live = services.live.lock().unwrap();
        live.scores = self.scores();
        live.discs.clear();
        live.players.clear();
        if let Some(game) = &self.room.game {
            live.discs.extend(game.discs.iter().map(|d| DiscProperties {
                x: d.p.x,
                y: d.p.y,
                xspeed: d.v.x,
                yspeed: d.v.y,
                xgravity: d.gravity.x,
                ygravity: d.gravity.y,
                radius: d.r,
                b_coeff: d.bounce,
                inv_mass: d.mass,
                damping: d.damping,
                color: d.color,
                c_mask: d.mask,
                c_group: d.group,
            }));
        }
        live.players
            .extend(self.room.players.iter().map(|p| (p.id.0, p.disc, p.input)));
    }
    pub(super) fn host_tick(&self, previous: Option<(i32, i32)>, kicks: &[u32]) {
        let Some((phase, pause)) = previous else {
            return;
        };
        if pause > 0 {
            return;
        }
        self.snapshot_host();
        for id in kicks {
            self.emit(json!({"event":"ball_kick","by":id}));
        }
        let Some(game) = &self.room.game else { return };
        if phase != 3 && game.phase == 3 {
            self.emit(json!({"event":"victory","scores":self.scores()}));
        }
        if phase == 2 && game.phase == 0 {
            self.emit(json!({"event":"reset_positions"}));
        }
        if let Some(s) = &self.services {
            if s.ticks.load(Ordering::Relaxed) && !s.tick_pending.swap(true, Ordering::Relaxed) {
                self.emit(json!({"event":"tick"}));
            }
        }
    }
    pub(super) fn after_host_event(&self, e: &Event) -> Result<()> {
        let mut r = R(&e.data);
        let kind = r.byte()?;
        if matches!(kind, 3 | 5..=12 | 15 | 23) {
            self.snapshot_host();
        }
        match kind {
            3 => self.emit(json!({"event":"input","by":e.by,"input":r.int()?})),
            6 => {
                let id = r.int()?;
                if let Some(reason) = r.get::<Option<String>>()? {
                    self.emit(json!({"event":"kicked","id":id,"by":e.by,"text":reason,"ban":r.byte()?!=0}));
                }
            }
            11 => self.emit(json!({"event":"stadium","by":e.by,"text":self.room.arena.1.name})),
            13 => self.emit(json!({"event":"lock_changed","by":e.by,"locked":self.room.locked!=0})),
            21 => self.emit(
                json!({"event":"rate","by":e.by,"min":r.int()?,"rate":r.int()?,"burst":r.int()?}),
            ),
            _ => {}
        }
        Ok(())
    }
    pub(super) fn host_command(&mut self, cmd: &str, v: &Value) -> Result<bool> {
        let id = v["id"].as_u64().unwrap_or_default() as u32;
        match cmd {
            "host_sync" => {
                self.snapshot_host();
                self.roster();
                self.emit(json!({"event":"host_sync"}));
            }
            "start_recording" => {
                if self.record.is_none() {
                    self.record = Some(Tape::new(&self.room, self.tick));
                }
            }
            "stop_recording" => {
                let bytes = self
                    .record
                    .take()
                    .map(|t| t.encode(self.tick))
                    .transpose()?;
                if let Some(s) = &self.services {
                    s.live.lock().unwrap().recording = bytes;
                }
            }
            "captcha" => {
                if self.c["offline"] != true {
                    self.net.ws(vec![9, (v["value"] == true) as u8])?;
                }
            }
            "clear_ban" => {
                self.net.bans.remove(&id);
            }
            "clear_bans" => self.net.bans.clear(),
            "host_avatar" => {
                let mut w = W::tag(22);
                w.put(v["avatar"].as_str().map(str::to_owned));
                w.put(id);
                self.submit(0, w.0, 0)?;
            }
            "host_order" => {
                let mut w = W::tag(20);
                w.put((v["top"] == true) as u8);
                w.put(serde_json::from_value::<Vec<u32>>(v["ids"].clone())?);
                self.submit(0, w.0, 0)?;
            }
            "host_map" => {
                if self.room.game.is_some() {
                    self.emit(json!({"event":"command_error","text":"Detén el partido antes de cambiar el estadio"}));
                } else {
                    match stadium::parse(strval(v, "hbs")) {
                        Ok(data) => self.submit(0, data, 0)?,
                        Err(e) => self.emit(json!({"event":"command_error","text":e.to_string()})),
                    }
                }
            }
            "host_disc" => {
                let patch: DiscPatch = serde_json::from_value(v["patch"].clone())?;
                let player = v["player"] == true;
                let index = if player {
                    self.room
                        .index(id)
                        .map(|i| self.room.players[i].disc as usize)
                } else {
                    Some(id as usize)
                };
                if !self
                    .room
                    .game
                    .as_ref()
                    .is_some_and(|g| index.is_some_and(|i| i < g.discs.len()))
                {
                    self.emit(
                        json!({"event":"command_error","text":"El disco no existe en la partida"}),
                    );
                    return Ok(true);
                }
                let mut mask = 0u16;
                let mut values = W::default();
                for (i, x) in patch.floats().into_iter().enumerate() {
                    if let Some(x) = x {
                        mask |= 1 << i;
                        values.put(x);
                    }
                }
                for (i, x) in [patch.color, patch.c_mask, patch.c_group]
                    .into_iter()
                    .enumerate()
                {
                    if let Some(x) = x {
                        mask |= 1024 << i;
                        values.put(x);
                    }
                }
                if mask != 0 {
                    let mut w = W::tag(23);
                    w.put(id);
                    w.put(player as u8);
                    w.put(mask);
                    w.raw(&values.0);
                    self.submit(0, w.0, 0)?;
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}
