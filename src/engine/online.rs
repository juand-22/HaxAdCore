use super::*;
impl Session {
    fn status(&self, n: i32) {
        self.emit(json!({"event":"connection","state":n}))
    }
    pub(super) fn listing(&mut self) -> Result<()> {
        if self.c["public"] != true || self.c["offline"] == true {
            return Ok(());
        }
        let mut w = W::tag(7);
        w.raw(&9u16.to_le_bytes());
        for s in [strval(&self.c, "name"), strval(&self.c["geo"], "flag")] {
            let mut text = s;
            while cesu8::to_cesu8(text).len() > 255 {
                text = &text[..text.char_indices().next_back().unwrap().0];
            }
            let b = cesu8::to_cesu8(text);
            w.put(b.len() as u8);
            w.raw(&b)
        }
        for k in ["lat", "lon"] {
            w.raw(&(self.c["geo"][k].as_f64().unwrap_or(0.) as f32).to_le_bytes())
        }
        w.put(optional(&self.c, "password").is_some() as u8);
        w.put(self.c["max"].as_u64().unwrap_or(12) as u8);
        w.put(self.room.players.len() as u8);
        self.net.ws(w.0)
    }
    pub fn network(&mut self) -> Result<()> {
        // Bound each batch so a burst of packets cannot starve keyboard events.
        for _ in 0..128 {
            let Some(message) = self
                .net
                .ready
                .take()
                .or_else(|| self.net.rx.try_recv().ok())
            else {
                break;
            };
            let v = match message {
                crate::transport::Incoming::Signal(v) => v,
                crate::transport::Incoming::Packet(id, raw) => {
                    if self.net.peers.contains_key(&id) {
                        if self.guest {
                            self.receive(&raw)?;
                        } else if self.host_packet(id, &raw).is_err() {
                            self.disconnect(id)?;
                        }
                    }
                    continue;
                }
            };
            let id = v["id"].as_u64().unwrap_or(0);
            let data = &v["data"];
            if id != self.net.socket && !self.net.peers.contains_key(&id) {
                continue;
            }
            match strval(&v, "event") {
                "http" => {
                    let d = &data["data"];
                    if d["action"] == "recaptcha" {
                        self.emit(json!({"event":"error","code":38}));
                        self.quit = true;
                        return Ok(());
                    }
                    let base = strval(d, "url").trim_end_matches('/');
                    if base.is_empty() {
                        return Err("HaxBall no autorizó la creación de la sala".into());
                    }
                    let path = if base.ends_with("/host") { "" } else { "/host" };
                    self.net.call(
                        id,
                        "socket",
                        json!(format!("{base}{path}?token={}", strval(d, "token"))),
                    )?;
                }
                "open" => {
                    self.net.signal_ready = true;
                    if self.guest {
                        self.status(1)
                    } else {
                        self.listing()?
                    }
                }
                "message" => {
                    let raw: Vec<u8> = serde_json::from_value(data.clone())?;
                    match self.net.signal_packet(&raw, &self.c) {
                        Ok(Some(link)) => {
                            self.link = link;
                            self.enter();
                        }
                        Ok(None) => {}
                        Err(e) if self.guest => return Err(e),
                        Err(_) => {}
                    }
                }
                "close" | "error" => {
                    if self.guest
                        && self
                            .net
                            .peers
                            .get(&self.net.client)
                            .is_some_and(|p| p.remote)
                    {
                        continue;
                    }
                    if data == 4004 {
                        self.emit(json!({"event":"error","code":38}));
                        self.quit = true;
                        return Ok(());
                    }
                    return Err(match data.as_u64() {
                        Some(4001) => "La sala ya está cerrada.",
                        Some(4100) => "La sala está llena.",
                        Some(4101) => "Contraseña incorrecta.",
                        Some(4102) => "Estás bloqueado en esta sala.",
                        Some(4103) => "Versión incompatible.",
                        _ => "Se perdió la conexión con el servidor de salas.",
                    }
                    .into());
                }
                "candidate" => self.net.candidate(id, data.clone())?,
                "dcopen" => {
                    let peer = self.net.peers.get_mut(&id).unwrap();
                    peer.channels |= 1 << data["index"].as_u64().unwrap_or(0);
                    if peer.channels == 7 {
                        if self.guest {
                            self.status(2);
                            self.net.last_data = Instant::now();
                            self.net.close(self.net.socket)
                        } else {
                            self.net.challenge(id)?
                        }
                    }
                }
                "dcclose" => {
                    if self.guest {
                        return Err("El anfitrión cerró la conexión WebRTC.".into());
                    }
                    self.disconnect(id)?;
                }
                "state" if data == "failed" && self.open => {
                    if self.guest {
                        return Err("Se perdió la conexión WebRTC.".into());
                    }
                    self.disconnect(id)?;
                }
                _ => {}
            }
        }
        let ids: Vec<_> = self.net.peers.keys().copied().collect();
        for id in ids {
            let p = &self.net.peers[&id];
            let age = p.since.unwrap().elapsed().as_millis();
            if !p.announced && self.net.signal_ready && (p.gathered || age >= 1000) {
                self.net.announce(id, &self.c)?
            } else if self.guest
                && p.remote
                && p.channels != 7
                && age > if self.net.reverse { 12000 } else { 6500 }
            {
                if self.net.reverse {
                    return Err("El anfitrión respondió, pero no se pudo establecer una ruta WebRTC directa ni inversa.".into());
                }
                self.status(-1);
                self.net.close(id);
                self.net.close(self.net.socket);
                self.net.socket += 2;
                self.net.client += 2;
                self.net.reverse = true;
                self.net.signal_ready = false;
                self.net.connect(&self.c)?;
            } else if !self.guest && p.player.is_none() && age > 15000 {
                self.disconnect(id)?
            }
        }
        if !self.open && self.net.start.elapsed().as_secs() > 30 {
            return Err("La sala no respondió en 30 segundos.".into());
        }
        if self.guest && self.open {
            if self.net.last_data.elapsed().as_secs() > 12 {
                return Err("La sala dejó de enviar el estado de la partida.".into());
            }
            while self
                .net
                .probes
                .front()
                .is_some_and(|sent| self.now() - sent >= 2000.)
            {
                self.net.probes.pop_front();
                self.emit(json!({"event":"ping_timeout"}));
            }
            if self.net.last_ping.elapsed().as_millis() >= 1000 {
                self.net.last_ping = Instant::now();
                let mut w = W::tag(2);
                let stamp = self.now();
                self.net.probes.push_back(stamp);
                w.put(stamp);
                w.var(self.ping as u32);
                self.net.send(self.net.client, 2, &w.0)?;
            }
        }
        if self.host && self.net.signal_ready && self.net.last_ping.elapsed().as_secs() >= 40 {
            self.net.ws(vec![8])?;
            self.net.last_ping = Instant::now()
        }
        Ok(())
    }
    fn disconnect(&mut self, id: u64) -> Result<()> {
        let player = self.net.peers.get(&id).and_then(|p| p.player);
        self.net.close(id);
        if let Some(pid) = player {
            let mut w = W::tag(6);
            w.put(pid as u32);
            w.put(None::<String>);
            w.put(0u8);
            self.submit(0, w.0, 0)?;
        }
        Ok(())
    }
    // Assign an order before broadcasting. A later key release cannot pass its press.
    pub(super) fn schedule_input(
        &mut self,
        by: u16,
        data: Vec<u8>,
        seq: u32,
        requested: u32,
    ) -> Result<()> {
        let latest = self
            .net
            .pending
            .iter()
            .rev()
            .find(|e| e.by == by)
            .map_or(self.tick, |e| e.tick);
        let tick = requested.clamp(latest, self.tick.saturating_add(20));
        if tick == self.tick {
            return self.submit(by, data, seq);
        }
        if self.net.pending.len() >= 8192 {
            return Err("Demasiadas entradas en espera".into());
        }
        let end = self.net.pending.partition_point(|e| e.tick <= tick);
        let order = end
            .checked_sub(1)
            .and_then(|i| self.net.pending.get(i))
            .filter(|e| e.tick == tick)
            .map_or(0, |e| e.order + 1);
        let e = Event {
            by,
            seq,
            tick,
            order,
            data,
        };
        let mut packet = W::tag(2);
        e.write(&mut packet);
        self.net.broadcast(1, &packet.0);
        self.prediction = None;
        self.net.pending.insert(end, e);
        Ok(())
    }
    fn host_packet(&mut self, id: u64, raw: &[u8]) -> Result<()> {
        let mut r = R(raw);
        let kind = r.byte()?;
        let p = &self.net.peers[&id];
        if let Some(pid) = p.player {
            if kind == 2 {
                let stamp = r.get::<f64>()?;
                let ping = r.var()?.min(9999);
                self.pings.insert(pid.into(), ping);
                let mut w = W::tag(4);
                w.put(self.tick as f64 + self.fraction + 4.);
                w.put(stamp);
                self.net.send(id, 2, &w.0)?;
            } else if kind == 1 {
                let requested = r.int()?;
                let seq = r.int()?;
                let data = events::payload(&mut r)?;
                let admin = self
                    .room
                    .index(pid.into())
                    .is_some_and(|i| self.room.players[i].admin != 0);
                let target = || R(&data[1..]).int().unwrap_or(0);
                if matches!(data[0], 1 | 3 | 4 | 16 | 18)
                    || (data[0] == 12 && target() == pid as u32 && self.room.locked == 0)
                    || (admin && matches!(data[0], 6..=15 | 19 | 21))
                {
                    if matches!(data[0], 6 | 14) && target() == 0 {
                        return Ok(());
                    }
                    if self.headless && !matches!(data[0], 1 | 16) {
                        self.emit(json!({"event":"activity","by":pid}));
                    }
                    if data[0] == 4 {
                        let text = R(&data[1..]).text()?;
                        if text.encode_utf16().count() > 140 {
                            return Ok(());
                        }
                        if let Some(s) = &self.services {
                            if s.is_command(&text) {
                                self.emit(json!({"event":"quick_command","by":pid,"text":text}));
                                return Ok(());
                            }
                            let filter = s.filter.lock().unwrap().clone();
                            if let Some(f) = filter {
                                if !std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                    f(pid.into(), &text)
                                }))
                                .unwrap_or(false)
                                {
                                    self.emit(json!({"event":"chat","by":pid,"text":text}));
                                    return Ok(());
                                }
                            }
                            let name = self.room.index(pid.into())
                                .and_then(|i| self.room.players[i].name.as_deref())
                                .unwrap_or_default();
                            if let Some((line, color, style)) = s.role_chat(pid.into(), name, &text) {
                                // Keep the original PlayerChat for room logic. Broadcast only
                                // the decorated line, after command handling and chat filtering.
                                self.emit(json!({"event":"chat","by":pid,"text":text}));
                                let mut w = W::tag(0);
                                w.text(&line);
                                w.put(color);
                                w.put(style);
                                w.put(crate::Sound::Chat as u8);
                                return self.submit(0, w.0, 0);
                            }
                        }
                    }
                    if data[0] == 3 {
                        self.schedule_input(pid, data, seq, requested)?;
                    } else {
                        self.submit(pid, data, seq)?;
                    }
                }
            }
            return Ok(());
        }
        if kind != 0 || p.challenge.is_empty() {
            return Err("Sin identificar".into());
        }
        let auth = network::verify(r.blob()?, &p.challenge)?;
        if auth.is_some() && self.net.bans.values().any(|(_, a)| *a == auth) {
            return Err("Banned".into());
        }
        let mut profile = R(r.blob()?);
        let name = profile.text()?;
        let flag = profile.text()?;
        let avatar: Option<String> = profile.get()?;
        if name.encode_utf16().count() > 25
            || flag.len() > 3
            || avatar
                .as_ref()
                .is_some_and(|s| s.encode_utf16().count() > 2)
        {
            return Err("Perfil inválido".into());
        }
        let pid = self.net.next_id;
        self.net.next_id = pid.checked_add(1).ok_or("Sala agotada")?;
        let mut w = W::tag(5);
        w.put(pid as u32);
        w.put(Some(name));
        w.put(Some(flag));
        w.put(avatar);
        self.net.peers.get_mut(&id).unwrap().auth = auth;
        self.joining_peer = Some((pid, id));
        let joined = self.submit(0, w.0, 0);
        self.joining_peer = None;
        joined?;
        self.net.peers.get_mut(&id).unwrap().player = Some(pid);
        let mut snap = W::default();
        snap.put(pid);
        snap.put(self.tick);
        snap.put(self.net.total);
        snap.var(self.net.order);
        self.room.write(&mut snap);
        for event in &self.net.pending {
            event.write(&mut snap);
        }
        let mut reply = W::tag(1);
        reply.raw(&pack(&snap.0)?);
        self.net.send(id, 0, &reply.0)?;
        self.listing()?;
        Ok(())
    }
    fn receive(&mut self, raw: &[u8]) -> Result<()> {
        let mut r = R(raw);
        match r.byte()? {
            0 => self.net.authenticate(&self.home, &self.c, &mut r)?,
            1 => {
                let bytes = unpack(r.0)?;
                let mut r = R(&bytes);
                self.me = r.short()?.into();
                self.tick = r.int()?;
                self.net.clock.reset(self.now() * 0.06, self.tick);
                self.net.total = r.int()?;
                self.net.order = r.var()?;
                self.prediction = None;
                self.room = r.get()?;
                while !r.0.is_empty() {
                    self.enqueue(Event::read(&mut r)?)?
                }
                self.net.last_data = Instant::now();
                self.net.connected = true;
                self.enter();
                self.sync()?;
            }
            2 => {
                let e = Event::read(&mut r)?;
                if e.by as u32 == self.me && matches!(e.data[0], 3 | 23) {
                    self.prediction = None;
                }
                if e.by as u32 == self.me {
                    self.net.predicted.retain(|v| v.seq != e.seq)
                }
                self.enqueue(e)?;
                self.sync()?;
            }
            3 => {
                let tick = r.int()?;
                let count = r.int()?;
                self.net.expected.push((tick, count));
                self.sync()?;
            }
            4 => {
                let frame = r.get::<f64>()?;
                let time = r.get::<f64>()?;
                let now = self.now();
                if !time.is_finite() || time > now || !frame.is_finite() {
                    return Ok(());
                }
                let sample = (now - time).min(2000.);
                self.ping = if self.ping > 0. {
                    0.8 * self.ping + 0.2 * sample
                } else {
                    sample
                };
                self.net.clock.sample(frame, time * 0.06, now * 0.06);
                self.controller.ping(sample, self.ping);
                // Probe accounting is only for the HUD, never a gate on simulation time.
                if let Some(index) = self.net.probes.iter().position(|&t| t == time) {
                    self.net.probes.remove(index);
                    if sample >= 2000. {
                        self.emit(json!({"event":"ping_timeout"}));
                    } else {
                        self.emit(json!({"event":"ping_sample","ms":sample}));
                    }
                }
            }
            5 => {
                r.byte()?;
                return Err(format!("Expulsado de la sala. {}", r.text()?).into());
            }
            6 => self.apply(Event::new(0, events::payload(&mut r)?))?,
            _ => {}
        }
        Ok(())
    }
    // Data channel 1 is unordered. Keep each (tick, order) exactly once.
    pub(super) fn enqueue(&mut self, e: Event) -> Result<()> {
        if matches!(e.data.first(), Some(3 | 23)) {
            self.prediction = None;
        }
        let key = (e.tick, e.order);
        if self.net.connected && key < (self.tick, self.net.order) {
            return Ok(());
        }
        let q = &mut self.net.pending;
        if q.len() >= 8192 {
            return Err("Demasiados eventos pendientes".into());
        }
        if q.back().is_none_or(|last| (last.tick, last.order) < key) {
            q.push_back(e);
        } else if let Err(pos) = q.binary_search_by_key(&key, |p| (p.tick, p.order)) {
            q.insert(pos, e);
        }
        Ok(())
    }
    pub(super) fn sync(&mut self) -> Result<()> {
        if !self.net.connected {
            return Ok(());
        }
        if self.net.pending.len() > 8192 || self.net.expected.len() > 512 {
            return Err("El anfitrión dejó de sincronizar la partida.".into());
        }
        while self
            .net
            .pending
            .front()
            .is_some_and(|e| (e.tick, e.order) < (self.tick, self.net.order))
        {
            self.net.pending.pop_front();
        }
        let advance =
            self.net
                .expected
                .iter()
                .filter(|(t, n)| {
                    *t > self.tick
                        && *t - self.tick <= 1800
                        && *n
                            == self.net.total.wrapping_add(self.net.order).wrapping_add(
                                self.net.pending.partition_point(|e| e.tick < *t) as u32,
                            )
                })
                .map(|v| v.0)
                .max()
                .unwrap_or(self.tick);
        while self.tick < advance {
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
            self.advance()?;
            self.net.last_data = Instant::now();
        }
        while self
            .net
            .pending
            .front()
            .is_some_and(|e| e.tick == self.tick && e.order == self.net.order)
        {
            let e = self.net.pending.pop_front().unwrap();
            self.apply(e)?;
            self.net.order += 1;
        }
        self.net.expected.retain(|(t, _)| *t > self.tick);
        self.net.predicted.retain(|e| e.tick >= self.tick);
        Ok(())
    }
}
