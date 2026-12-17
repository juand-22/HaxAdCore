use std::io::{Read, Write};
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub fn pack(data: &[u8]) -> Result<Vec<u8>> {
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    z.write_all(data)?;
    Ok(z.finish()?)
}
pub fn unpack(data: &[u8]) -> Result<Vec<u8>> {
    let mut v = vec![];
    flate2::read::DeflateDecoder::new(data)
        .take(16_777_217)
        .read_to_end(&mut v)?;
    if v.len() > 16_777_216 {
        return Err("Paquete demasiado grande".into());
    }
    Ok(v)
}
// Older hosts serialize UTF-16 code units separately. Accept ordinary UTF-8 too.
fn decode_text(bytes: &[u8]) -> String {
    cesu8::from_cesu8(bytes)
        .unwrap_or_else(|_| String::from_utf8_lossy(bytes))
        .into_owned()
}
pub struct R<'a>(pub &'a [u8]);
impl<'a> R<'a> {
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (v, rest) = self.0.split_at_checked(n).ok_or("Paquete incompleto")?;
        self.0 = rest;
        Ok(v)
    }
    pub fn get<T: Bin>(&mut self) -> Result<T> {
        T::read(self)
    }
    pub fn byte(&mut self) -> Result<u8> {
        self.get()
    }
    pub fn short(&mut self) -> Result<u16> {
        self.get()
    }
    pub fn int(&mut self) -> Result<u32> {
        self.get()
    }
    pub fn var(&mut self) -> Result<u32> {
        let mut x = 0;
        for i in 0..5 {
            let b = self.byte()?;
            if i == 4 && b > 15 {
                break;
            }
            x |= u32::from(b & 127) << (i * 7);
            if b < 128 {
                return Ok(x);
            }
        }
        Err("Longitud inválida".into())
    }
    pub fn blob(&mut self) -> Result<&'a [u8]> {
        let n = self.var()?;
        self.take(n as usize)
    }
    pub fn text(&mut self) -> Result<String> {
        Ok(decode_text(self.blob()?))
    }
}
#[derive(Default)]
pub struct W(pub Vec<u8>);
impl W {
    pub fn tag(n: u8) -> Self {
        Self(vec![n])
    }
    pub fn put<T: Bin>(&mut self, v: T) {
        v.write(self)
    }
    pub fn var(&mut self, mut n: u32) {
        while n > 127 {
            self.put(n as u8 | 128);
            n >>= 7
        }
        self.put(n as u8)
    }
    pub fn raw(&mut self, v: &[u8]) {
        self.0.extend_from_slice(v)
    }
    pub fn blob(&mut self, v: &[u8]) {
        self.var(v.len() as u32);
        self.raw(v)
    }
    pub fn text(&mut self, v: &str) {
        self.blob(&cesu8::to_cesu8(v))
    }
}
pub trait Bin: Sized {
    fn read(r: &mut R) -> Result<Self>;
    fn write(&self, w: &mut W);
}
macro_rules! number{($($t:ty),*)=>{$(impl Bin for $t{
 fn read(r:&mut R)->Result<Self>{Ok(Self::from_be_bytes(r.take(std::mem::size_of::<Self>())?.try_into()?))}
 fn write(&self,w:&mut W){w.raw(&self.to_be_bytes())}
})*}}
number!(u8, i16, u16, i32, u32, f64, f32);
impl Bin for Option<String> {
    fn read(r: &mut R) -> Result<Self> {
        let n = r.var()?;
        Ok(if n == 0 {
            None
        } else {
            Some(decode_text(r.take((n - 1) as usize)?))
        })
    }
    fn write(&self, w: &mut W) {
        if let Some(v) = self {
            let encoded = cesu8::to_cesu8(v);
            w.var(encoded.len() as u32 + 1);
            w.raw(&encoded)
        } else {
            w.put(0u8)
        }
    }
}
impl<T: Bin> Bin for Vec<T> {
    fn read(r: &mut R) -> Result<Self> {
        (0..r.byte()?).map(|_| r.get()).collect()
    }
    fn write(&self, w: &mut W) {
        w.put(self.len().min(255) as u8);
        for v in self.iter().take(255) {
            v.write(w)
        }
    }
}
#[derive(Clone, Default, Debug)]
pub struct Id(pub u32);
impl Bin for Id {
    fn read(r: &mut R) -> Result<Self> {
        Ok(Self(r.var()?))
    }
    fn write(&self, w: &mut W) {
        w.var(self.0)
    }
}
macro_rules! record{($name:ident{$($f:ident:$t:ty),*})=>{
 #[derive(Clone,Default,Debug)]pub struct $name{$(pub $f:$t),*}
 impl Bin for $name{fn read(r:&mut R)->Result<Self>{Ok(Self{$($f:r.get()?),*})}fn write(&self,w:&mut W){$(self.$f.write(w);)*}}
}}
record!(V { x: f64, y: f64 });
impl Copy for V {}
record!(Material {
    bounce: f64,
    mask: i32,
    group: i32
});
impl Copy for Material {}
record!(Vertex { p: V, m: Material });
record!(Plane {
    n: V,
    d: f64,
    m: Material
});
record!(Goal {
    a: V,
    b: V,
    team: u8
});
record!(Body {
    p: V,
    v: V,
    gravity: V,
    r: f64,
    bounce: f64,
    mass: f64,
    damping: f64,
    color: i32,
    mask: i32,
    group: i32
});
record!(Joint {
    a: u8,
    b: u8,
    min: f64,
    max: f64,
    strength: f64,
    color: i32
});
record!(Settings {
    bounce: f64,
    mass: f64,
    damping: f64,
    acc: f64,
    kacc: f64,
    kdamp: f64,
    kick: f64,
    gravity: V,
    group: i32,
    r: f64,
    back: f64
});
record!(Colors{angle:u8,text:i32,inner:Vec<i32>});
#[derive(Default, Clone, Debug)]
pub struct Segment {
    // Derived after validating the endpoints. Never written to the network.
    pub geometry: SegmentGeometry,
    pub flags: u8,
    pub a: u8,
    pub b: u8,
    pub bias: f64,
    pub curve: f64,
    pub color: i32,
    pub m: Material,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct SegmentGeometry {
    pub a: V,
    pub b: V,
    pub origin: V,
    pub radius: f64,
}
impl Bin for Segment {
    fn read(r: &mut R) -> Result<Self> {
        let flags = r.byte()?;
        Ok(Self {
            flags,
            geometry: Default::default(),
            a: r.byte()?,
            b: r.byte()?,
            bias: if flags & 1 != 0 { r.get()? } else { 0. },
            curve: if flags & 2 != 0 {
                r.get()?
            } else {
                f64::INFINITY
            },
            color: if flags & 4 != 0 { r.get()? } else { 0 },
            m: r.get()?,
        })
    }
    fn write(&self, w: &mut W) {
        w.put(self.flags);
        w.put(self.a);
        w.put(self.b);
        if self.flags & 1 != 0 {
            w.put(self.bias)
        }
        if self.flags & 2 != 0 {
            w.put(self.curve)
        }
        if self.flags & 4 != 0 {
            w.put(self.color)
        }
        w.put(self.m)
    }
}
record!(Map{name:Option<String>,kind:u32,bw:f64,bh:f64,radius:f64,corner:f64,goal_line:f64,bg:u32,width:f64,height:f64,spawn:f64,settings:Settings,view:u16,follow:u8,store:u8,full:u8,vertices:Vec<Vertex>,segments:Vec<Segment>,planes:Vec<Plane>,goals:Vec<Goal>,discs:Vec<Body>,joints:Vec<Joint>,red:Vec<V>,blue:Vec<V>});
#[derive(Clone, Debug, Default)]
pub struct Arena(pub u8, pub std::sync::Arc<Map>);
impl Bin for Arena {
    fn read(r: &mut R) -> Result<Self> {
        let id = r.byte()?;
        let mut map: Map = if id == 255 {
            r.get()?
        } else {
            let mut maps = R(include_bytes!("arenas.bin"));
            for _ in 0..id {
                let n = maps.short()?;
                maps.take(n.into())?;
            }
            let n = maps.short()?;
            let mut entry = R(maps.take(n.into())?);
            entry.byte()?;
            entry.get()?
        };
        if map
            .segments
            .iter()
            .any(|s| s.a as usize >= map.vertices.len() || s.b as usize >= map.vertices.len())
            || !map.width.is_finite()
            || !map.height.is_finite()
            || map.width <= 0.
            || map.height <= 0.
        {
            return Err("Estadio inválido".into());
        }
        for s in &mut map.segments {
            s.prepare(map.vertices[s.a as usize].p, map.vertices[s.b as usize].p);
        }
        Ok(Self(id, map.into()))
    }
    fn write(&self, w: &mut W) {
        w.put(self.0);
        if self.0 == 255 {
            self.1.write(w)
        }
    }
}
record!(Player{admin:u8,number:i32,avatar:Option<String>,override_avatar:Option<String>,sync:u8,flag:Option<String>,meta:i32,name:Option<String>,input:u32,id:Id,kicking:u8,charge:i16,cool:u8,team:u8,disc:i16});
record!(Match{discs:Vec<Body>,delay:i32,phase:i32,red:u32,blue:u32,time:f64,pause:i32,conceded:u8});
impl Bin for Option<Match> {
    fn read(r: &mut R) -> Result<Self> {
        if r.byte()? == 0 {
            Ok(None)
        } else {
            Ok(Some(r.get()?))
        }
    }
    fn write(&self, w: &mut W) {
        w.put(self.is_some() as u8);
        if let Some(v) = self {
            v.write(w)
        }
    }
}
record!(Room{name:Option<String>,locked:u8,score:i32,time:i32,burst:i16,rate:u8,min:u8,arena:Arena,game:Option<Match>,players:Vec<Player>,red:Colors,blue:Colors});
