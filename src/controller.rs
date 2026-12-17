#[derive(Clone, Copy, Debug)]
pub struct InputSample {
    pub id: u32,
    pub held: bool,
    pub consumed: bool,
    pub dx: f64,
    pub dy: f64,
    pub vx: f64,
    pub vy: f64,
    pub radius: f64,
    pub extrapolation: f64,
}

/// Optional app input logic. Methods run on the simulation thread and must not block.
pub trait InputController: Send + 'static {
    fn ping(&mut self, _raw: f64, _average: f64) {}
    fn cancel(&mut self) {}
    fn active(&self) -> bool {
        false
    }
    fn kick(&self) -> bool {
        false
    }
    fn start(&mut self, _id: u32, _now: f64) {}
    fn update(&mut self, _sample: InputSample, _now: f64) {}
}
impl InputController for () {}
