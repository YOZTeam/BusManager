//! Bus liveries: small pictures (decals) painted on both sides of a bus. Players draw them in the
//! paint studio or import their own PNG/JPG. They are stored in the config folder and shared by
//! every save.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use std::sync::Mutex;

pub const W: usize = 384;
pub const H: usize = 64;
const _: () = assert!(W == busmanager_proto::SIGNATURE_W && H == busmanager_proto::SIGNATURE_H);
pub const MAX: usize = 24;

pub type Rgba = [u8; 4];

#[derive(Clone, Debug, PartialEq)]
pub struct Livery {
    pub id: u8,
    pub name: String,
    pub px: Vec<u8>,
}

impl Livery {
    pub fn blank(id: u8, name: &str) -> Self {
        Livery {
            id,
            name: name.to_string(),
            px: vec![0; W * H * 4],
        }
    }
}

// --- Pixel tools ----------------------------------------------------------------------

pub fn put(px: &mut [u8], x: i32, y: i32, c: Rgba) {
    if x < 0 || y < 0 || x >= W as i32 || y >= H as i32 {
        return;
    }
    let i = (y as usize * W + x as usize) * 4;
    px[i..i + 4].copy_from_slice(&c);
}

pub fn get(px: &[u8], x: i32, y: i32) -> Rgba {
    if x < 0 || y < 0 || x >= W as i32 || y >= H as i32 {
        return [0; 4];
    }
    let i = (y as usize * W + x as usize) * 4;
    [px[i], px[i + 1], px[i + 2], px[i + 3]]
}

/// A round brush of diameter `size` (1 = single pixel).
pub fn dot(px: &mut [u8], x: i32, y: i32, size: i32, c: Rgba) {
    let r = size as f32 / 2.0;
    let lo = -(size / 2);
    for dy in lo..lo + size {
        for dx in lo..lo + size {
            let cx = dx as f32 + 0.5 - (r + lo as f32);
            let cy = dy as f32 + 0.5 - (r + lo as f32);
            if size <= 2 || cx * cx + cy * cy <= r * r {
                put(px, x + dx, y + dy, c);
            }
        }
    }
}

pub fn line(px: &mut [u8], x0: i32, y0: i32, x1: i32, y1: i32, size: i32, c: Rgba) {
    let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
    let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
    let (mut x, mut y, mut err) = (x0, y0, dx + dy);
    loop {
        dot(px, x, y, size, c);
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

pub fn rect(px: &mut [u8], x0: i32, y0: i32, x1: i32, y1: i32, filled: bool, c: Rgba) {
    let (xa, xb) = (x0.min(x1), x0.max(x1));
    let (ya, yb) = (y0.min(y1), y0.max(y1));
    for y in ya..=yb {
        for x in xa..=xb {
            if filled || x == xa || x == xb || y == ya || y == yb {
                put(px, x, y, c);
            }
        }
    }
}

pub fn ellipse(px: &mut [u8], x0: i32, y0: i32, x1: i32, y1: i32, filled: bool, c: Rgba) {
    let (xa, xb) = (x0.min(x1), x0.max(x1));
    let (ya, yb) = (y0.min(y1), y0.max(y1));
    let (cx, cy) = ((xa + xb) as f32 / 2.0, (ya + yb) as f32 / 2.0);
    let (rx, ry) = (
        ((xb - xa) as f32 / 2.0).max(0.5),
        ((yb - ya) as f32 / 2.0).max(0.5),
    );
    for y in ya..=yb {
        for x in xa..=xb {
            let d = ((x as f32 - cx) / rx).powi(2) + ((y as f32 - cy) / ry).powi(2);
            let edge = 1.0 - 1.4 / rx.min(ry).max(1.4);
            if d <= 1.0 && (filled || d >= edge * edge) {
                put(px, x, y, c);
            }
        }
    }
}

/// Flood fill (4-connected) of the region around (x, y).
pub fn fill(px: &mut [u8], x: i32, y: i32, c: Rgba) {
    let target = get(px, x, y);
    if target == c || x < 0 || y < 0 || x >= W as i32 || y >= H as i32 {
        return;
    }
    let mut stack = vec![(x, y)];
    while let Some((cx, cy)) = stack.pop() {
        if cx < 0 || cy < 0 || cx >= W as i32 || cy >= H as i32 || get(px, cx, cy) != target {
            continue;
        }
        put(px, cx, cy, c);
        stack.extend([(cx + 1, cy), (cx - 1, cy), (cx, cy + 1), (cx, cy - 1)]);
    }
}

/// Scales a decoded picture to the canvas size (nearest neighbour, keeps the aspect ratio and
/// centres it on a transparent background).
pub fn fit(src: &[u8], sw: usize, sh: usize) -> Vec<u8> {
    let mut out = vec![0u8; W * H * 4];
    if sw == 0 || sh == 0 || src.len() < sw * sh * 4 {
        return out;
    }
    let s = (W as f32 / sw as f32).min(H as f32 / sh as f32);
    let (dw, dh) = (
        ((sw as f32 * s).round() as usize).clamp(1, W),
        ((sh as f32 * s).round() as usize).clamp(1, H),
    );
    let (ox, oy) = ((W - dw) / 2, (H - dh) / 2);
    for y in 0..dh {
        for x in 0..dw {
            let (sx, sy) = (x * sw / dw, y * sh / dh);
            let i = (sy * sw + sx) * 4;
            let o = ((oy + y) * W + ox + x) * 4;
            out[o..o + 4].copy_from_slice(&src[i..i + 4]);
        }
    }
    out
}

// --- Saving ---------------------------------------------------------------------------

pub(crate) fn encode(l: &Livery) -> Vec<u8> {
    let mut out = format!("LIV1\n{}\n", l.name.replace('\n', " ")).into_bytes();
    let mut i = 0;
    let px = &l.px;
    while i < px.len() {
        let c = &px[i..i + 4];
        let mut n = 1usize;
        while n < 255 && i + (n + 1) * 4 <= px.len() && &px[i + n * 4..i + n * 4 + 4] == c {
            n += 1;
        }
        out.push(n as u8);
        out.extend_from_slice(c);
        i += n * 4;
    }
    out
}

pub(crate) fn decode(id: u8, bytes: &[u8]) -> Option<Livery> {
    let rest = bytes.strip_prefix(b"LIV1\n")?;
    let nl = rest.iter().position(|b| *b == b'\n')?;
    let name = String::from_utf8_lossy(&rest[..nl]).to_string();
    let mut px = Vec::with_capacity(W * H * 4);
    for chunk in rest[nl + 1..].chunks_exact(5) {
        for _ in 0..chunk[0] {
            px.extend_from_slice(&chunk[1..5]);
        }
    }
    (px.len() == W * H * 4).then_some(Livery { id, name, px })
}

fn dir() -> Option<std::path::PathBuf> {
    dirs::config_dir().map(|d| d.join("BusManager").join("liveries"))
}

// --- Resource -------------------------------------------------------------------------

static HANDLES: Mutex<Vec<(u8, Handle<Image>)>> = Mutex::new(Vec::new());

/// The texture of a livery (id 0 = none).
pub fn handle(id: u8) -> Option<Handle<Image>> {
    HANDLES
        .lock()
        .ok()?
        .iter()
        .find(|(i, _)| *i == id && id != 0)
        .map(|(_, h)| h.clone())
}

/// Pixels of a livery for the 2D thumbnails.
static PIXELS: Mutex<Vec<(u8, Vec<u8>)>> = Mutex::new(Vec::new());

pub fn pixels(id: u8) -> Option<Vec<u8>> {
    PIXELS
        .lock()
        .ok()?
        .iter()
        .find(|(i, _)| *i == id && id != 0)
        .map(|(_, p)| p.clone())
}

#[derive(Resource, Default)]
pub struct Liveries {
    pub list: Vec<Livery>,
    pub version: u32,
    /// Ids whose pixels changed and need uploading.
    dirty: Vec<u8>,
}

impl Liveries {
    pub fn load() -> Self {
        let mut s = Liveries::default();
        if let Some(d) = dir() {
            if let Ok(rd) = std::fs::read_dir(d) {
                for e in rd.flatten() {
                    let p = e.path();
                    let id = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .and_then(|s| s.parse::<u8>().ok());
                    if let (Some(id), Ok(b)) = (id, std::fs::read(&p)) {
                        if id != 0 {
                            if let Some(l) = decode(id, &b) {
                                s.dirty.push(id);
                                s.list.push(l);
                            }
                        }
                    }
                }
            }
        }
        s.list.sort_by_key(|l| l.id);
        s
    }

    pub fn get(&self, id: u8) -> Option<&Livery> {
        self.list.iter().find(|l| l.id == id)
    }

    pub fn can_add(&self) -> bool {
        self.list.len() < MAX
    }

    fn next_id(&self) -> u8 {
        (1..=255u8).find(|i| self.get(*i).is_none()).unwrap_or(255)
    }

    /// Stores a new livery or replaces the one with the same id; returns its id.
    pub fn save(&mut self, mut l: Livery) -> u8 {
        if l.id == 0 || self.get(l.id).is_none() {
            if !self.can_add() {
                return 0;
            }
            if l.id == 0 {
                l.id = self.next_id();
            }
        }
        let id = l.id;
        if let Some(d) = dir() {
            let _ = std::fs::create_dir_all(&d);
            let _ = std::fs::write(d.join(format!("{id}.liv")), encode(&l));
        }
        match self.list.iter_mut().find(|x| x.id == id) {
            Some(x) => *x = l,
            None => self.list.push(l),
        }
        self.list.sort_by_key(|l| l.id);
        self.dirty.push(id);
        self.version += 1;
        id
    }

    pub fn delete(&mut self, id: u8) {
        self.list.retain(|l| l.id != id);
        if let Some(d) = dir() {
            let _ = std::fs::remove_file(d.join(format!("{id}.liv")));
        }
        if let Ok(mut h) = HANDLES.lock() {
            h.retain(|(i, _)| *i != id);
        }
        if let Ok(mut p) = PIXELS.lock() {
            p.retain(|(i, _)| *i != id);
        }
        self.version += 1;
    }
}

/// Uploads changed liveries to the GPU. An existing image is updated in place, so buses already
/// wearing it change at once.
pub fn sync(mut l: ResMut<Liveries>, mut images: ResMut<Assets<Image>>) {
    if l.dirty.is_empty() {
        return;
    }
    let ids = std::mem::take(&mut l.dirty);
    for id in ids {
        let Some(liv) = l.get(id) else { continue };
        let data = liv.px.clone();
        if let Ok(mut p) = PIXELS.lock() {
            p.retain(|(i, _)| *i != id);
            p.push((id, data.clone()));
        }
        let existing = handle(id);
        match existing.and_then(|h| images.get_mut(&h)) {
            Some(img) => img.data = Some(data),
            None => {
                let mut img = Image::new(
                    Extent3d {
                        width: W as u32,
                        height: H as u32,
                        depth_or_array_layers: 1,
                    },
                    TextureDimension::D2,
                    data,
                    TextureFormat::Rgba8UnormSrgb,
                    RenderAssetUsages::default(),
                );
                img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
                let h = images.add(img);
                if let Ok(mut hs) = HANDLES.lock() {
                    hs.retain(|(i, _)| *i != id);
                    hs.push((id, h));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgba = [255, 0, 0, 255];

    #[test]
    fn fill_stays_inside_outline() {
        let mut px = vec![0; W * H * 4];
        rect(&mut px, 10, 10, 20, 20, false, RED);
        fill(&mut px, 15, 15, [0, 0, 255, 255]);
        assert_eq!(get(&px, 15, 15), [0, 0, 255, 255]);
        assert_eq!(get(&px, 5, 5), [0; 4]);
        assert_eq!(get(&px, 10, 10), RED);
    }

    #[test]
    fn line_reaches_both_ends() {
        let mut px = vec![0; W * H * 4];
        line(&mut px, 3, 4, 90, 40, 1, RED);
        assert_eq!(get(&px, 3, 4), RED);
        assert_eq!(get(&px, 90, 40), RED);
    }

    #[test]
    fn ellipse_filled_has_centre_not_corner() {
        let mut px = vec![0; W * H * 4];
        ellipse(&mut px, 10, 10, 30, 30, true, RED);
        assert_eq!(get(&px, 20, 20), RED);
        assert_eq!(get(&px, 10, 10), [0; 4]);
    }

    #[test]
    fn save_format_roundtrips() {
        let mut l = Livery::blank(3, "Test");
        rect(&mut l.px, 0, 0, 100, 30, true, RED);
        let back = decode(3, &encode(&l)).unwrap();
        assert_eq!(back, l);
    }

    #[test]
    fn fit_keeps_aspect() {
        let src = vec![255u8; 10 * 10 * 4];
        let out = fit(&src, 10, 10);
        assert_eq!(get(&out, W as i32 / 2, H as i32 / 2)[3], 255);
        assert_eq!(get(&out, 2, 2)[3], 0);
    }

    #[test]
    fn out_of_range_is_ignored() {
        let mut px = vec![0; W * H * 4];
        put(&mut px, -1, 0, RED);
        put(&mut px, W as i32, 0, RED);
        dot(&mut px, 0, 0, 5, RED);
    }
}
