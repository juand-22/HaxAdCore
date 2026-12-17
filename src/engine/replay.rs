use super::{
    events::{payload, Event},
    wire::*,
};
pub struct Tape {
    pub initial: Room,
    pub events: Vec<Event>,
    pub start: u32,
    pub duration: u32,
    pub cursor: usize,
    pub goals: Vec<(u32, u8)>,
}
impl Tape {
    pub fn new(room: &Room, start: u32) -> Self {
        Self {
            initial: room.clone(),
            events: vec![],
            start,
            duration: 0,
            cursor: 0,
            goals: vec![],
        }
    }
    pub fn encode(&self, end: u32) -> Result<Vec<u8>> {
        let mut data = W::default();
        data.put(self.goals.len().min(65535) as u16);
        let mut last = self.start;
        for &(t, team) in self.goals.iter().take(65535) {
            data.var(t.saturating_sub(last));
            data.put(team);
            last = t
        }
        self.initial.write(&mut data);
        last = self.start;
        for e in &self.events {
            data.var(e.tick.saturating_sub(last));
            last = e.tick;
            data.put(e.by);
            data.raw(&e.data)
        }
        let mut file = W::default();
        file.raw(b"HBR2");
        file.put(3u32);
        file.put(end.saturating_sub(self.start));
        file.raw(&pack(&data.0)?);
        Ok(file.0)
    }
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let mut r = R(bytes);
        if r.take(4)? != b"HBR2" || r.int()? != 3 {
            return Err("Repetición HBR2 no compatible".into());
        }
        let duration = r.int()?;
        let data = unpack(r.0)?;
        let mut r = R(&data);
        for _ in 0..r.short()? {
            r.var()?;
            r.byte()?;
        }
        let initial: Room = r.get()?;
        let mut tape = Self::new(&initial, 0);
        tape.duration = duration;
        let mut frame = 0u32;
        while !r.0.is_empty() {
            frame = frame.checked_add(r.var()?).ok_or("Tiempo inválido")?;
            let mut e = Event::new(r.short()?, payload(&mut r)?);
            e.tick = frame;
            tape.events.push(e);
            if tape.events.len() > 1_000_000 {
                return Err("Demasiados eventos en la repetición".into());
            }
        }
        Ok(tape)
    }
}
