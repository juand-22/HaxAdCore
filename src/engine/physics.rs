use super::wire::*;
use std::ops::{Add, Mul, Sub};
impl Add for V {
    type Output = V;
    fn add(self, b: V) -> V {
        V {
            x: self.x + b.x,
            y: self.y + b.y,
        }
    }
}
impl Sub for V {
    type Output = V;
    fn sub(self, b: V) -> V {
        V {
            x: self.x - b.x,
            y: self.y - b.y,
        }
    }
}
impl Mul<f64> for V {
    type Output = V;
    fn mul(self, k: f64) -> V {
        V {
            x: self.x * k,
            y: self.y * k,
        }
    }
}
impl V {
    fn dot(self, b: V) -> f64 {
        self.x * b.x + self.y * b.y
    }
    fn cross(self, b: V) -> f64 {
        self.x * b.y - self.y * b.x
    }
    fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
    fn unit(self) -> V {
        let n = self.len();
        if n > 0. {
            V {
                x: self.x / n,
                y: self.y / n,
            }
        } else {
            V::default()
        }
    }
}
impl Segment {
    pub fn prepare(&mut self, a: V, b: V) {
        self.geometry = if self.curve.is_finite() {
            let origin = self.center(a, b);
            SegmentGeometry {
                a: a - origin,
                b: b - origin,
                origin,
                radius: (a - origin).len(),
            }
        } else {
            let d = b - a;
            SegmentGeometry {
                a,
                b,
                origin: V { x: d.y, y: -d.x }.unit(),
                radius: 0.,
            }
        };
    }
    pub fn center(&self, a: V, b: V) -> V {
        let d = (b - a) * 0.5;
        a + d + V { x: -d.y, y: d.x } * self.curve
    }
}
impl Body {
    fn accepts(&self, m: Material) -> bool {
        self.group & m.mask != 0 && self.mask & m.group != 0
    }
    fn reflect(&mut self, n: V, depth: f64, bounce: f64) {
        if depth < 0. {
            return;
        }
        self.p = self.p + n * depth;
        let vn = self.v.dot(n);
        if vn < 0. {
            self.v = self.v - n * (vn * (1. + self.bounce * bounce))
        }
    }
    fn wall(&mut self, s: &Segment) {
        if !self.accepts(s.m) {
            return;
        }
        let SegmentGeometry {
            a,
            b,
            origin,
            radius,
        } = s.geometry;
        let (mut n, mut distance) = if s.curve.is_finite() {
            let d = self.p - origin;
            let side = if s.curve > 0. { 1. } else { -1. };
            if (a.cross(d) * side > 0. && d.cross(b) * side > 0.) == (s.curve <= 0.)
                || d.dot(d) == 0.
            {
                return;
            }
            let length = d.len();
            (
                V {
                    x: d.x / length,
                    y: d.y / length,
                },
                length - radius,
            )
        } else {
            let d = b - a;
            if (self.p - a).dot(d) <= 0. || (self.p - b).dot(d) >= 0. {
                return;
            }
            let n = origin;
            (n, n.dot(self.p - b))
        };
        if s.bias < 0. || (s.bias == 0. && distance < 0.) {
            n = n * (-1.);
            distance = -distance
        }
        if distance >= -s.bias.abs() && distance < self.r {
            self.reflect(n, self.r - distance, s.m.bounce)
        }
    }
}
fn integrate(bodies: &mut [Body], map: &Map, dt: f64) {
    for b in bodies.iter_mut() {
        b.p = b.p + b.v * dt;
        b.v = (b.v + b.gravity) * b.damping
    }
    for i in 0..bodies.len() {
        let (head, rest) = bodies.split_at_mut(i + 1);
        let a = &mut head[i];
        for b in rest {
            if a.mask & b.group == 0 || b.mask & a.group == 0 || a.mass + b.mass == 0. {
                continue;
            }
            let delta = a.p - b.p;
            let r = a.r + b.r;
            let squared = delta.dot(delta);
            if squared > r * r || squared == 0. {
                continue;
            }
            let distance = squared.sqrt();
            let n = V {
                x: delta.x / distance,
                y: delta.y / distance,
            };
            let share = a.mass / (a.mass + b.mass);
            let pen = r - distance;
            a.p = a.p + n * (pen * share);
            b.p = b.p - n * (pen - pen * share);
            let speed = n.dot(a.v - b.v);
            if speed < 0. {
                let impulse = speed * (1. + a.bounce * b.bounce);
                a.v = a.v - n * (impulse * share);
                b.v = b.v + n * (impulse - impulse * share)
            }
        }
        if a.mass == 0. {
            continue;
        }
        for p in &map.planes {
            let depth = p.d - p.n.dot(a.p) + a.r;
            if a.accepts(p.m) && depth > 0. {
                a.reflect(p.n, depth, p.m.bounce)
            }
        }
        for s in &map.segments {
            a.wall(s)
        }
        for v in &map.vertices {
            let d = a.p - v.p;
            if a.accepts(v.m) && d.dot(d) > 0. && d.dot(d) <= a.r * a.r {
                a.reflect(d.unit(), a.r - d.len(), v.m.bounce)
            }
        }
    }
    for _ in 0..2 {
        for j in &map.joints {
            let (i, k) = (j.a.min(j.b) as usize, j.a.max(j.b) as usize);
            if k >= bodies.len() || i == k {
                continue;
            }
            let (l, r) = bodies.split_at_mut(k);
            let (a, b) = if j.a < j.b {
                (&mut l[i], &mut r[0])
            } else {
                (&mut r[0], &mut l[i])
            };
            let d = a.p - b.p;
            let dist = d.len();
            if dist == 0. {
                continue;
            }
            let (target, side) = if j.min >= j.max {
                (j.min, 0.)
            } else if dist <= j.min {
                (j.min, 1.)
            } else if dist >= j.max {
                (j.max, -1.)
            } else {
                continue;
            };
            let n = V {
                x: d.x / dist,
                y: d.y / dist,
            };
            let err = target - dist;
            if j.strength.is_finite() {
                let impulse = n * (0.5 * j.strength * err);
                a.v = a.v + impulse * a.mass;
                b.v = b.v - impulse * b.mass
            } else {
                let f = if a.mass + b.mass == 0. {
                    0.5
                } else {
                    a.mass / (a.mass + b.mass)
                };
                let correction = err * f;
                a.p = a.p + n * correction * 0.5;
                b.p = b.p - n * (err - correction) * 0.5;
                let dv = n.dot(a.v - b.v);
                if side * dv <= 0. {
                    a.v = a.v - n * (dv * f);
                    b.v = b.v + n * (dv - dv * f)
                }
            }
        }
    }
}
impl Room {
    pub fn start(&mut self) {
        for p in &mut self.players {
            p.disc = -1;
            p.number = 0;
        }
        self.game = Some(Match {
            discs: self.arena.1.discs.clone(),
            conceded: 1,
            ..Default::default()
        });
        self.reset();
    }
    pub fn remove_disc(&mut self, i: usize) {
        let idx = self.players[i].disc;
        self.players[i].disc = -1;
        if let Some(g) = &mut self.game {
            if (idx as usize) < g.discs.len() {
                g.discs.remove(idx as usize);
                for p in &mut self.players {
                    if p.disc > idx {
                        p.disc -= 1
                    }
                }
            }
        }
    }
    pub fn spawn(&mut self, i: usize, n: usize) {
        let Some(g) = &mut self.game else { return };
        let m = &self.arena.1;
        let s = &m.settings;
        let p = &mut self.players[i];
        if p.team == 0 || (p.disc < 0 && g.discs.len() >= 255) {
            return;
        }
        let points = if p.team == 1 { &m.red } else { &m.blue };
        let pos = points.get(n).or(points.last()).copied().unwrap_or(V {
            x: if p.team == 1 { -m.spawn } else { m.spawn },
            y: n.div_ceil(2) as f64 * if n % 2 == 1 { 55. } else { -55. },
        });
        p.input = 0;
        p.kicking = 0;
        p.number = n as i32 + 1;
        let body = Body {
            p: pos,
            gravity: s.gravity,
            r: s.r,
            bounce: s.bounce,
            mass: s.mass,
            damping: s.damping,
            mask: 39,
            group: if p.team == 1 { 2 } else { 4 } | s.group,
            ..Default::default()
        };
        if let Some(previous) = g.discs.get_mut(p.disc as usize) {
            *previous = body;
        } else {
            p.disc = g.discs.len() as i16;
            g.discs.push(body);
        }
    }
    fn reset(&mut self) {
        let m = &self.arena.1;
        let Some(g) = &mut self.game else { return };
        g.phase = 0;
        for (i, b) in m.discs.iter().enumerate() {
            if i == 0 || m.full != 0 {
                if let Some(v) = g.discs.get_mut(i) {
                    *v = b.clone()
                }
            }
        }
        let mut count = [0; 3];
        for i in 0..self.players.len() {
            let t = self.players[i].team.min(2) as usize;
            self.spawn(i, count[t]);
            count[t] += 1
        }
    }
    pub fn step(&mut self, dt: f64) -> Option<&'static str> {
        self.step_with_kicks(dt, |_| {})
    }
    pub fn step_with_kicks(&mut self, dt: f64, mut kick: impl FnMut(u32)) -> Option<&'static str> {
        let g = self.game.as_mut()?;
        if g.pause > 0 {
            if g.pause < 120 {
                g.pause -= 1
            }
            return None;
        }
        let map = &self.arena.1;
        let s = &map.settings;
        let mut sound = None;
        for p in &mut self.players {
            let idx = p.disc as usize;
            let Some(body) = g.discs.get(idx) else {
                continue;
            };
            let (pos, r, mass) = (body.p, body.r, body.mass);
            let mut recoil = V::default();
            if p.input & 16 == 0 {
                p.kicking = 0
            }
            p.cool = p.cool.saturating_sub(1);
            if p.charge < self.burst {
                p.charge += 1
            }
            if p.kicking != 0 && p.cool == 0 && p.charge >= 0 {
                for (k, other) in g.discs.iter_mut().enumerate() {
                    let d = other.p - pos;
                    if k != idx && other.group & 64 != 0 && d.len() - other.r - r < 4. {
                        let direction = d.unit();
                        other.v = other.v + direction * s.kick * other.mass;
                        recoil = recoil - direction * s.back * mass;
                        if k == 0 {
                            kick(p.id.0);
                        }
                        p.kicking = 0;
                        sound = Some("kick");
                    }
                }
                if p.kicking == 0 {
                    p.cool = self.min;
                    p.charge -= self.rate as i16
                }
            }
            let b = &mut g.discs[idx];
            let key = |n| if p.input & n != 0 { 1. } else { 0. };
            let dir = V {
                x: key(8) - key(4),
                y: key(2) - key(1),
            }
            .unit();
            b.v = b.v + recoil + dir * if p.kicking != 0 { s.kacc } else { s.acc };
            b.damping = if p.kicking != 0 { s.kdamp } else { s.damping };
        }
        // Most stadiums have a single scoring ball. Allocate only for extra balls.
        let mut scoring = g
            .discs
            .iter()
            .filter(|d| d.group & 128 != 0 && g.phase == 1)
            .map(|d| d.p);
        let first = scoring.next();
        let others = if first.is_some() {
            scoring.collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let before = first.into_iter().chain(others);
        integrate(&mut g.discs, map, dt);
        if g.phase <= 1 {
            for p in &self.players {
                if let Some(b) = g.discs.get_mut(p.disc as usize) {
                    b.mask = 39
                        | if g.phase == 0 {
                            if g.conceded == 1 {
                                8
                            } else {
                                16
                            }
                        } else {
                            0
                        }
                }
            }
        }
        let expired =
            |g: &Match| self.time > 0 && g.time >= 60. * self.time as f64 && g.red != g.blue;
        match g.phase {
            0 => {
                if g.discs.first().is_some_and(|b| b.v.dot(b.v) > 0.) {
                    g.phase = 1
                }
            }
            1 => {
                g.time += 1. / 60.;
                for (b, a) in g.discs.iter().filter(|d| d.group & 128 != 0).zip(before) {
                    for goal in &map.goals {
                        let d = goal.b - goal.a;
                        let v = b.p - a;
                        if ((a - goal.a).cross(d) > 0.) != ((b.p - goal.a).cross(d) > 0.)
                            && ((goal.a - b.p).cross(v) < 0.) != ((goal.b - b.p).cross(v) < 0.)
                        {
                            g.phase = 2;
                            g.delay = 150;
                            g.conceded = goal.team;
                            if goal.team == 1 {
                                g.blue += 1
                            } else {
                                g.red += 1
                            }
                            return Some("goal");
                        }
                    }
                }
                if expired(g) {
                    g.phase = 3;
                    g.delay = 300
                }
            }
            2 | 3 => {
                g.delay -= 1;
                if g.delay <= 0 {
                    if g.phase == 3 {
                        self.game = None;
                        for p in &mut self.players {
                            p.disc = -1;
                            p.number = 0;
                        }
                    } else if expired(g)
                        || (self.score > 0 && g.red.max(g.blue) >= self.score as u32)
                    {
                        g.phase = 3;
                        g.delay = 300
                    } else {
                        self.reset()
                    }
                }
            }
            _ => {}
        }
        sound
    }
}
