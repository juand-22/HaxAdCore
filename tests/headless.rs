use hax_ad_core::{hb_init, RoomConfig, RoomEvent, RoomHost, Team};
#[test]
fn missing_token_fails_before_connecting() {
    assert!(hb_init(RoomConfig::default()).is_err());
}
#[test]
fn room_lifecycle_without_renderer() -> std::io::Result<()> {
    let mut r = RoomHost::local(RoomConfig::default())?;
    assert!(r.link().is_none() && r.get_player_list().is_empty());
    assert!(r.set_default_stadium("unknown").is_err());
    for name in hax_ad_core::headless::STADIUMS.into_iter().skip(1) {
        r.set_default_stadium(name)?;
        assert!(matches!(r.next_event()?, RoomEvent::SettingsChanged));
        assert_eq!(r.stadium(), name);
        assert!(matches!(r.next_event()?,RoomEvent::StadiumChange{name:n,by:0} if n==name));
    }
    r.set_score_limit(5)?;
    r.set_time_limit(0)?;
    r.set_teams_lock(true)?;
    r.send_announcement("Hello", None, Some(0xabcdef))?;
    r.start_game()?;
    for _ in 0..3 {
        assert!(matches!(r.next_event()?, RoomEvent::SettingsChanged));
    }
    assert!(matches!(
        r.next_event()?,
        RoomEvent::TeamsLockChange {
            locked: true,
            by: 0
        }
    ));
    assert_eq!(
        (r.score_limit(), r.time_limit(), r.teams_locked()),
        (5, 0, true)
    );
    assert!(matches!(r.next_event()?,RoomEvent::Announcement(s) if s=="Hello"));
    assert!(matches!(r.next_event()?, RoomEvent::GameStart));
    for paused in [true, false] {
        r.pause_game(paused)?;
        assert!(matches!(r.next_event()?,RoomEvent::Pause{by:0,paused:p} if p==paused));
    }
    r.stop_game()?;
    assert!(matches!(r.next_event()?, RoomEvent::GameStop));
    r.close()?;
    assert!(r.start_game().is_err());
    Ok(())
}
#[test]
fn visible_host_and_team_event() -> std::io::Result<()> {
    let mut r = RoomHost::local(RoomConfig {
        no_player: false,
        ..Default::default()
    })?;
    assert!(r.get_player(0).unwrap().admin);
    r.set_player_team(0, Team::Red)?;
    assert!(matches!(r.next_event()?,RoomEvent::PlayerTeamChange(p) if p.team==Team::Red));
    r.close()
}
