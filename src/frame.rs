use serde::Deserialize;
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};
#[derive(Deserialize, Default)]
pub struct Field {
    pub w: f32,
    pub h: f32,
    pub bw: f32,
    pub bh: f32,
    pub radius: f32,
    #[serde(deserialize_with = "segments")]
    pub lines: Vec<[f32; 5]>,
    #[serde(default)]
    pub kind: u32,
    #[serde(default)]
    pub bg: u32,
    #[serde(default)]
    pub corner: f32,
}
#[derive(Clone, Copy)]
pub struct Uniform {
    pub angle: u8,
    pub text: u32,
    pub colors: [u32; 3],
    pub count: u8,
}
#[derive(Deserialize)]
pub struct Disc {
    #[serde(skip)]
    pub uniform: Option<Uniform>,
    #[serde(skip)]
    pub team_color: Option<u32>,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    #[serde(skip)]
    pub turn: Option<[f32; 3]>,
    pub r: f32,
    pub color: i64,
    pub id: Option<u32>,
    #[serde(default)]
    pub avatar: Option<u8>,
    #[serde(skip)]
    pub color_avatar: bool,
    #[serde(default)]
    pub typing: bool,
    pub me: bool,
    pub kick: bool,
}
#[derive(Deserialize, Default)]
pub struct Frame {
    #[serde(skip)]
    pub input_ns: u64,
    #[serde(skip)]
    pub plain_teams: bool,
    #[serde(default)]
    pub view: Option<[f32; 4]>,
    #[serde(default)]
    pub zoom: Option<f32>,
    #[serde(default)]
    pub fps: bool,
    #[serde(default)]
    pub follow: bool,
    #[serde(default)]
    pub joints: Vec<(usize, usize, i32)>,
    #[serde(skip)]
    pub playback_rate: Option<f32>,
    #[serde(default)]
    pub field: Arc<Field>,
    pub discs: Vec<Disc>,
    pub red: u32,
    pub blue: u32,
    pub time: u32,
    pub paused: bool,
    #[serde(skip)]
    pub resume_seconds: u8,
    pub input: u32,
}
impl Disc {
    pub fn position(&self, dt: f32) -> (f32, f32) {
        let [remaining, dx, dy] = self.turn.unwrap_or([1., self.vx, self.vy]);
        let first = dt.min(remaining);
        let second = (dt - first).min(1.);
        (
            self.x + self.vx * first + dx * second,
            self.y + self.vy * first + dy * second,
        )
    }
}
impl Frame {
    // Statistics only: history must never influence a rendered position.
    pub fn correction_count(&self, old: &Frame, age: f32) -> u32 {
        if self.paused
            || old.paused
            || age > 0.025
            || !Arc::ptr_eq(&self.field, &old.field)
            || (self.red, self.blue) != (old.red, old.blue)
        {
            return 0;
        }
        let dt = old.elapsed_ticks(age);
        let mut corrections = 0;
        for (next, prev) in self.discs.iter().zip(&old.discs) {
            if next.me || next.id.is_none() || next.id != prev.id || next.r != prev.r {
                continue;
            }
            let (x, y) = prev.position(dt);
            let err = (x - next.x).powi(2) + (y - next.y).powi(2);
            if err > 0.25 * 0.25 {
                corrections += 1;
            }
        }
        corrections
    }

    pub fn elapsed_ticks(&self, age: f32) -> f32 {
        if self.paused {
            0.
        } else {
            (age * 60. * self.playback_rate.unwrap_or(1.)).min(2.)
        }
    }
}
pub type Latest = Arc<Mutex<Option<(Instant, Frame)>>>;
// Expand each visible stadium arc only on map changes.
fn segments<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<[f32; 5]>, D::Error> {
    use serde::Deserialize;
    let mut lines = Vec::new();
    for data in Vec::<Vec<f32>>::deserialize(d)? {
        match *data.as_slice() {
            [x, y, u, v, color] => lines.push([x, y, u, v, color]),
            [x, y, u, v, color, cx, cy] => {
                let start = (y - cy).atan2(x - cx);
                let span = ((v - cy).atan2(u - cx) - start).rem_euclid(std::f32::consts::TAU);
                let radius = (x - cx).hypot(y - cy);
                let (mut a, mut b) = (x, y);
                for i in 1..=16 {
                    let (s, c) = (start + span * i as f32 / 16.).sin_cos();
                    let (next_x, next_y) = (cx + radius * c, cy + radius * s);
                    lines.push([a, b, next_x, next_y, color]);
                    a = next_x;
                    b = next_y;
                }
            }
            _ => return Err(serde::de::Error::custom("Segmento de estadio inválido")),
        }
    }
    Ok(lines)
}
