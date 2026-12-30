//! Some Steam caches contain a PNG behind a .jpg file name. iced decodes
//! paths by extension, so load just these files as bytes near the viewport.
use iced::widget::image::Handle;
use std::{
    cell::Cell,
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

pub type Key = Arc<Request>;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Request {
    Raw(PathBuf),
    Custom(PathBuf, crate::decoration::Slot),
    Poster {
        old: Option<PathBuf>,
        hero: Option<PathBuf>,
        header: Option<PathBuf>,
    },
}

#[derive(Clone)]
pub enum Source {
    Ready(Handle),
    Deferred(Key),
    Custom(Key, Box<Option<Source>>),
}

#[derive(Default)]
pub struct Cache(HashMap<Key, Entry>);
struct Entry {
    handle: Option<Handle>,
    used: Cell<bool>,
    failed: bool,
}

impl Cache {
    pub fn start_frame(&self) {
        for entry in self.0.values() {
            entry.used.set(false);
        }
    }
    pub fn request(&mut self, path: &Key) -> bool {
        self.0.retain(|_, entry| entry.used.get());
        if self.0.contains_key(path) {
            return false;
        }
        self.0.insert(
            path.clone(),
            Entry {
                handle: None,
                used: Cell::new(true),
                failed: false,
            },
        );
        true
    }
    pub fn received(&mut self, path: &Key, handle: Option<Handle>) {
        // A refresh may have reused the same path for a different file.
        if self
            .0
            .get_key_value(path)
            .is_some_and(|(key, _)| Arc::ptr_eq(key, path))
            && let Some(entry) = self.0.get_mut(path)
        {
            entry.failed = handle.is_none();
            entry.handle = handle;
        }
    }
    pub fn get(&self, path: &Key) -> Option<&Option<Handle>> {
        let entry = self.0.get(path)?;
        entry.used.set(true);
        Some(&entry.handle)
    }
    pub fn failed(&self, path: &Key) -> bool {
        self.0.get(path).is_some_and(|entry| {
            entry.used.set(true);
            entry.failed
        })
    }
    pub fn forget_custom(&mut self, id: u32, slot: crate::decoration::Slot) {
        self.0.retain(|key,_|!matches!(&**key,Request::Custom(p,s) if *s==slot && p.file_name().and_then(|v|v.to_str()).and_then(crate::decoration::Slot::parse)==Some((id,slot))));
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
}
fn bytes(path: &Path) -> Option<Vec<u8>> {
    let bytes = crate::licenses::limited(path, 10_000_000)?;
    let (x, y) = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    (x > 0 && y > 0 && u64::from(x) * u64::from(y) <= 8_000_000).then_some(bytes)
}

// Older Steam art can be a 600x900 PNG containing a sharp header
// centered around y=272 on a very blurred canvas. Keep genuine posters with a PNG suffix
// mismatch. Only examine these few scanlines in a background viewport task.
fn is_strip(img: &image::RgbImage) -> bool {
    if img.dimensions() != (600, 900) {
        return false;
    }
    let edge = |y| {
        (8..592)
            .step_by(8)
            .map(|x| {
                let p = img.get_pixel(x, y).0;
                let q = img.get_pixel(x, y - 1).0;
                p.into_iter()
                    .zip(q)
                    .map(|(a, b)| u32::from(a.abs_diff(b)))
                    .sum::<u32>()
            })
            .sum::<u32>()
    };
    let outer = [58, 96, 480, 572, 705, 833]
        .map(edge)
        .into_iter()
        .sum::<u32>();
    let middle = [162, 202, 241, 274, 327, 381]
        .map(edge)
        .into_iter()
        .sum::<u32>();
    let seam = (129..=133)
        .chain(411..=415)
        .chain(152..=155)
        .chain(389..=392)
        .map(edge)
        .max()
        .unwrap_or_default();
    // Mean background variation below two levels/channel and a sharp
    // change at the header boundary. On solid black only the logo varies.
    const SAMPLES: u32 = 73 * 3;
    outer < 6 * SAMPLES * 2
        && middle > 2 * outer
        && (seam > 2 * SAMPLES || (outer < SAMPLES / 4 && middle > 4 * SAMPLES))
}

// Crop once at the original aspect ratio. Sending an actual thumbnail to
// iced avoids scaling a multi-megapixel hero whenever a row becomes visible.
fn portrait(img: &image::RgbImage) -> Handle {
    let (w, h) = img.dimensions();
    // Logo-only art with a black background has no useful side crop.
    // Keep both ends of the logo and center it on its own background.
    let black_edges = w > h
        && [h / 10, h * 9 / 10]
            .into_iter()
            .all(|y| (1..17).all(|n| img.get_pixel(w * n / 17, y).0.into_iter().all(|c| c < 18)));
    let scaled = if black_edges {
        let mut canvas = image::RgbImage::new(300, 450);
        let logo = image::imageops::thumbnail(img, 300, (300 * h / w).max(1));
        image::imageops::replace(&mut canvas, &logo, 0, (450 - i64::from(logo.height())) / 2);
        canvas
    } else {
        let cw = w.min((h * 2 / 3).max(1));
        let ch = h.min((w * 3 / 2).max(1));
        let crop = image::imageops::crop_imm(img, (w - cw) / 2, (h - ch) / 2, cw, ch);
        let mut cropped =
            image::imageops::resize(&*crop, 300, 450, image::imageops::FilterType::Triangle);
        // Wide illustrations sometimes have a line of promotional text across
        // the lower edge. Soften that edge on the derived thumbnail only.
        for (_, y, p) in cropped.enumerate_pixels_mut().skip(300 * 363) {
            let fade = ((y - 363) as f32 / 64.).min(1.);
            let weight = 1. - 0.90 * fade * fade * (3. - 2. * fade);
            p.0 = p.0.map(|c| (f32::from(c) * weight).round() as u8);
        }
        cropped
    };
    let rgba = image::DynamicImage::ImageRgb8(scaled).into_rgba8();
    Handle::from_rgba(300, 450, rgba.into_raw())
}

pub fn read(request: &Request) -> Option<Handle> {
    match request {
        Request::Raw(path) => bytes(path).map(Handle::from_bytes),
        Request::Custom(path, kind) => crate::decoration::jpeg(path, *kind)
            .ok()
            .map(Handle::from_bytes),
        Request::Poster { old, hero, header } => {
            read_poster(old.as_deref(), hero.as_deref(), header.as_deref())
        }
    }
}

fn read_poster(old: Option<&Path>, hero: Option<&Path>, header: Option<&Path>) -> Option<Handle> {
    let strip = if let Some(file) = old.and_then(bytes)
        && let Ok(img) = image::load_from_memory(&file)
    {
        let img = img.into_rgb8();
        if !is_strip(&img) {
            return Some(Handle::from_bytes(file));
        }
        Some(img)
    } else {
        None
    };
    for path in [hero, header].into_iter().flatten() {
        if let Some(data) = bytes(path)
            && let Ok(img) = image::load_from_memory(&data)
        {
            return Some(portrait(&img.into_rgb8()));
        }
    }
    let img = strip?;
    let sharp = image::imageops::crop_imm(&img, 0, 132, 600, 282).to_image();
    Some(portrait(&sharp))
}

/// Read only bounded, local Steam avatar files. Never look up remote profiles.
pub(crate) fn avatar(path: &Path) -> Option<Handle> {
    use std::os::windows::fs::MetadataExt;
    if !crate::storage::local_volume(path) {
        return None;
    }
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.file_attributes() & 0x400 != 0 || meta.len() > 1_000_000 {
        return None;
    }
    let bytes = crate::licenses::limited(path, 1_000_000)?;
    let reader = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .ok()?;
    let (x, y) = reader.into_dimensions().ok()?;
    if !(8..=1024).contains(&x) || !(8..=1024).contains(&y) {
        return None;
    }
    let mut avatar = image::load_from_memory(&bytes)
        .ok()?
        .resize_to_fill(64, 64, image::imageops::FilterType::Triangle)
        .into_rgba8();
    for (x, y, p) in avatar.enumerate_pixels_mut() {
        let distance = (x as f32 - 31.5).hypot(y as f32 - 31.5);
        p[3] = (p[3] as f32 * (32. - distance).clamp(0., 1.)) as u8;
    }
    Some(Handle::from_rgba(64, 64, avatar.into_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn avatar_rejects_bad_data_and_has_transparent_corners() {
        let folder = std::env::temp_dir().join(format!("gj-avatar-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let file = folder.join("avatar.png");
        std::fs::write(&file, b"broken").unwrap();
        assert!(avatar(&file).is_none());
        image::ImageBuffer::from_pixel(100, 75, image::Rgba([128u8, 64, 32, 255]))
            .save(&file)
            .unwrap();
        if let Handle::Rgba {
            width,
            height,
            pixels,
            ..
        } = avatar(&file).unwrap()
        {
            assert_eq!((width, height), (64, 64));
            assert_eq!(pixels[3], 0);
            assert_eq!(pixels[(32 * 64 + 32) * 4 + 3], 255);
        } else {
            panic!("expected a masked bitmap")
        }
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(folder).unwrap();
    }
    #[test]
    fn only_keep_images_near_the_current_page_and_reject_late_results() {
        let mut cache = Cache::default();
        let a = Arc::new(Request::Raw("first.jpg".into()));
        let b = Arc::new(Request::Raw("second.jpg".into()));
        assert!(cache.request(&a));
        assert!(!cache.request(&a));
        cache.received(&a, Some(Handle::from_bytes(b"png".as_slice())));
        cache.start_frame();
        assert!(cache.get(&a).unwrap().is_some());
        assert!(cache.request(&b));
        assert!(cache.get(&a).unwrap().is_some());
        cache.start_frame();
        assert!(cache.get(&b).unwrap().is_none());
        assert!(cache.request(&Arc::new(Request::Raw("third.jpg".into()))));
        assert!(cache.get(&a).is_none());
        cache.clear();
        let next = Arc::new(Request::Raw("first.jpg".into()));
        assert!(cache.request(&next));
        cache.received(&a, Some(Handle::from_bytes(b"old".as_slice())));
        assert!(cache.get(&next).unwrap().is_none());
    }
    #[test]
    fn strip_detection_covers_short_headers_and_dark_logo_art() {
        let header = image::RgbImage::from_fn(600, 900, |x, y| {
            if (154..391).contains(&y) {
                image::Rgb([if (x + y) % 2 == 0 { 182 } else { 40 }; 3])
            } else {
                image::Rgb([22; 3])
            }
        });
        assert!(is_strip(&header));
        let dark = image::RgbImage::from_fn(600, 900, |x, y| {
            if (200..340).contains(&y) && (44..550).contains(&x) {
                image::Rgb([0, if (x + y) % 2 == 0 { 150 } else { 30 }, 0])
            } else {
                image::Rgb([0; 3])
            }
        });
        assert!(is_strip(&dark));
        assert!(!is_strip(&image::RgbImage::new(600, 900)));
        let poster = image::RgbImage::from_fn(600, 900, |x, y| {
            image::Rgb([if (x + y) % 2 == 0 { 221 } else { 45 }; 3])
        });
        assert!(!is_strip(&poster));
    }
    #[test]
    fn dark_wide_logo_survives_without_losing_either_edge() {
        let logo = image::RgbImage::from_fn(600, 280, |x, y| {
            if (100..180).contains(&y) && !(40..560).contains(&x) {
                image::Rgb([255; 3])
            } else {
                image::Rgb([0; 3])
            }
        });
        let Handle::Rgba { pixels, .. } = portrait(&logo) else {
            panic!()
        };
        for x in [9, 291] {
            assert_eq!(pixels[(225 * 300 + x) * 4], 255);
        }
        assert_eq!(pixels[0], 0);
    }
}
