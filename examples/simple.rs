use hax_ad_core::RoomConfig;

fn main() -> std::io::Result<()> {
    let mut sala = RoomConfig::new("Mi sala").players(12).open()?;
    sala.set_default_stadium("Big")?;
    sala.set_score_limit(5)?;
    sala.set_time_limit(0)?;
    sala.listen()
}
