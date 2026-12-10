//! Original VGA cockpit bitmaps, palette and instrument coordinate tables.
use crate::{compression, resource::Archive};
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Debug)]
pub struct Bitmap {
    pub width: usize,
    pub height: usize,
    pub x: i16,
    pub y: i16,
    pub hotspot: (i16, i16),
    pub pixels: Vec<u8>,
}
fn word(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}
impl Bitmap {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 16 {
            return Err("Truncated VGA bitmap header".into());
        }
        let width = word(bytes, 0) as usize;
        let height = word(bytes, 2) as usize;
        let count = width
            .checked_mul(height)
            .filter(|&n| n <= 64000)
            .ok_or("Invalid VGA bitmap size")?;
        let source = bytes
            .get(16..16 + count)
            .ok_or("Truncated VGA bitmap pixels")?;
        let flip = if bytes[15] & 0xf0 == 0 {
            bytes[14] >> 4
        } else {
            0
        };
        let mut pixels = vec![0; count];
        for y in 0..height {
            for x in 0..width {
                let offset = match flip {
                    0 => y * width + x,
                    1 => x * height + y,
                    2 => {
                        x * height
                            + if y % 2 == 0 {
                                y / 2
                            } else {
                                (height + y + 1) / 2
                            }
                    }
                    3 => {
                        if y % 2 == 0 {
                            x * ((height + 1) / 2) + y / 2
                        } else {
                            width * ((height + 1) / 2) + x * (height / 2) + y / 2
                        }
                    }
                    _ => return Err("Unsupported VGA bitmap layout".into()),
                };
                pixels[y * width + x] =
                    *source.get(offset).ok_or("Invalid VGA bitmap interlace")?;
            }
        }
        Ok(Self {
            width,
            height,
            x: word(bytes, 8) as i16,
            y: word(bytes, 10) as i16,
            hotspot: (word(bytes, 4) as i16, word(bytes, 6) as i16),
            pixels,
        })
    }
}

pub struct Dashboard {
    pub sprites: BTreeMap<[u8; 4], Bitmap>,
    pub palette: [[u8; 3]; 256],
    simd: Vec<u8>,
}
impl Dashboard {
    pub fn load(root: &Path, car_file: &str) -> Result<Self, String> {
        let id = car_file
            .strip_prefix("CAR")
            .and_then(|s| s.strip_suffix(".RES"))
            .ok_or("Invalid cockpit car resource name")?;
        let mut sprites = BTreeMap::new();
        for part in ['A', 'B'] {
            let file = format!("STD{part}{id}.PVS");
            let bytes = compression::decompress(
                &std::fs::read(root.join(&file)).map_err(|e| format!("{file}: {e}"))?,
            )?;
            for entry in Archive::parse(&bytes)?.entries {
                if entry.id[0] != b'!' {
                    sprites.insert(
                        entry.id,
                        Bitmap::parse(entry.bytes)
                            .map_err(|e| format!("{file} {:?}: {e}", entry.id))?,
                    );
                }
            }
        }
        if !sprites.contains_key(b"dash") {
            return Err("Original dashboard bitmap missing".into());
        }
        let bytes = compression::decompress(
            &std::fs::read(root.join("SDMAIN.PVS")).map_err(|e| e.to_string())?,
        )?;
        let archive = Archive::parse(&bytes)?;
        let palette_bytes = archive
            .get(b"!pal")
            .and_then(|b| b.get(16..784))
            .ok_or("Original VGA palette missing")?;
        let palette = std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                let c = palette_bytes[i * 3 + j];
                (c << 2) | (c >> 4)
            })
        });
        let bytes = std::fs::read(root.join(car_file)).map_err(|e| e.to_string())?;
        let simd = Archive::parse(&bytes)?
            .get(b"simd")
            .filter(|b| b.len() == crate::car::SIMD_SIZE)
            .ok_or("Cockpit instrument tables missing")?
            .to_vec();
        Ok(Self {
            sprites,
            palette,
            simd,
        })
    }

    /// Original 320x200 overlay. Alpha leaves the windshield open to the 3D view.
    pub fn rgba(&self, speed: u16, rpm: u16, gear: u8, steering: i16) -> Vec<u8> {
        let mut canvas = vec![None; 320 * 200];
        for id in [*b"roof", *b"dash"] {
            self.blit(&mut canvas, &id, None, false);
        }
        if let (Some(image), Some(mask)) = (self.sprites.get(b"dast"), self.sprites.get(b"dasm")) {
            for y in 0..image.height {
                for x in 0..image.width {
                    let at = y * image.width + x;
                    if mask.pixels.get(at).is_some_and(|&m| m == 255) && image.pixels[at] == 0 {
                        continue;
                    }
                    put(
                        &mut canvas,
                        image.x as i32 + x as i32,
                        image.y as i32 + y as i32,
                        image.pixels[at],
                    );
                }
            }
        }
        let wheel = if steering < -80 {
            b"whl1"
        } else if steering > 80 {
            b"whl3"
        } else {
            b"whl2"
        };
        self.blit(&mut canvas, wheel, None, false);
        self.blit(&mut canvas, b"ins2", None, false);
        let origin = self
            .sprites
            .get(b"ins2")
            .map(|s| (s.x as i32, s.y as i32))
            .unwrap_or((0, 0));
        let speed_y = word(&self.simd, 0x12a) as i16;
        if speed_y == 0 {
            let speed = (speed / 256).min(999);
            for (i, digit) in [speed / 100, (speed / 10) % 10, speed % 10]
                .into_iter()
                .enumerate()
            {
                if i == 0 && speed < 100 || i == 1 && speed < 10 {
                    continue;
                }
                let id = [b'd', b'i', b'g', b'0' + digit as u8];
                self.blit(
                    &mut canvas,
                    &id,
                    Some((
                        origin.0 + self.simd[0x12e + i * 2] as i32,
                        origin.1 + self.simd[0x12f + i * 2] as i32,
                    )),
                    true,
                );
            }
        } else if speed_y != -1 {
            self.needle(&mut canvas, 0x128, 0x12c, 0x12e, (speed / 640) as usize);
        }
        self.needle(&mut canvas, 0x1fe, 0x202, 0x204, (rpm >> 7) as usize);
        self.blit(&mut canvas, b"gbox", None, false);
        if gear <= self.simd[0].min(6) {
            let at = 0x1c + gear as usize * 4;
            let pos = (
                word(&self.simd, at) as i16 as i32,
                word(&self.simd, at + 2) as i16 as i32,
            );
            let origin = self
                .sprites
                .get(b"gbox")
                .map(|s| (s.x as i32, s.y as i32))
                .unwrap_or((0, 0));
            self.masked(
                &mut canvas,
                b"gnob",
                b"gnab",
                (origin.0 + pos.0, origin.1 + pos.1),
            );
        }
        canvas
            .into_iter()
            .flat_map(|p| match p {
                Some(i) => {
                    let c = self.palette[i as usize];
                    [c[0], c[1], c[2], 255]
                }
                None => [0, 0, 0, 0],
            })
            .collect()
    }
    fn blit(
        &self,
        canvas: &mut [Option<u8>],
        id: &[u8; 4],
        position: Option<(i32, i32)>,
        transparent: bool,
    ) {
        if let Some(image) = self.sprites.get(id) {
            let (px, py) = position.unwrap_or((image.x as i32, image.y as i32));
            for y in 0..image.height {
                for x in 0..image.width {
                    let color = image.pixels[y * image.width + x];
                    if !transparent || color != 0 {
                        put(canvas, px + x as i32, py + y as i32, color);
                    }
                }
            }
        }
    }
    fn masked(
        &self,
        canvas: &mut [Option<u8>],
        image: &[u8; 4],
        mask: &[u8; 4],
        position: (i32, i32),
    ) {
        if let (Some(image), Some(mask)) = (self.sprites.get(image), self.sprites.get(mask)) {
            // Sprite hotspots are separate from their default screen positions.
            let (px, py) = (
                position.0 - image.hotspot.0 as i32,
                position.1 - image.hotspot.1 as i32,
            );
            for y in 0..image.height {
                for x in 0..image.width {
                    let at = y * image.width + x;
                    if mask.pixels.get(at) == Some(&255) && image.pixels[at] == 0 {
                        continue;
                    }
                    put(canvas, px + x as i32, py + y as i32, image.pixels[at]);
                }
            }
        }
    }
    fn needle(
        &self,
        canvas: &mut [Option<u8>],
        center: usize,
        count: usize,
        points: usize,
        index: usize,
    ) {
        let count = word(&self.simd, count) as usize;
        if count == 0 || points + count * 2 > self.simd.len() {
            return;
        }
        let index = index.min(count - 1);
        let origin = self
            .sprites
            .get(b"ins2")
            .map(|s| (s.x as i32, s.y as i32))
            .unwrap_or((0, 0));
        let (mut x, mut y) = (
            origin.0 + word(&self.simd, center) as i16 as i32,
            origin.1 + word(&self.simd, center + 2) as i16 as i32,
        );
        let (end_x, end_y) = (
            origin.0 + self.simd[points + index * 2] as i32,
            origin.1 + self.simd[points + index * 2 + 1] as i32,
        );
        if !(0..320).contains(&x) || !(0..200).contains(&y) {
            return;
        }
        let dx = (end_x - x).abs();
        let sx = if x < end_x { 1 } else { -1 };
        let dy = -(end_y - y).abs();
        let sy = if y < end_y { 1 } else { -1 };
        let mut error = dx + dy;
        loop {
            put(canvas, x, y, 15);
            if x == end_x && y == end_y {
                break;
            }
            let twice = error * 2;
            if twice >= dy {
                error += dy;
                x += sx;
            }
            if twice <= dx {
                error += dx;
                y += sy;
            }
        }
    }
}
fn put(canvas: &mut [Option<u8>], x: i32, y: i32, color: u8) {
    if (0..320).contains(&x) && (0..200).contains(&y) {
        canvas[y as usize * 320 + x as usize] = Some(color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_original_cars_have_decodable_and_animated_cockpits() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../stunts_dos");
        for id in [
            "ANSX", "AUDI", "COUN", "FGTO", "JAGU", "LANC", "LM02", "P962", "PC04", "PMIN", "VETT",
        ] {
            let dash = Dashboard::load(&root, &format!("CAR{id}.RES")).unwrap();
            let idle = dash.rgba(0, 1000, 1, 0);
            let driving = dash.rgba(25000, 6000, 4, 120);
            assert_eq!(idle.len(), 320 * 200 * 4);
            assert_ne!(idle, driving, "{id} instruments must animate");
            assert!(idle.chunks_exact(4).filter(|p| p[3] == 255).count() > 10000);
            assert!(idle.chunks_exact(4).filter(|p| p[3] == 0).count() > 10000);
            // Instrument coordinates are local to ins2/gbox, not the screen.
            // Neither needles nor the gear lever may leak into the windshield.
            assert_eq!(
                driving[(90 * 320 + 160) * 4 + 3],
                0,
                "{id} windshield must stay transparent"
            );
        }
    }
}
