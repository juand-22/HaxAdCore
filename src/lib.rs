//! HaxAdCore runs one room session at a time on a dedicated thread.
//! Consume events in order and take the newest snapshot independently.
mod controller;
pub mod directory;
mod engine;
mod frame;
pub mod headless;
pub use headless::{
    collision_flags, hb_init, input_flags, CommandArgs, CommandBuilder, CommandMessage,
    CommandOutput, DiscPatch, DiscProperties, MessageExt, Player, Position, RoleBuilder,
    RoomConfig, RoomEvent, RoomHost, Scores, Sound, Style, Team,
};
mod transport;

pub use controller::{InputController, InputSample};
pub use frame::{Disc, Field, Frame, Latest, Uniform};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::mpsc, time::Instant};

pub type Commands = crossbeam_channel::Sender<Value>;
pub type Events = mpsc::Receiver<Value>;
pub type SendResult = Result<(), crossbeam_channel::SendError<Value>>;

/// An independent, headless runtime. Dropping all command senders stops the worker.
pub struct HaxAdCore {
    commands: Commands,
    events: Events,
    latest: Latest,
}
impl HaxAdCore {
    /// Use an existing writable directory for identity and replay files.
    pub fn new(home: impl Into<PathBuf>) -> Self {
        Self::with_controller::<()>(home)
    }
    /// A fresh controller is created for each room.
    pub fn with_controller<C: InputController + Default>(home: impl Into<PathBuf>) -> Self {
        let latest = Latest::default();
        let (commands, events) = engine::spawn::<C>(home.into(), latest.clone());
        Self {
            commands,
            events,
            latest,
        }
    }
    /// Advanced commands use the same local message format as the desktop client.
    pub fn send(&self, command: Value) -> SendResult {
        self.commands.send(command)
    }
    pub fn sandbox(&self, nick: &str, players: u8) -> SendResult {
        self.send(json!({"cmd":"sandbox","nick":nick,"count":players.clamp(1,30)}))
    }
    pub fn join(&self, room_id: &str, nick: &str, password: Option<&str>) -> SendResult {
        self.send(json!({"cmd":"join","nick":nick,"id":room_id,"password":password}))
    }
    /// Creates a room using a host token. Availability is reported via events.
    pub fn host(
        &self,
        name: &str,
        nick: &str,
        token: &str,
        capacity: u8,
        public: bool,
        password: Option<&str>,
    ) -> SendResult {
        self.send(json!({"cmd":"host","name":name,"nick":nick,"token":token,
            "max":capacity.clamp(2,30),"public":public,"password":password}))
    }
    pub fn replay(&self, path: &str) -> SendResult {
        self.send(json!({"cmd":"replay","path":path}))
    }
    pub fn toggle_recording(&self) -> SendResult {
        self.send(json!({"cmd":"record"}))
    }
    pub fn extrapolation(&self, milliseconds: i32) -> SendResult {
        self.send(json!({"cmd":"config","extrapolation":milliseconds.clamp(-200,300)}))
    }
    pub fn chat(&self, text: &str) -> SendResult {
        self.send(json!({"cmd":"chat","text":text}))
    }
    /// Bit flags: up 1, down 2, left 4, right 8, kick 16. Zero releases all.
    pub fn set_input(&self, bits: u8) -> SendResult {
        self.send(json!({"cmd":"keys","bits":bits&31}))
    }
    pub fn leave(&self) -> SendResult {
        self.send(json!({"cmd":"leave"}))
    }
    pub fn events(&self) -> &Events {
        &self.events
    }
    /// Takes the last published frame without queuing intermediate frames.
    pub fn take_frame(&self) -> Option<(Instant, Frame)> {
        self.latest.lock().unwrap().take()
    }
    /// Transfer ownership of the channels and the shared snapshot to a custom event loop.
    pub fn into_parts(self) -> (Commands, Events, Latest) {
        (self.commands, self.events, self.latest)
    }
}
