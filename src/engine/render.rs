use super::*;
impl Map {
    pub fn field(&self) -> Field {
        let mut lines = vec![];
        for s in &self.segments {
            if s.flags & 8 == 0 || s.color == -1 {
                continue;
            }
            let a = self.vertices[s.a as usize].p;
            let b = self.vertices[s.b as usize].p;
            let mut line = |a: V, b: V| {
                lines.push([
                    a.x as f32,
                    a.y as f32,
                    b.x as f32,
                    b.y as f32,
                    s.color as f32,
                ])
            };
            if s.curve.is_finite() {
                let c = s.center(a, b);
                let start = (a.y - c.y).atan2(a.x - c.x);
                let span = ((b.y - c.y).atan2(b.x - c.x) - start).rem_euclid(std::f64::consts::TAU);
                let radius = (a.x - c.x).hypot(a.y - c.y);
                let mut prev = a;
                for i in 1..=16 {
                    let (sin, cos) = (start + span * i as f64 / 16.).sin_cos();
                    let next = V {
                        x: c.x + cos * radius,
                        y: c.y + sin * radius,
                    };
                    line(prev, next);
                    prev = next
                }
            } else {
                line(a, b)
            }
        }
        Field {
            w: self.width as f32,
            h: self.height as f32,
            bw: self.bw as f32,
            bh: self.bh as f32,
            radius: self.radius as f32,
            kind: self.kind,
            bg: self.bg,
            corner: self.corner as f32,
            lines,
        }
    }
}
impl Room {
    // Prediction only changes physics and input. Leave names, credentials and
    // display metadata in the authoritative room instead of cloning every string.
    fn motion_copy(&self) -> Self {
        Self {
            arena: self.arena.clone(),
            game: self.game.clone(),
            score: self.score,
            time: self.time,
            burst: self.burst,
            rate: self.rate,
            min: self.min,
            players: self
                .players
                .iter()
                .map(|p| Player {
                    id: p.id.clone(),
                    disc: p.disc,
                    team: p.team,
                    input: p.input,
                    kicking: p.kicking,
                    charge: p.charge,
                    cool: p.cool,
                    number: p.number,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }
}
pub(super) struct Prediction {
    base: u32,
    confirmed_inputs: bool,
    end: u32,
    state: Room,
    after: Room,
    pause: i32,
}

impl Session {
    fn predict(&mut self, end: u32) -> Result<Prediction> {
        let pause = self.room.game.as_ref().map_or(0, |g| g.pause);
        let cache = self.prediction.take().filter(|p| {
            // Without speculative inputs, advancing the authoritative room runs
            // exactly the same steps. Any motion event invalidates this cache.
            let reachable = p.base == self.tick
                || (p.confirmed_inputs && self.tick > p.base && self.tick <= p.end);
            reachable && p.end <= end && p.pause == pause
        });
        if let Some(cached) = cache.as_ref() {
            if cached.end == end {
                return Ok(cache.unwrap());
            }
        }
        // A cached state includes inputs for its end tick, but has not stepped it.
        let (mut state, start) = if let Some(p) = cache {
            let mut state = p.state;
            state.step(1.);
            (state, p.end + 1)
        } else {
            (self.room.motion_copy(), self.tick)
        };
        let mut inputs = self
            .net
            .pending
            .iter()
            .chain(&self.net.predicted)
            .filter(|e| {
                e.tick >= start
                    && e.tick <= end.saturating_add(1)
                    && matches!(e.data.first(), Some(3 | 23))
            })
            .collect::<Vec<_>>();
        inputs.sort_by_key(|e| (e.tick, e.order));
        let mut inputs = inputs.into_iter().peekable();
        for tick in start..=end {
            while let Some(e) = inputs.next_if(|e| e.tick <= tick) {
                state.apply(e)?;
            }
            if tick < end {
                state.step(1.);
            }
        }
        let mut after = state.motion_copy();
        after.step(1.);
        self.next_positions.clear();
        if let Some(next) = after
            .game
            .as_ref()
            .filter(|v| !(state.game.as_ref().is_some_and(|g| g.phase >= 2) && v.phase == 0))
        {
            self.next_positions.extend(next.discs.iter().map(|d| d.p));
        }
        for e in inputs {
            after.apply(e)?;
        }
        after.step(1.);
        Ok(Prediction {
            base: self.tick,
            // Online snapshots always restart from the latest confirmed tick.
            confirmed_inputs: !self.guest
                && self.net.predicted.is_empty()
                && self.net.pending.is_empty(),
            end,
            state,
            after,
            pause,
        })
    }

    pub fn roster(&self) {
        self.roster_by(None);
    }
    pub(super) fn roster_by(&self, actor: Option<u32>) {
        let players:Vec<_>=self.room.players.iter().map(|p|{
     let id=p.id.0;
     let avatar=p.override_avatar.clone().or_else(||p.avatar.clone()).filter(|s|!s.is_empty()).unwrap_or_else(||p.number.to_string());
     let mut row=json!({"id":id,"flag":p.flag.as_deref().unwrap_or(""),"team":p.team,"name":p.name.as_deref().unwrap_or(""),"avatar":avatar,"ping":self.pings.get(&id).copied().unwrap_or(0),"admin":p.admin!=0,"typing":self.typing.contains(&id)});
     if self.headless {
         row["input"]=json!(p.input);
         if let Some(d)=self.room.game.as_ref().and_then(|g|g.discs.get(p.disc as usize)){
            row["position"]=json!({"x":d.p.x,"y":d.p.y});
         }
         if let Some(peer)=self.net.peers.iter().find(|(k,v)|v.player.map(u32::from)==Some(id)||self.joining_peer==Some((id as u16,**k))).map(|(_,p)|p){
            row["auth"]=json!(peer.auth);
            row["conn"]=json!(peer.conn);
         }
     }
     row
   }).collect();
        self.emit(json!({"event":"roster","by":actor,"data":{"players":players,"locked":self.room.locked!=0,"me":self.me,"link":self.link,"ping":self.ping as i32,"recording":self.record.is_some(),"timeLimit":self.room.time,"scoreLimit":self.room.score,"stadium":self.room.arena.1.name}}))
    }
    pub fn publish(&mut self) -> Result<()> {
        if !self.open {
            return Ok(());
        }
        if self.playing != self.room.game.is_some() {
            self.playing = !self.playing;
            if !self.playing {
                *self.latest.lock().unwrap() = None;
                self.controller.cancel();
            }
            let by = self.game_actor.take();
            self.emit(json!({"event":if self.playing{"playing"}else{"waiting"},"by":by}));
            self.roster();
        }
        if !self.playing || self.headless {
            return Ok(());
        }
        let stamp = Instant::now();
        let steps = if self.guest {
            (self.net.clock.lead(self.now() * 0.06, self.tick)
                + self.handicap as f64
                + self.extra * 0.06)
                .clamp(0., 66.)
        } else if self.replay.is_some() {
            self.fraction
        } else {
            self.fraction + self.extra.clamp(0., 300.) * 0.06
        };
        let end = self.tick.saturating_add(steps as u32);
        let predicted = self.predict(end)?;
        let state = &predicted.state;
        let after = &predicted.after;
        let Some(g) = &state.game else { return Ok(()) };
        let mut reusable = true;
        if self.controller.active() {
            let player = state.players.iter().find(|p| p.id.0 == self.me);
            let previous = self.controller.kick();
            if let (Some(p), Some(b), Some(d)) = (
                player,
                g.discs.first(),
                player
                    .and_then(|p| g.discs.get(p.disc as usize))
                    .filter(|_| g.pause == 0),
            ) {
                let pos = b.p - d.p;
                let vel = b.v - d.v;
                self.controller.update(
                    crate::InputSample {
                        id: self.me,
                        held: p.input & 16 != 0,
                        consumed: p.input & 16 != 0 && p.kicking == 0,
                        dx: pos.x,
                        dy: pos.y,
                        vx: vel.x,
                        vy: vel.y,
                        radius: b.r + d.r,
                        extrapolation: self.extra,
                    },
                    self.now(),
                );
            } else {
                self.controller.cancel()
            }
            if previous != self.controller.kick() {
                reusable = false;
                self.input()?;
            }
        }
        let mut owners = [None; 256];
        for p in &state.players {
            if let Some(slot) = owners.get_mut(p.disc as usize) {
                *slot = Some(p);
            }
        }
        let discs = g
            .discs
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let p = owners[i];
                let id = p.map(|v| v.id.0);
                let color = match p.map(|v| v.team) {
                    Some(1) => self.room.red.inner.first().copied().unwrap_or(0xe56e56),
                    Some(2) => self.room.blue.inner.first().copied().unwrap_or(0x5689e5),
                    _ => b.color,
                };
                // Sample whole simulation steps, including contacts. Never scale an impulse
                // by the render interval or blend across a goal reset.
                let endpoint = |snapshot: &Room, fallback: V| {
                    snapshot
                        .game
                        .as_ref()
                        .filter(|v| !(g.phase >= 2 && v.phase == 0))
                        .and_then(|v| v.discs.get(i))
                        .map_or(fallback, |d| d.p)
                };
                let q = self.next_positions.get(i).copied().unwrap_or(b.p);
                let r = endpoint(after, q);
                let delta = q - b.p;
                let pos = b.p + delta * steps.fract();
                let kit = p.and_then(|v| match v.team {
                    1 => Some(&self.room.red),
                    2 => Some(&self.room.blue),
                    _ => None,
                });
                let uniform = kit.map(|kit| {
                    let mut colors = [0; 3];
                    let count = kit.inner.len().min(3);
                    colors[..count].copy_from_slice(&kit.inner[..count]);
                    crate::Uniform {
                        angle: kit.angle,
                        text: kit.text as u32,
                        colors: colors.map(|v| v as u32),
                        count: count as u8,
                    }
                });
                crate::Disc {
                    uniform,
                    team_color: p.map(|p| if p.team == 1 { 0xe56e56 } else { 0x5689e5 }),
                    x: pos.x as f32,
                    y: pos.y as f32,
                    vx: delta.x as f32,
                    vy: delta.y as f32,
                    turn: Some([
                        (1. - steps.fract()) as f32,
                        (r.x - q.x) as f32,
                        (r.y - q.y) as f32,
                    ]),
                    r: b.r as f32,
                    id,
                    color: color as i64,
                    me: id == Some(self.me),
                    kick: p.is_some_and(|v| v.kicking != 0),
                    avatar: None,
                    color_avatar: false,
                    typing: false,
                }
            })
            .collect();
        let joints = state
            .arena
            .1
            .joints
            .iter()
            .filter(|j| j.color != -1)
            .map(|j| (j.a as usize, j.b as usize, j.color))
            .collect();
        let frame = Frame {
            field: self.field.clone(),
            discs,
            joints,
            red: g.red,
            blue: g.blue,
            time: g.time as u32,
            input: self.bits,
            input_ns: self.input_ns,
            paused: g.pause > 0,
            resume_seconds: if (1..120).contains(&g.pause) {
                ((g.pause + 59) / 60) as u8
            } else {
                0
            },
            playback_rate: Some(self.speed as f32),
            follow: state.arena.1.follow == 1,
            ..Default::default()
        };
        if reusable {
            self.prediction = Some(predicted);
        }
        *self.latest.lock().unwrap() = Some((stamp, frame));
        Ok(())
    }
}
