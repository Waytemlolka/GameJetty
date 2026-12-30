//! Per-game local artwork. Only generated thumbnails live in GameJetty's folder.
use crate::{
    art::{Request, Source},
    library::{Art, Game},
    storage,
};
use std::{
    collections::HashSet,
    io::{self, Cursor},
    path::{Path, PathBuf},
    sync::Arc,
};

const SIGNATURE: &[u8] = b"GJART1\r\n";
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) enum Slot {
    Cover,
    Banner,
}
impl Slot {
    pub(crate) fn size(self) -> (u32, u32) {
        match self {
            Self::Cover => (600, 900),
            Self::Banner => (1380, 460),
        }
    }
    fn name(self, id: u32) -> String {
        let prefix = match self {
            Self::Cover => "cover",
            Self::Banner => "banner",
        };
        format!("{prefix}-{id}.gjart")
    }
    pub(crate) fn path(self, dir: &Path, id: u32) -> PathBuf {
        dir.join(self.name(id))
    }
    pub(crate) fn parse(name: &str) -> Option<(u32, Slot)> {
        let (part, id) = name.strip_suffix(".gjart")?.split_once('-')?;
        let slot = match part {
            "cover" => Self::Cover,
            "banner" => Self::Banner,
            _ => return None,
        };
        let id = id.parse().ok()?;
        (id > 0 && name == slot.name(id)).then_some((id, slot))
    }
    pub(crate) fn active(self, art: &Art) -> bool {
        matches!(
            match self {
                Self::Cover => &art.cover,
                Self::Banner => &art.hero,
            },
            Some(Source::Custom(..))
        )
    }
    fn install(self, art: &mut Art, path: Option<PathBuf>) {
        let key = path.map(|p| Arc::new(Request::Custom(p, self)));
        let replace = |value: &mut Option<Source>| {
            let original = match value.take() {
                Some(Source::Custom(_, old)) => *old,
                other => other,
            };
            *value = if let Some(key) = &key {
                Some(Source::Custom(key.clone(), Box::new(original)))
            } else {
                original
            };
        };
        match self {
            Self::Cover => replace(&mut art.cover),
            Self::Banner => {
                replace(&mut art.hero);
                replace(&mut art.head);
            }
        }
    }
}

pub(crate) fn apply(dir: &Path, games: &mut [Game]) {
    let Ok(items) = storage::artwork_files(dir) else {
        return;
    };
    if items.is_empty() {
        return;
    }
    let saved: HashSet<_> = items.into_iter().collect();
    for g in games {
        for slot in [Slot::Cover, Slot::Banner] {
            if saved.contains(&(g.id, slot)) {
                slot.install(&mut g.art, Some(slot.path(dir, g.id)));
            }
        }
    }
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn inspect(data: &[u8]) -> io::Result<(u32, u32)> {
    let bytes = data
        .strip_prefix(SIGNATURE)
        .filter(|b| b.starts_with(&[0xff, 0xd8]) && b.ends_with(&[0xff, 0xd9]))
        .ok_or_else(invalid)?;
    let dim = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Jpeg)
        .into_dimensions()
        .map_err(|_| invalid())?;
    if dim != Slot::Cover.size() && dim != Slot::Banner.size() {
        return Err(invalid());
    }
    Ok(dim)
}

pub(crate) fn validate(data: &[u8]) -> io::Result<()> {
    inspect(data).map(|_| ())
}
pub(crate) fn jpeg(file: &Path, slot: Slot) -> io::Result<Vec<u8>> {
    let mut bytes = storage::read(file)?;
    if inspect(&bytes)? != slot.size() {
        return Err(invalid());
    }
    bytes.drain(..SIGNATURE.len());
    Ok(bytes)
}

fn thumbnail(path: &Path, slot: Slot) -> io::Result<Vec<u8>> {
    use image::{
        ImageFormat, ImageReader,
        codecs::jpeg::JpegEncoder,
        imageops::{FilterType, crop_imm, resize},
    };
    if !path
        .extension()
        .and_then(|v| v.to_str())
        .is_some_and(|ext| {
            ["jpg", "jpeg", "png"]
                .iter()
                .any(|e| ext.eq_ignore_ascii_case(e))
        })
    {
        return Err(invalid());
    }
    let bytes = storage::read(path)?;
    let open = || ImageReader::new(Cursor::new(&bytes)).with_guessed_format();
    let reader = open()?;
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg)) {
        return Err(invalid());
    }
    let (w, h) = reader.into_dimensions().map_err(|_| invalid())?;
    if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) || w * h > 20_000_000 {
        return Err(invalid());
    }
    let mut reader = open()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(160 << 20);
    reader.limits(limits);
    let bitmap = reader.decode().map_err(|_| invalid())?.into_rgb8();
    let (width, height) = slot.size();
    // Crop before resizing. A one-pixel panorama must not allocate a huge intermediate image.
    let cw = w.min((h * width / height).max(1));
    let ch = h.min((w * height / width).max(1));
    let cropped = crop_imm(&bitmap, (w - cw) / 2, (h - ch) / 2, cw, ch);
    let compact = resize(&*cropped, width, height, FilterType::Triangle);
    let mut out = SIGNATURE.to_vec();
    JpegEncoder::new_with_quality(&mut out, 91)
        .encode_image(&compact)
        .map_err(|_| invalid())?;
    Ok(out)
}

fn edit(file: &Path, slot: Slot, path: Option<&Path>) -> io::Result<()> {
    let bytes = path.map(|p| thumbnail(p, slot)).transpose()?;
    storage::edit_art(file, bytes.as_deref())
}
use crate::{App, Msg, Panel, picker};
use iced::{Task, window};
impl App {
    pub(crate) fn can_change_art(&self) -> bool {
        self.file.is_some() && self.local.as_ref().is_some_and(|l| !l.inspect)
    }
    pub(crate) fn begin_art(&mut self, slot: Slot, reset: bool) -> Task<Msg> {
        let (Some(window), Panel::Artwork(i)) = (self.window, self.panel) else {
            return Task::none();
        };
        if !self.can_change_art()
            || self.changing_art.is_some()
            || self
                .local
                .as_ref()
                .is_some_and(|l| l.scanning || l.importing)
        {
            return Task::none();
        }
        let Some(g) = self.db.games.get(i) else {
            return Task::none();
        };
        if reset && !slot.active(&g.art) {
            return Task::none();
        }
        let id = g.id;
        self.changing_art = Some((id, slot));
        self.art_failed = None;
        if reset {
            return self.write_art(id, slot, None);
        }
        window::run(window, |w| picker::Kind::Image.pick(w))
            .map(move |chosen| Msg::ImageChosen(id, slot, chosen))
    }
    pub(crate) fn write_art(&mut self, id: u32, slot: Slot, path: Option<PathBuf>) -> Task<Msg> {
        if self.changing_art != Some((id, slot)) {
            return Task::none();
        }
        let Some(dir) = self.file.as_deref().and_then(Path::parent) else {
            self.changing_art = None;
            return Task::none();
        };
        let target = slot.path(dir, id);
        Task::perform(
            async move {
                edit(&target, slot, path.as_deref())
                    .map(|_| path.map(|_| target))
                    .map_err(|_| ())
            },
            move |result| Msg::ImageSaved(id, slot, result),
        )
    }
    pub(crate) fn finish_art(&mut self, id: u32, slot: Slot, result: Result<Option<PathBuf>, ()>) {
        if self.changing_art != Some((id, slot)) {
            return;
        }
        self.changing_art = None;
        if let Ok(path) = result {
            self.art.forget_custom(id, slot);
            if let Some(game) = self.db.games.iter_mut().find(|g| g.id == id) {
                slot.install(&mut game.art, path);
            }
        } else {
            self.art_failed = Some(id)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    struct Folder(PathBuf);
    impl Folder {
        fn new() -> Self {
            let folder = std::env::temp_dir().join(format!(
                "gj-images-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            fs::create_dir(&folder).unwrap();
            Self(folder)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    #[test]
    fn custom_art_is_local_resized_and_reversible() {
        let folder = Folder::new();
        let demo = crate::library::Library::default();
        let mut game = demo.games[0].clone();
        let path = folder.0.join("выбор.png");
        let orig = include_bytes!("../assets/icon.png");
        fs::write(&path, orig).unwrap();
        for slot in [Slot::Cover, Slot::Banner] {
            let file = slot.path(&folder.0, game.id);
            edit(&file, slot, Some(&path)).unwrap();
            let bytes = jpeg(&file, slot).unwrap();
            let image = image::load_from_memory(&bytes).unwrap();
            assert_eq!((image.width(), image.height()), slot.size());
            apply(&folder.0, std::slice::from_mut(&mut game));
            assert!(slot.active(&game.art));
            edit(&file, slot, None).unwrap();
            slot.install(&mut game.art, None);
            assert!(!slot.active(&game.art));
            assert!(matches!(game.art.cover, Some(Source::Ready(_))));
            assert!(matches!(game.art.hero, Some(Source::Ready(_))));
            assert!(!file.exists());
        }
        assert_eq!(fs::read(path).unwrap(), orig);
    }
    #[test]
    fn custom_art_rejects_bad_inputs_and_unowned_targets() {
        let folder = Folder::new();
        let file = Slot::Cover.path(&folder.0, 100);
        let path = folder.0.join("test.png");
        fs::write(&path, b"broken").unwrap();
        assert!(edit(&file, Slot::Cover, Some(&path)).is_err());
        assert!(!file.exists());
        fs::write(&file, b"unrelated").unwrap();
        fs::write(&path, include_bytes!("../assets/icon.png")).unwrap();
        assert!(edit(&file, Slot::Cover, Some(&path)).is_err());
        assert!(edit(&file, Slot::Cover, None).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"unrelated");
        assert_eq!(Slot::parse("cover-0100.gjart"), None);
        assert_eq!(Slot::parse("cover-100.gjart"), Some((100, Slot::Cover)));
        assert_eq!(Slot::parse("banner-100.gjart.png"), None);
        assert_eq!(Slot::parse("cover-0.gjart"), None);
    }
}
