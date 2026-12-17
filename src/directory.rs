#[derive(Deserialize)]
pub struct Room {
    pub id: String,
    pub name: String,
    pub flag: String,
    pub players: i32,
    pub max: i32,
    pub locked: bool,
    pub km: i32,
}

use serde::Deserialize;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

#[derive(Deserialize, Clone)]
pub struct Location {
    lat: f64,
    lon: f64,
    code: String,
}
impl Location {
    pub fn new(code: &str, lat: f64, lon: f64) -> Option<Self> {
        (code.len() == 2
            && code.bytes().all(|b| b.is_ascii_alphabetic())
            && (-90.0..=90.0).contains(&lat)
            && (-180.0..=180.0).contains(&lon))
        .then(|| Self {
            code: code.to_ascii_lowercase(),
            lat,
            lon,
        })
    }
    pub fn geo(&self) -> serde_json::Value {
        serde_json::json!({"lat":self.lat,"lon":self.lon,"flag":self.code.to_ascii_lowercase()})
    }
    fn distance(&self, lat: f64, lon: f64) -> i32 {
        let a = (lat - self.lat).to_radians().cos();
        let b = (lat + self.lat).to_radians().cos();
        let cosine = (a - b + (a + b) * (lon - self.lon).to_radians().cos()) / 2.;
        (6378. * cosine.clamp(-1., 1.).acos()).round() as i32
    }
}
pub struct Directory {
    pub rooms: Vec<Room>,
    pub location: Option<Location>,
}
pub fn load(mut location: Option<Location>) -> Result<Directory, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    let get = |route: &str| -> Result<Vec<u8>, ureq::Error> {
        agent
            .get(format!("https://www.haxball.com/rs/api/{route}"))
            .call()?
            .body_mut()
            .with_config()
            .limit(4 * 1024 * 1024)
            .read_to_vec()
    };
    let bytes = std::thread::scope(|scope| {
        let list = scope.spawn(|| get("list"));
        if location.is_none() {
            #[derive(Deserialize)]
            struct Response {
                data: Location,
            }
            location = get("geo")
                .ok()
                .and_then(|v| serde_json::from_slice::<Response>(&v).ok())
                .map(|v| v.data);
        }
        list.join().unwrap()
    })
    .map_err(|e| format!("No se pudo actualizar la lista de salas. {e}"))?;
    let rooms = parse(&bytes, location.as_ref()).ok_or("Lista de salas incompleta")?;
    Ok(Directory { rooms, location })
}
struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (v, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(v)
    }
    fn block(&mut self) -> Option<&'a [u8]> {
        let len = u16::from_be_bytes(self.take(2)?.try_into().ok()?);
        self.take(len.into())
    }
    fn string(&mut self) -> Option<String> {
        let len = self.take(1)?[0];
        cesu8::from_cesu8(self.take(len.into())?)
            .ok()
            .map(|s| s.into_owned())
    }
    fn coord(&mut self) -> Option<f64> {
        let v = f32::from_le_bytes(self.take(4)?.try_into().ok()?);
        v.is_finite().then_some(v.into())
    }
}
// Directory lengths are big endian. The nested room payload is little endian.
fn parse(bytes: &[u8], location: Option<&Location>) -> Option<Vec<Room>> {
    let mut data = Bytes(bytes);
    data.take(1)?;
    let mut rooms = Vec::new();
    while !data.0.is_empty() {
        let id = data.block()?;
        let mut payload = Bytes(data.block()?);
        let mut decode = || -> Option<Room> {
            let id = std::str::from_utf8(id).ok()?.to_owned();
            payload.take(2)?;
            let name = payload.string()?;
            let flag = payload.string()?.to_ascii_lowercase();
            let lat = payload.coord()?;
            let lon = payload.coord()?;
            let info = payload.take(3)?;
            Some(Room {
                id,
                name,
                flag,
                km: location.map_or(-1, |p| p.distance(lat, lon)),
                locked: info[0] != 0,
                max: info[1].into(),
                players: info[2].into(),
            })
        };
        if let Some(room) = decode() {
            rooms.push(room)
        }
    }
    rooms.sort_by_key(|v| v.km);
    Some(rooms)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directory_bounds_and_encoding() {
        let data = b"\0\0\x01A\0\x13\x09\0\x02\xc3\xb1\x02EC\0\0\0\0\0\0\0\0\x01\x0a\x03";
        let rooms = parse(
            data,
            Some(&Location {
                lat: 0.,
                lon: 0.,
                code: "EC".into(),
            }),
        )
        .unwrap();
        let r = &rooms[0];
        assert_eq!(
            (&*r.name, &*r.flag, r.players, r.max, r.locked, r.km),
            ("ñ", "ec", 3, 10, true, 0)
        );
        for i in 2..data.len() {
            assert!(parse(&data[..i], None).is_none());
        }
    }
}
