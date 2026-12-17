use hax_ad_core::{collision_flags, DiscPatch, RoomConfig, RoomEvent, Sound, Style, Team};
use std::io;
#[test]
fn typed_physics_recording_and_updates() -> io::Result<()> {
    let mut c = RoomConfig::new("Offline").players(8);
    c.no_player = false;
    let mut r = c.local()?;
    r.start_recording()?;
    r.set_player_team(0, Team::Red)?;
    r.set_team_colors(Team::Red, 90., 0xffffff, &[0xaa0033, 0x000000])?;
    r.set_player_avatar(0, Some("AB"))?;
    r.reorder_players(&[0], true)?;
    r.set_kick_rate_limit(2, 4, 5)?;
    r.start_game()?;
    r.pause_game(true)?;
    r.set_disc_properties(
        0,
        DiscPatch {
            x: Some(5.),
            y: Some(3.),
            xspeed: Some(1.),
            yspeed: Some(2.),
            xgravity: Some(0.5),
            ygravity: Some(-0.5),
            inv_mass: Some(2.),
            b_coeff: Some(0.25),
            radius: Some(8.),
            damping: Some(0.5),
            color: Some(0xffcc00),
            c_mask: Some(63),
            c_group: Some(collision_flags::BALL | collision_flags::SCORE | collision_flags::KICK),
        },
    )?;
    r.set_player_disc_properties(0, DiscPatch::at(-30., 40.))?;
    r.sync()?;
    let b = r.get_disc_properties(0).unwrap();
    assert_eq!(
        (b.x, b.y, b.xspeed, b.yspeed, b.radius, b.damping, b.b_coeff),
        (5., 3., 1., 2., 8., 0.5, 0.25)
    );
    assert_eq!(
        (b.inv_mass, b.xgravity, b.ygravity, b.color, b.c_mask, b.c_group),
        (2., 0.5, -0.5, 0xffcc00, 63, 193)
    );
    assert_eq!(r.get_ball_position().unwrap().x, 5.);
    assert_eq!(r.get_player_disc_properties(0).unwrap().y, 40.);
    assert_eq!(r.get_player(0).unwrap().avatar, "AB");
    assert_eq!(r.get_player(0).unwrap().position.unwrap().x, -30.);
    assert_eq!(r.get_scores().unwrap().time_limit, 180.);
    assert!(r.get_disc_count() > 1);
    r.set_disc_properties(0, DiscPatch::at(25., -8.))?;
    r.sync()?;
    assert_eq!(r.get_disc_properties(0).unwrap().radius, 8.);
    let tape = r.stop_recording()?.unwrap();
    assert!(tape.starts_with(b"HBR2"));
    assert!(r.stop_recording()?.is_none());
    r.stop_game()?;
    r.sync()?;
    assert!(r.get_scores().is_none());
    assert_eq!(r.get_disc_count(), 0);
    r.close()
}
#[test]
fn json_stadium_and_events() -> io::Result<()> {
    let mut r = RoomConfig::new("Prueba").local()?;
    r.set_custom_stadium_json(r#"{name:"Training",width:400,height:200}"#)?;
    r.sync()?;
    assert_eq!(r.stadium(), "Training");
    assert!(matches!(r.next_event()?, RoomEvent::SettingsChanged));
    assert!(matches!(r.next_event()?, RoomEvent::StadiumChange { .. }));
    r.announce("OK", None, Some(0xabcdef), Style::Bold, Sound::Silent)?;
    assert!(matches!(r.next_event()?,RoomEvent::Announcement(s) if s=="OK"));
    r.enable_ticks(true);
    r.start_game()?;
    assert!(matches!(r.next_event()?, RoomEvent::GameStart));
    assert!(matches!(r.next_event()?, RoomEvent::GameTick));
    assert!(r.set_require_recaptcha(true).is_err());
    assert!(r.send_chat("no host", None).is_err());
    assert!(r
        .set_disc_properties(0, DiscPatch::at(f32::NAN, 1.))
        .is_err());
    r.close()
}
