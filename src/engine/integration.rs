use super::*;
#[test]
fn guest_joins_rust_webrtc_host() -> Result<()> {
    webrtc_room(false)
}
#[test]
fn guest_joins_headless_room_without_host_slot() -> Result<()> {
    webrtc_room(true)
}
fn webrtc_room(headless: bool) -> Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(2)
        .build()?;
    let dir = std::env::temp_dir().join(format!("native-loop-{headless}-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let (tx, _) = mpsc::channel();
    let make = |cmd: &str| {
        Session::new(
            dir.clone(),
            json!({"cmd":cmd,"nick":cmd,"name":"Local","max":if headless {1}else{5},"noPlayer":headless,"headless":headless}),
            tx.clone(),
            Latest::default(),
            rt.handle().clone(),
            0.,
        )
    };
    let mut host = make("host")?;
    let mut guest = make("join")?;
    let (guest_tx, guest_rx) = mpsc::channel();
    guest.events = guest_tx;
    let (host_tx, host_rx) = mpsc::channel();
    host.events = host_tx;
    let mut filtered = false;
    let mut command_received = false;
    let mut role_chat_received = false;
    let mut welcomed = false;
    if headless {
        let services = Arc::new(crate::headless::Services::default());
        services.register_command("!hola".into(), "hola".into(), Default::default(), Arc::new(|_, _, _| Ok(vec!["Hola".into()])));
        services.role("mod").setprefix("[MOD]").color(0x00ff00)
            .style(crate::Style::Bold).permissions(["hola"])?;
        services.assign_role(None, 1, "mod")?;
        *services.filter.lock().unwrap() = Some(Arc::new(|_, msg| msg != "!secret"));
        host.services = Some(services);
    }
    host.enter();
    if headless {
        assert!(host.room.players.is_empty());
        host.command(json!({"cmd":"default_stadium","id":3}))?;
        host.command(json!({"cmd":"score","value":5}))?;
        host.command(json!({"cmd":"time","value":0}))?;
    } else {
        host.room.team(0, 1);
    }
    host.room.start();
    let idx = usize::from(!headless);
    for s in [&mut host, &mut guest] {
        s.net.signal_ready = true;
        s.net.relay = Some(vec![]);
    }
    guest.net.peer(2, None)?;
    let start = Instant::now();
    let mut sent = false;
    while start.elapsed() < Duration::from_secs(15) {
        guest.network()?;
        host.network()?;
        for data in std::mem::take(guest.net.relay.as_mut().unwrap()) {
            if !matches!(data[0], 1 | 4) {
                continue;
            }
            let mut raw = vec![data[0], 0, 0, 0, 1];
            if data[0] == 1 {
                let bytes = unpack(&data[1..])?;
                let mut rd = R(&bytes);
                rd.byte()?;
                let sdp = rd.text()?;
                let mid = sdp.lines().find_map(|l| l.strip_prefix("a=mid:")).unwrap();
                let ice: Vec<Value> = serde_json::from_str(&rd.text()?)?;
                assert!(!ice.is_empty());
                assert!(ice
                    .iter()
                    .all(|c| c["sdpMid"] == mid && c["sdpMLineIndex"] == 0));
                raw.extend([4, 127, 0, 0, 1]);
            }
            raw.extend_from_slice(&data[1..]);
            host.net.signal_packet(&raw, &host.c)?;
        }
        for data in std::mem::take(host.net.relay.as_mut().unwrap()) {
            if !matches!(data[0], 1 | 4) {
                continue;
            }
            let mut raw = vec![data[0]];
            raw.extend_from_slice(&data[5..]);
            guest.net.signal_packet(&raw, &guest.c)?;
        }
        if guest.open && !sent {
            assert_eq!(guest.room.players.len(), idx + 1);
            if headless {
                assert_eq!(guest.room.arena.1.name.as_deref(), Some("Big"));
                assert_eq!((guest.room.score, guest.room.time), (5, 0));
                host.command(json!({"cmd":"admin","id":1,"value":true}))?;
                host.command(json!({"cmd":"announce","text":"Welcome","target":1}))?;
                guest.command(json!({"cmd":"chat","text":"!secret"}))?;
                guest.command(json!({"cmd":"chat","text":"!hola Juan"}))?;
                guest.command(json!({"cmd":"chat","text":"Buenas"}))?;
            }
            assert_eq!(guest.me, 1);
            guest.command(json!({"cmd":"team","id":1,"team":2}))?;
            guest.command(json!({"cmd":"keys","bits":4}))?;
            sent = true;
        }
        host.advance()?;
        for m in host_rx.try_iter() {
            if m["text"] == "!hola Juan" {
                assert_eq!(m["event"], "quick_command");
                assert_eq!(m["by"], 1);
                command_received = true;
            }
            if m["text"] == "!secret" {
                filtered = true;
            }
        }
        for m in guest_rx.try_iter() {
            assert_ne!(m["text"], "Buenas");
            if let Some(text) = m["text"].as_str() {
                assert!(!text.contains("!secret") && !text.contains("!hola Juan"));
                if text.contains("Buenas") {
                    assert_eq!(text, "[MOD]\u{2063} join: Buenas");
                    assert_eq!(m["announcement"], json!([0x00ff00, 1]));
                    assert!(!role_chat_received);
                    role_chat_received = true;
                }
            }
            assert_ne!(m["text"], "!secret");
            assert_ne!(m["text"], "!hola Juan");
            if m["text"] == "Welcome" {
                welcomed = true;
            }
        }
        if sent
            && (!headless || (filtered && welcomed && command_received && role_chat_received))
            && guest.tick > 0
            && guest.room.players[idx].input == 4
            && (!headless || guest.room.players[idx].admin == 1)
            && guest.room.players[idx].team == 2
        {
            let k = guest.room.players[idx].disc as usize;
            if guest.room.game.as_ref().unwrap().discs[k].v.x < 0. {
                if headless {
                    host.command(json!({"cmd":"kick","id":1,"reason":"Test","ban":true}))?;
                    let identity = host.net.bans.get(&1).unwrap();
                    assert!(identity.0.is_some() && identity.1.is_some());
                    host.command(json!({"cmd":"clear_ban","id":1}))?;
                    assert!(host.net.bans.is_empty());
                }
                fs::remove_file(dir.join("auth.key"))?;
                fs::remove_dir(dir)?;
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    panic!("WebRTC no entregó el estado o el movimiento")
}
#[test]
fn stadium_roundtrip() -> Result<()> {
    for id in 0..10 {
        let a: Arena = R(&[id]).get()?;
        let mut w = W::default();
        a.1.write(&mut w);
        let mut r = R(&w.0);
        let m: Map = r.get()?;
        assert!(r.0.is_empty());
        assert!(!m.discs.is_empty());
        assert!(m.width > 0.)
    }
    Ok(())
}
#[test]
fn old_recording() -> Result<()> {
    let tape = Tape::read(include_bytes!("legacy-test.hbr2"))?;
    assert!(tape.initial.game.is_some());
    assert!(tape.duration > 0);
    Ok(())
}

#[test]
fn physics_kick_goal_and_reset() -> Result<()> {
    let mut room = Room {
        arena: R(&[0]).get()?,
        players: vec![Player {
            team: 1,
            disc: -1,
            ..Default::default()
        }],
        ..Default::default()
    };
    room.start();
    let index = room.players[0].disc as usize;
    room.game.as_mut().unwrap().discs[index].p.x = -27.;
    room.apply(&Event::new(0, vec![3, 0, 0, 0, 16]))?;
    assert_eq!(room.step(1.), Some("kick"));
    assert_eq!(room.game.as_ref().unwrap().discs[0].v.x, 4.95);
    assert_eq!(room.players[0].kicking, 0);
    let ball = &mut room.game.as_mut().unwrap().discs[0];
    ball.p.x = 369.;
    ball.v.x = 4.;
    assert_eq!(room.step(1.), Some("goal"));
    assert_eq!(room.game.as_ref().unwrap().red, 1);
    for _ in 0..150 {
        room.step(1.);
    }
    assert_eq!(room.game.unwrap().discs[0].p.x, 0.);
    Ok(())
}
#[test]
fn bounds_and_invalid_frames() {
    assert!(R(&[255; 6]).var().is_err());
    assert!(R(&[255, 1]).get::<Arena>().is_err());
    assert!(Tape::read(b"HBR2").is_err());
    assert!(events::payload(&mut R(&[17, 255, 255, 255, 255, 7])).is_err());
}
#[test]
fn map_traits_and_curves() -> Result<()> {
    let path = std::env::temp_dir().join(format!("native-{}.hbs", std::process::id()));
    fs::write(
        &path,
        r#"{name:'Test',width:400,height:200,traits:{wall:{bCoef:0.4}},vertexes:[{x:5,y:0},{x:8,y:3}],segments:[{v0:0,v1:1,curve:90,trait:'wall'}]}"#,
    )?;
    let data = stadium::load(path.to_str().unwrap())?;
    fs::remove_file(path)?;
    let mut room = Room::default();
    room.apply(&Event::new(0, data))?;
    assert_eq!(room.arena.1.segments[0].m.bounce, 0.4);
    assert_eq!(room.arena.1.field().lines.len(), 16);
    Ok(())
}

#[test]
#[ignore = "joins only the room specified by the tester, without sending chat or player inputs"]
fn live_guest() -> Result<()> {
    let id = std::env::var("HAX_TEST_ROOM")?;
    assert!(
        id.len() == 11
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    );
    let home = std::env::temp_dir().join(format!("hax-native-live-{}", std::process::id()));
    fs::create_dir(&home)?;
    let (events, rx) = mpsc::channel();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(2)
        .build()?;
    let outcome = (|| -> Result<()> {
        let mut s = Session::new(
            home.clone(),
            json!({"cmd":"join","id":id,"nick":"PruebaRust","geo":{"flag":"ec"}}),
            events,
            Latest::default(),
            rt.handle().clone(),
            0.,
        )?;
        s.net.connect(&s.c)?;
        let mut state = String::new();
        let mut start = None;
        while s.now() < 33000. {
            s.network()?;
            let p = s.net.peers.get(&s.net.client).ok_or("no peer")?;
            let summary = format!(
                "remote={} channels={} candidates={} gathered={} reverse={}",
                p.remote,
                p.channels,
                p.local.len(),
                p.gathered,
                s.net.reverse
            );
            if summary != state {
                eprintln!("{:.0}ms {summary}", s.now());
                state = summary
            }
            for v in rx.try_iter() {
                if v["event"] == "error" {
                    return Err(format!("error {:?}", v["code"]).into());
                }
            }
            if s.open {
                s.publish()?;
                let tick = *start.get_or_insert(s.tick);
                if s.tick.saturating_sub(tick) >= 100 {
                    eprintln!("Received {} confirmed ticks, playing={}, players={}, discs={}, RTT={:.0}ms",s.tick-tick,s.playing,s.room.players.len(),s.room.game.as_ref().map_or(0,|g|g.discs.len()),s.ping);
                    return Ok(());
                }
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        Err("Tiempo agotado".into())
    })();
    if home.join("auth.key").exists() {
        fs::remove_file(home.join("auth.key"))?;
    }
    fs::remove_dir(home)?;
    outcome
}

#[test]
fn clock_matches_original_median_regardless_of_jitter() {
    let mut a = network::MatchClock::default();
    let mut b = network::MatchClock::default();
    a.reset(0., 100);
    b.reset(0., 100);
    for i in 0..24 {
        let sent = i as f64 * 60.;
        let frame = sent + if i % 3 == 0 { 104. } else { 108. };
        a.sample(frame, sent, sent + 2.);
        b.sample(frame, sent, sent + if i % 3 == 0 { 2. } else { 22. });
        let tick = 100 + i * 60;
        let lead = a.lead(sent + 6., tick);
        assert_eq!(lead, b.lead(sent + 6., tick));
        if i >= 10 {
            assert!((lead - 14.).abs() < 1e-8);
        }
    }
}

#[test]
fn remote_clock_is_continuous_across_batched_updates() {
    let mut clock = network::MatchClock::default();
    clock.reset(0., 100);
    let mut confirmed = 100;
    let mut previous = 104.;
    for i in 1..=500 {
        let now = i as f64 * 0.2;
        if i % 35 == 0 {
            confirmed += 7;
        }
        if i % 50 == 0 {
            let sent = now - 4.;
            let jitter = if i == 200 { 18. } else { 0. };
            clock.sample(sent + 108. + jitter, sent, now);
        }
        let displayed = confirmed as f64 + clock.lead(now, confirmed);
        assert!((0.18..0.22).contains(&(displayed - previous)));
        previous = displayed;
    }
    assert!((previous - 208.).abs() < 1e-6);
}

#[test]
fn continuous_local_motion_and_rebound() -> Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (tx, _) = mpsc::channel();
    let mut session = Session::new(
        std::env::temp_dir(),
        json!({"cmd":"sandbox"}),
        tx,
        Latest::default(),
        rt.handle().clone(),
        0.,
    )?;
    session.enter();
    let ball = &mut session.room.game.as_mut().unwrap().discs[0];
    ball.p = V { x: 0., y: 158. };
    ball.v = V { x: 0., y: 4. };
    let mut reference = session.room.clone();
    reference.step(1.);
    let hit = &reference.game.as_ref().unwrap().discs[0];
    assert!(hit.v.y < 0.);
    for fraction in [0., 0.25, 0.5, 0.75, 0.99] {
        session.fraction = fraction;
        session.publish()?;
        let (_, frame) = session.latest.lock().unwrap().take().unwrap();
        let ball = &frame.discs[0];
        assert!((ball.y as f64 - (158. + (hit.p.y - 158.) * fraction)).abs() < 0.0001);
        let at_hit = ball.position(1. - fraction as f32).1;
        assert!((at_hit - hit.p.y as f32).abs() < 0.0001);
        assert!(ball.position(1.1 - fraction as f32).1 < at_hit);
    }
    assert_eq!(session.room.game.as_ref().unwrap().discs[0].p.y, 158.);
    session.room.game.as_mut().unwrap().pause = 120;
    session.publish()?;
    let (_, frame) = session.latest.lock().unwrap().take().unwrap();
    assert_eq!(frame.discs[0].position(frame.elapsed_ticks(0.01)).1, 158.);
    Ok(())
}

#[test]
fn extrapolation_changes_only_the_rendered_position() -> Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (tx, _) = mpsc::channel();
    let mut s = Session::new(
        std::env::temp_dir(),
        json!({"cmd":"sandbox"}),
        tx,
        Latest::default(),
        rt.handle().clone(),
        0.,
    )?;
    s.enter();
    s.room.game.as_mut().unwrap().discs[0].v.x = 1.;
    for (ms, expected) in [(50, 2.9701_f32), (0, 0.)] {
        s.command(json!({"cmd":"config","extrapolation":ms}))?;
        s.publish()?;
        let (_, frame) = s.latest.lock().unwrap().take().unwrap();
        assert!((frame.discs[0].x - expected).abs() < 0.0001);
        assert_eq!(s.room.game.as_ref().unwrap().discs[0].p.x, 0.);
    }
    assert!(events::action(&json!({"cmd":"chat","text":"/extrapolation 30"}))?.is_empty());
    Ok(())
}

#[test]
fn chat_legacy_surrogates_and_utf8() -> Result<()> {
    // A trophy is the surrogate pair D83C DFC6 on the legacy wire.
    let payload = [6, 0xed, 0xa0, 0xbc, 0xed, 0xbf, 0x86];
    assert_eq!(R(&payload).text()?, "🏆");
    assert_eq!(R(&[4, 0xf0, 0x9f, 0x8f, 0x86]).text()?, "🏆");
    let mut w = W::default();
    w.text("🏆");
    assert_eq!(w.0, payload);
    let name = Some("🌟 𝓐 | Julián".to_string());
    let mut w = W::default();
    w.put(name.clone());
    assert_eq!(R(&w.0).get::<Option<String>>()?, name);
    let data = events::action(&json!({"cmd":"chat","text":"🔥".repeat(100)}))?;
    assert_eq!(R(&data[1..]).text()?, "🔥".repeat(70));
    Ok(())
}

#[test]
fn typing_zero_opens_and_one_closes_even_before_echo() -> Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (tx, _) = mpsc::channel();
    let mut s = Session::new(
        std::env::temp_dir(),
        json!({"cmd":"sandbox"}),
        tx,
        Latest::default(),
        rt.handle().clone(),
        0.,
    )?;
    s.enter();
    let open = json!({"cmd":"typing","on":true});
    assert_eq!(events::action(&open)?, [1, 0]);
    assert_eq!(events::action(&json!({"cmd":"typing","on":false}))?, [1, 1]);
    s.apply(Event::new(7, vec![1, 0]))?;
    assert!(s.typing.contains(&7));
    s.apply(Event::new(7, vec![1, 1]))?;
    assert!(!s.typing.contains(&7));
    s.command(open.clone())?;
    assert!(s.typing.contains(&0));
    s.typing.clear();
    let before = s.net.order;
    s.command(open)?;
    assert_eq!(s.net.order, before);
    s.command(json!({"cmd":"reset"}))?;
    assert_eq!(s.net.order, before + 1);
    assert!(!s.typing_sent && s.typing.is_empty());
    Ok(())
}

// Reference captured from the previous offline sandbox, sampled every 30 ticks.
// Each sample holds x, y, vx, vy for the ball, red player and blue player.
#[test]
fn legacy_trajectories() -> Result<()> {
    let mut reference = include_bytes!("legacy-physics.bin")
        .chunks_exact(8)
        .map(|v| f64::from_le_bytes(v.try_into().unwrap()));
    let mut failures = 0;
    for map in 0..10 {
        let mut room = Room {
            arena: R(&[map]).get()?,
            min: 2,
            burst: 1,
            players: (0..2)
                .map(|id| Player {
                    id: Id(id),
                    team: id as u8 + 1,
                    disc: -1,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        room.start();
        let mut first = true;
        for t in 0..900 {
            if t % 30 == 0 {
                for id in 0..2 {
                    let bits = if id == 0 { 8 } else { 4 }
                        | if t / 30 % 2 == 1 { 16 } else { 0 }
                        | if t >= 360 {
                            [1, 0, 2, 0][t / 90 % 4]
                        } else {
                            0
                        };
                    room.apply(&Event::new(id, vec![3, 0, 0, 0, bits]))?;
                }
            }
            room.step(1.);
            if t % 30 == 29 {
                let g = room.game.as_ref().unwrap();
                for idx in [
                    0,
                    room.players[0].disc as usize,
                    room.players[1].disc as usize,
                ] {
                    let d = &g.discs[idx];
                    for n in [d.p.x, d.p.y, d.v.x, d.v.y] {
                        let expected = reference.next().unwrap();
                        if (n - expected).abs() > 1e-9 || !n.is_finite() {
                            if first {
                                eprintln!(
                                    "map {map} tick {} disc {idx} got {n} expected {expected}",
                                    t + 1
                                );
                                first = false;
                            }
                            failures += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(reference.next(), None);
    assert_eq!(failures, 0);
    Ok(())
}

#[test]
fn pause_permissions_follow_confirmed_event_order() -> Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (tx, rx) = mpsc::channel();
    let mut s = Session::new(
        std::env::temp_dir(),
        json!({"cmd":"sandbox","count":2}),
        tx,
        Latest::default(),
        rt.handle().clone(),
        0.,
    )?;
    s.enter();
    s.guest = true;
    s.me = 1;
    s.net.connected = true;
    s.command(json!({"cmd":"pause","paused":true}))?;
    for (order, by) in [(1, 99), (0, 1)] {
        let mut e = Event::new(by, vec![9, 1]);
        e.order = order;
        s.enqueue(e)?;
    }
    s.net.expected.push((1, 2));
    s.sync()?;
    assert_eq!(s.tick, 1);
    assert_eq!(s.net.total, 2);
    assert_eq!(s.room.game.as_ref().unwrap().pause, 0);
    assert!(!rx.try_iter().any(|v| v["event"] == "chat"));
    s.apply(Event::new(0, vec![14, 0, 0, 0, 1, 1]))?;
    s.apply(Event::new(1, vec![9, 1]))?;
    s.apply(Event::new(1, vec![9, 1]))?;
    assert_eq!(s.room.game.as_ref().unwrap().pause, 120);
    assert_eq!(
        rx.try_iter()
            .filter(|v| v["event"] == "chat" && v["text"].as_str().unwrap().contains("#1"))
            .count(),
        1
    );
    s.apply(Event::new(0, vec![14, 0, 0, 0, 1, 0]))?;
    s.apply(Event::new(1, vec![9, 0]))?;
    assert_eq!(s.room.game.as_ref().unwrap().pause, 120);
    s.apply(Event::new(0, vec![9, 0]))?;
    s.guest = false;
    s.me = 0;
    s.command(json!({"cmd":"pause","paused":true}))?;
    s.publish()?;
    assert_eq!(s.latest.lock().unwrap().take().unwrap().1.resume_seconds, 2);
    for _ in 0..119 {
        s.advance()?;
    }
    s.publish()?;
    assert!(!s.latest.lock().unwrap().take().unwrap().1.paused);
    Ok(())
}

#[test]
fn late_release_and_reordered_packets_converge() -> Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (tx, _) = mpsc::channel();
    let make = |cmd: &str| {
        Session::new(
            std::env::temp_dir(),
            json!({"cmd":cmd}),
            tx.clone(),
            Latest::default(),
            rt.handle().clone(),
            0.,
        )
    };
    let mut host = make("host")?;
    host.room.team(0, 1);
    host.room.start();
    let mut guest = make("join")?;
    guest.room = host.room.clone();
    guest.net.connected = true;
    host.schedule_input(0, vec![3, 0, 0, 0, 8], 1, 4)?;
    host.schedule_input(0, vec![3, 0, 0, 0, 9], 2, 2)?;
    host.schedule_input(0, vec![3, 0, 0, 0, 0], 3, 10)?;
    let events = host.net.pending.clone();
    assert_eq!((events[1].tick, events[1].order), (4, 1));
    for _ in 0..3 {
        host.advance()?;
    }
    assert_eq!(host.room.players[0].input, 0);
    host.advance()?;
    assert_eq!(host.room.players[0].input, 9);
    for _ in 4..14 {
        host.advance()?;
    }
    guest.net.predicted.push(events[0].clone());
    guest.net.expected.push((14, 3));
    for i in [2, 1, 1] {
        guest.enqueue(events[i].clone())?;
    }
    guest.sync()?;
    assert_eq!(guest.tick, 0);
    guest.enqueue(events[0].clone())?;
    guest.sync()?;
    assert!(guest.net.predicted.is_empty());
    assert_eq!(guest.tick, host.tick);
    let mut a = W::default();
    host.room.write(&mut a);
    let mut b = W::default();
    guest.room.write(&mut b);
    assert_eq!(a.0, b.0);
    Ok(())
}

#[test]
#[ignore = "repeatable CPU benchmark, no network or GPU"]
fn prediction_benchmark() -> Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    for count in [8, 16] {
        let (tx, _) = mpsc::channel();
        let mut s = Session::new(
            std::env::temp_dir(),
            json!({"cmd":"sandbox","count":count}),
            tx,
            Latest::default(),
            rt.handle().clone(),
            150.,
        )?;
        s.enter();
        let start = Instant::now();
        let mut sum = 0f64;
        for i in 0..12000 {
            if i % 120 == 0 {
                for id in 0..count {
                    let bits = if (id + i / 120) % 2 == 0 { 8 } else { 4 };
                    s.apply(Event::new(id as u16, vec![3, 0, 0, 0, bits]))?;
                }
            }
            s.fraction = (i % 4) as f64 / 4.;
            s.publish()?;
            let (_, frame) = s.latest.lock().unwrap().take().unwrap();
            sum += frame.discs.last().unwrap().x as f64;
            if i % 4 == 3 {
                s.advance()?;
            }
        }
        eprintln!(
            "{count} players, 12000 snapshots: {:.2} ms, trajectory {sum:.5}",
            start.elapsed().as_secs_f64() * 1000.
        );
    }
    Ok(())
}

#[test]
fn custom_ball_kick_score_and_duplicate_resume() -> Result<()> {
    let path = std::env::temp_dir().join(format!("native-ball-{}.hbs", std::process::id()));
    fs::write(
        &path,
        r#"{name:'Custom',width:420,height:210,ballPhysics:{cGroup:['ball','c0']},goals:[{p0:[8,-40],p1:[8,40],team:'blue'}]}"#,
    )?;
    let data = stadium::load(path.to_str().unwrap())?;
    fs::remove_file(path)?;
    let mut room = Room::default();
    room.apply(&Event::new(0, data))?;
    room.players.push(Player {
        team: 1,
        disc: -1,
        ..Default::default()
    });
    room.start();
    let idx = room.players[0].disc as usize;
    let g = room.game.as_mut().unwrap();
    assert_eq!(g.discs[idx].p.x, -200.);
    assert_eq!(g.discs[0].group, 193 | (1 << 28));
    g.discs[idx].p.x = -27.;
    room.apply(&Event::new(0, vec![9, 0]))?;
    room.apply(&Event::new(0, vec![3, 0, 0, 0, 16]))?;
    assert_eq!(room.step(1.), Some("kick"));
    assert_eq!(room.step(1.), Some("goal"));
    room.apply(&Event::new(0, vec![9, 1]))?;
    room.apply(&Event::new(0, vec![9, 0]))?;
    room.step(1.);
    room.apply(&Event::new(0, vec![9, 0]))?;
    assert_eq!(room.game.unwrap().pause, 118);
    Ok(())
}

#[test]
fn cached_motion_matches_fresh_simulation_over_many_ticks() -> Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (tx, _) = mpsc::channel();
    let make = || {
        Session::new(
            std::env::temp_dir(),
            json!({"cmd":"sandbox","count":8}),
            tx.clone(),
            Latest::default(),
            rt.handle().clone(),
            150.,
        )
    };
    let (mut cached, mut reference) = (make()?, make()?);
    cached.enter();
    reference.enter();
    for i in 0..900 {
        for s in [&mut cached, &mut reference] {
            if i % 90 == 0 {
                for id in 0..8 {
                    s.apply(Event::new(
                        id,
                        vec![3, 0, 0, 0, if id % 2 == 0 { 24 } else { 20 }],
                    ))?;
                }
            }
            if i == 460 {
                s.command(json!({"cmd":"restart"}))?;
            }
            s.fraction = 0.4;
            s.publish()?;
            s.advance()?;
        }
        let a = cached.latest.lock().unwrap().take().unwrap().1;
        let b = reference.latest.lock().unwrap().take().unwrap().1;
        assert_eq!(a.discs.len(), b.discs.len());
        for (x, y) in a.discs.iter().zip(&b.discs) {
            assert_eq!(
                (x.x, x.y, x.vx, x.vy, x.turn),
                (y.x, y.y, y.vx, y.vy, y.turn),
                "tick {i}"
            );
        }
        reference.prediction = None;
    }
    Ok(())
}

#[test]
fn cached_prediction_matches_full_resimulation() -> Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (tx, _) = mpsc::channel();
    let mut s = Session::new(
        std::env::temp_dir(),
        json!({"cmd":"sandbox","count":8}),
        tx,
        Latest::default(),
        rt.handle().clone(),
        150.,
    )?;
    s.enter();
    for (i, extra) in [150., 150., 180., 180., 100., 100., 220., 0.]
        .into_iter()
        .enumerate()
    {
        s.extra = extra;
        s.fraction = i as f64 / 10.;
        if i == 1 {
            let mut change = Event::new(0, vec![3, 0, 0, 0, 8]);
            change.tick = 2;
            s.enqueue(change)?;
        }
        if i == 3 {
            s.apply(Event::new(1, vec![3, 0, 0, 0, 4]))?;
        }
        if i == 5 {
            s.advance()?;
        }
        let mut sample = || -> Result<_> {
            s.publish()?;
            let (_, frame) = s.latest.lock().unwrap().take().unwrap();
            Ok(frame
                .discs
                .iter()
                .map(|d| (d.x, d.y, d.vx, d.vy, d.turn))
                .collect::<Vec<_>>())
        };
        let cached = sample()?;
        s.prediction = None;
        s.publish()?;
        let (_, frame) = s.latest.lock().unwrap().take().unwrap();
        assert_eq!(
            cached,
            frame
                .discs
                .iter()
                .map(|d| (d.x, d.y, d.vx, d.vy, d.turn))
                .collect::<Vec<_>>()
        );
    }
    Ok(())
}
