use hax_ad_core::HaxAdCore;
use std::time::{Duration, Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = HaxAdCore::new(std::env::temp_dir());
    client.sandbox("Local", 2)?;
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let event = client
            .events()
            .recv_timeout(end.saturating_duration_since(Instant::now()))?;
        match event["event"].as_str() {
            Some("playing") => break,
            Some("error") => return Err(event.to_string().into()),
            _ => {}
        }
    }
    client.set_input(8)?;
    while Instant::now() < end {
        if let Some((_, frame)) = client.take_frame() {
            if frame.input == 8 && frame.discs.iter().any(|d| d.me && d.vx > 0.) {
                println!(
                    "HaxAdCore OK | {} discs | {} - {}",
                    frame.discs.len(),
                    frame.red,
                    frame.blue
                );
                client.set_input(0)?;
                client.leave()?;
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    Err("No movement within 5 seconds".into())
}
