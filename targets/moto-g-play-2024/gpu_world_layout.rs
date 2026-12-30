//! W4 fixed-layout data validation. No command/shader input is accepted.
//! Caller identity and ranges come from the privileged owner and signed pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Vertices, Indices, Instances, Uniforms, Atlas, Draws }
impl Kind {
    pub fn bytes(self) -> u64 { match self { Self::Vertices => 32768*32, Self::Indices => 98304*2, Self::Instances => 256*128, Self::Uniforms => 928, Self::Atlas => 256*256*4, Self::Draws => 3*16*20 } }
}
/// Atlas dimensions are a signed profile choice, never an upload choice.
pub fn atlas_bytes_valid(bytes: u64) -> bool {
    // Optional signed RGBA8 2048..16 mip chain; native linear rows padded to 256 B (8 levels).
    matches!(bytes, 262144 | 1048576 | 4194304 | 16777216 | 22376448)
}
#[derive(Clone, Copy, Debug)]
pub struct Range { pub kind: Kind, pub base: u64 }
pub struct Layout { owner: u64, ranges: [Range;6] }
#[derive(Debug, PartialEq, Eq)]
pub enum Error { Owner, Layout, Range, Alignment, Value, Work }
#[inline(always)]
fn word(data: &[u8], i: usize) -> u32 { u32::from_le_bytes(data[i..i+4].try_into().unwrap()) }
#[inline(always)]
fn float(data: &[u8], i: usize) -> f32 { f32::from_bits(word(data,i)) }
#[inline(always)]
fn finite(x: f32) -> bool { x.to_bits() & 0x7fffffff <= 10000.0f32.to_bits() }
impl Layout {
    pub fn new(owner: u64, ranges: [Range;6]) -> Result<Self,Error> {
        if owner==0 { return Err(Error::Owner); }
        for (i,r) in ranges.iter().enumerate() {
            let end=r.base.checked_add(r.kind.bytes()).ok_or(Error::Layout)?;
            if r.base & 4095 != 0 || r.base<0xf2c00000 || end>0xf3c00000 {return Err(Error::Layout);}
            for other in &ranges[..i] {
                if r.kind==other.kind || r.base<other.base+other.kind.bytes() && other.base<end {return Err(Error::Layout);}
            }
        }
        Ok(Self{owner,ranges})
    }
    pub fn update(&self, caller: u64, address: u64, data: &[u8]) -> Result<Kind,Error> {
        if caller!=self.owner {return Err(Error::Owner);}
        if data.is_empty() || address & 3 != 0 || data.len() & 3 != 0 {return Err(Error::Alignment);}
        let end=address.checked_add(data.len() as u64).ok_or(Error::Range)?;
        let range=self.ranges.iter().find(|r|address>=r.base && end<=r.base+r.kind.bytes()).ok_or(Error::Range)?;
        payload(range.kind,(address-range.base) as usize,data)?;Ok(range.kind)
    }
}
#[inline(never)]
pub fn payload(kind: Kind, offset: usize, data: &[u8]) -> Result<(),Error> {
    payload_sized(kind, kind.bytes(), offset, data)
}
// The paired spans are part of the signed layout, never supplied by a draw.
pub const LARGE_VB: u64 = 65_536 * 32;
pub const LARGE_IB: u64 = 196_608 * 2;
pub fn valid_span(kind: Kind, len: u64) -> bool {
    match kind {
        Kind::Vertices => len == kind.bytes() || len == LARGE_VB,
        Kind::Indices => len == kind.bytes() || len == LARGE_IB,
        Kind::Atlas => atlas_bytes_valid(len),
        Kind::Instances => matches!(len, 32768 | 131072),
        _ => len == kind.bytes(),
    }
}
/// Standalone callers retain the default number of instances.
#[inline(never)]
pub fn payload_sized(kind: Kind, signed_bytes: u64, offset: usize, data: &[u8]) -> Result<(),Error> {
    payload_profile(kind, signed_bytes, offset, data, Kind::Instances.bytes())
}
#[inline(never)]
pub fn payload_profile(kind: Kind, signed_bytes: u64, offset: usize, data: &[u8], instance_bytes: u64) -> Result<(),Error> {
    payload_for_geometry(kind, signed_bytes, offset, data, instance_bytes, false)
}

#[inline(never)]
pub fn payload_for_geometry(kind: Kind, signed_bytes: u64, offset: usize, data: &[u8], instance_bytes: u64, large: bool) -> Result<(),Error> {
    if kind == Kind::Vertices && (signed_bytes == LARGE_VB) != large
        || kind == Kind::Indices && (signed_bytes == LARGE_IB) != large {
        return Err(Error::Layout);
    }
    if !valid_span(kind,signed_bytes) || !valid_span(Kind::Instances,instance_bytes) {
        return Err(Error::Layout);
    }
    if data.is_empty() || offset as u64>signed_bytes || data.len() as u64>signed_bytes-offset as u64 {return Err(Error::Range);}
    match kind {
        Kind::Vertices => {
            if offset%32!=0 || data.len()%32!=0 {return Err(Error::Alignment);}
            for v in data.chunks_exact(32) {
                for at in [0,4,8,16,20] {if !finite(float(v,at)){return Err(Error::Value);}}
                if word(v,12)&0xc0000000!=0 || word(v,28)>=16 {return Err(Error::Value);}
            }
        }
        Kind::Indices => {
            if offset%4!=0 || data.len()%4!=0 {return Err(Error::Alignment);}
            // Every possible u16 addresses one of 65536 vertices in the large pair.
            if !large && data.chunks_exact(2).any(|x| u16::from_le_bytes([x[0],x[1]]) >= 32768) {
                return Err(Error::Range);
            }
        }
        Kind::Instances => {
            if offset%128!=0 || data.len()%128!=0 {return Err(Error::Alignment);}
            for v in data.chunks_exact(128) {
                for at in (0..112).step_by(4) {if !finite(float(v,at)){return Err(Error::Value);}}
                for j in 0..4 {let x=float(v,96+j*4);if x<0.0||x>if j==3{1.0}else{8.0}{return Err(Error::Value);}}
                let material=word(v,112);if material>=16&&material!=255 || word(v,116)&!3!=0 || word(v,120)!=0 || word(v,124)!=0 {return Err(Error::Value);}
            }
        }
        Kind::Uniforms => {
            if offset!=0 || data.len()!=928 {return Err(Error::Alignment);}
            for at in (0..928).step_by(4) {if !finite(float(data,at)){return Err(Error::Value);}}
            for at in (80..96).step_by(4) {if float(data,at)!=0.0{return Err(Error::Value);}}
            for m in data[160..].chunks_exact(48) {
                for j in 0..4 {let x=float(m,j*4);if x<0.0||x>if j==3{1.0}else{8.0}{return Err(Error::Value);}}
                let u=float(m,16);let v=float(m,20);let w=float(m,24);let h=float(m,28);
                if u<0.0||v<0.0||w<0.0||h<0.0||u+w>1.0||v+h>1.0{return Err(Error::Value);}
                let mode=float(m,32);let cutoff=float(m,36);let gain=float(m,40);
                if mode!=0.0&&mode!=1.0&&mode!=2.0 || !(0.0..=1.0).contains(&cutoff) || !(0.0..=8.0).contains(&gain) || float(m,44)!=0.0{return Err(Error::Value);}
            }
        }
        Kind::Atlas => {if offset%4!=0||data.len()%4!=0{return Err(Error::Alignment);}}
        Kind::Draws => {
            // Full fixed draw block only: cross-record workload stays bounded.
            if offset!=0||data.len()!=960{return Err(Error::Alignment);}
            let limit=(instance_bytes/128) as u32;
            let mut work=0u64;
            for d in data.chunks_exact(20) {
                let n=word(d,0);let instances=word(d,4);let first=word(d,8);let vertex_offset=word(d,12);let instance=word(d,16);
                let capacity = if large { 196_608 } else { 98_304 };
                if n%3!=0||first>capacity||n>capacity-first||vertex_offset!=0||instance>limit||instances>limit-instance{return Err(Error::Range);}
                work+=u64::from(n)*u64::from(instances);if work>1048576{return Err(Error::Work);}
            }
        }
    }
    Ok(())
}
