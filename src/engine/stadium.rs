use super::{strval, wire::*};
use serde_json::Value;
fn n(v: &Value, key: &str, default: f64) -> f64 {
    v[key].as_f64().filter(|n| n.is_finite()).unwrap_or(default)
}
fn point(v: &Value) -> V {
    V {
        x: v[0].as_f64().unwrap_or(0.),
        y: v[1].as_f64().unwrap_or(0.),
    }
}
fn color(v: &Value, default: i32) -> i32 {
    if let Some(s) = v.as_str() {
        if s == "transparent" {
            return -1;
        }
        return i32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(default);
    }
    if let Some(a) = v.as_array() {
        return a
            .iter()
            .take(3)
            .fold(0, |c, n| c * 256 + (n.as_i64().unwrap_or(0) & 255) as i32);
    }
    v.as_i64().map_or(default, |x| x as i32)
}
fn flags(v: &Value, default: i32) -> i32 {
    let Some(list) = v.as_array() else {
        return default;
    };
    list.iter().fold(0, |mask, key| {
        mask | match key.as_str().unwrap_or("") {
            "ball" => 1,
            "red" => 2,
            "blue" => 4,
            "redKO" => 8,
            "blueKO" => 16,
            "wall" => 32,
            "all" => 63,
            "kick" => 64,
            "score" => 128,
            "c0" => 1 << 28,
            "c1" => 1 << 29,
            "c2" => 1 << 30,
            "c3" => 1 << 31,
            _ => 0,
        }
    })
}
fn material(v: &Value) -> Material {
    Material {
        bounce: n(v, "bCoef", 1.),
        mask: flags(&v["cMask"], 63),
        group: flags(&v["cGroup"], 32),
    }
}
fn body(v: &Value, ball: bool) -> Body {
    Body {
        p: point(&v["pos"]),
        v: point(&v["speed"]),
        gravity: point(&v["gravity"]),
        r: n(v, "radius", 10.),
        bounce: n(v, "bCoef", 0.5),
        mass: n(v, "invMass", 1.),
        damping: n(v, "damping", 0.99),
        color: color(&v["color"], 0xffffff),
        mask: flags(&v["cMask"], 63),
        // ballPhysics always supports kicks and scoring. disc0 keeps its explicit flags.
        group: if ball {
            flags(&v["cGroup"], 1) | 192
        } else {
            flags(&v["cGroup"], 63)
        },
    }
}
fn items(root: &Value, key: &str) -> Result<Vec<Value>> {
    let mut values = root[key].as_array().cloned().unwrap_or_default();
    if values.len() > 255 {
        return Err("Demasiados elementos en el estadio".into());
    }
    for v in &mut values {
        if let Some(t) = root["traits"][strval(v, "trait")].as_object() {
            if let Some(obj) = v.as_object_mut() {
                for (k, x) in t {
                    obj.entry(k).or_insert_with(|| x.clone());
                }
            }
        }
    }
    Ok(values)
}
pub fn load(path: &str) -> Result<Vec<u8>> {
    if std::fs::metadata(path)?.len() > 4_194_304 {
        return Err("Estadio demasiado grande".into());
    }
    parse(&std::fs::read_to_string(path)?)
}
pub fn parse(text: &str) -> Result<Vec<u8>> {
    if text.len() > 4_194_304 {
        return Err("Stadium too large".into());
    }
    let root: Value = json5::from_str(text)?;
    let bg = &root["bg"];
    let s = &root["playerPhysics"];
    let mut map = Map {
        width: n(&root, "width", 0.),
        height: n(&root, "height", 0.),
        name: Some(strval(&root, "name").to_owned()),
        kind: match strval(bg, "type") {
            "grass" => 1,
            "hockey" => 2,
            _ => 0,
        },
        bw: n(bg, "width", 0.),
        bh: n(bg, "height", 0.),
        bg: color(&bg["color"], 0x718c5a) as u32,
        radius: n(bg, "kickOffRadius", 0.),
        corner: n(bg, "cornerRadius", 0.),
        goal_line: n(bg, "goalLine", 0.),
        spawn: n(&root, "spawnDistance", 200.),
        view: n(&root, "maxViewWidth", 0.) as u16,
        follow: (root["cameraFollow"] == "player") as u8,
        full: (root["kickOffReset"] == "full") as u8,
        store: (root["canBeStored"] != false) as u8,
        settings: Settings {
            bounce: n(s, "bCoef", 0.5),
            mass: n(s, "invMass", 0.5),
            damping: n(s, "damping", 0.96),
            acc: n(s, "acceleration", 0.1),
            kacc: n(s, "kickingAcceleration", 0.07),
            kdamp: n(s, "kickingDamping", 0.96),
            kick: n(s, "kickStrength", 5.),
            gravity: point(&s["gravity"]),
            group: flags(&s["cGroup"], 0),
            r: n(s, "radius", 15.),
            back: n(s, "kickback", 0.),
        },
        ..Default::default()
    };
    for v in items(&root, "vertexes")? {
        map.vertices.push(Vertex {
            p: V {
                x: n(&v, "x", 0.),
                y: n(&v, "y", 0.),
            },
            m: material(&v),
        })
    }
    for v in items(&root, "segments")? {
        let mut a = n(&v, "v0", 0.) as u8;
        let mut b = n(&v, "v1", 0.) as u8;
        let mut bias = n(&v, "bias", 0.);
        let degrees = n(&v, "curve", 0.);
        if degrees < 0. {
            std::mem::swap(&mut a, &mut b);
            bias = -bias
        }
        let curve = n(
            &v,
            "curveF",
            if (10.0..=340.).contains(&degrees.abs()) {
                1. / (degrees.abs().to_radians() / 2.).tan()
            } else {
                f64::INFINITY
            },
        );
        let color = color(&v["color"], 0);
        let flags = (bias != 0.) as u8
            | (2 * curve.is_finite() as u8)
            | (4 * (color != 0) as u8)
            | (8 * (v["vis"] != false) as u8);
        map.segments.push(Segment {
            geometry: Default::default(),
            a,
            b,
            bias,
            curve,
            color,
            flags,
            m: material(&v),
        })
    }
    for v in items(&root, "planes")? {
        let normal = point(&v["normal"]);
        let len = normal.x.hypot(normal.y);
        if len == 0. {
            return Err("Normal inválida".into());
        }
        map.planes.push(Plane {
            n: normal * (1. / len),
            d: n(&v, "dist", 0.),
            m: material(&v),
        })
    }
    for v in items(&root, "goals")? {
        map.goals.push(Goal {
            a: point(&v["p0"]),
            b: point(&v["p1"]),
            team: if v["team"] == "red" { 1 } else { 2 },
        })
    }
    if root["ballPhysics"] != "disc0" {
        map.discs.push(body(&root["ballPhysics"], true))
    }
    for v in items(&root, "discs")? {
        map.discs.push(body(&v, false))
    }
    if map.discs.is_empty() || map.discs.len() > 254 {
        return Err("Cantidad de discos inválida".into());
    }
    for v in items(&root, "joints")? {
        let a = n(&v, "d0", 0.) as u8;
        let b = n(&v, "d1", 0.) as u8;
        let delta = map.discs.get(a as usize).ok_or("Disco inválido")?.p
            - map.discs.get(b as usize).ok_or("Disco inválido")?.p;
        let len = n(&v, "length", delta.x.hypot(delta.y));
        map.joints.push(Joint {
            a,
            b,
            min: v["length"][0].as_f64().unwrap_or(len),
            max: v["length"][1].as_f64().unwrap_or(len),
            strength: n(&v, "strength", f64::INFINITY),
            color: color(&v["color"], -1),
        })
    }
    map.red = items(&root, "redSpawnPoints")?.iter().map(point).collect();
    map.blue = items(&root, "blueSpawnPoints")?.iter().map(point).collect();
    let mut w = W::tag(255);
    map.write(&mut w);
    let _: Arena = R(&w.0).get()?;
    let body = pack(&w.0)?;
    let mut result = W::tag(11);
    result.put(u16::try_from(body.len())?);
    result.raw(&body);
    Ok(result.0)
}
