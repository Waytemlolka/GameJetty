use crate::art::Source;
use crate::organization::{Collection, Organization};
use iced::widget::image::Handle;
use std::path::PathBuf;
pub const ACCOUNTS: [&str; 4] = ["North", "Echo", "Orbit", "Jet"];
#[derive(Clone)]
pub struct Art {
    pub cover: Option<Source>,
    pub head: Option<Source>,
    pub hero: Option<Source>,
}
#[derive(Clone)]
pub struct Game {
    pub id: u32,
    pub name: String,
    pub profiles: &'static [usize],
    pub access: Vec<(usize, crate::licenses::Access)>,
    pub kind: u32,
    pub installed: bool,
    pub hours: u16,
    pub last: &'static str,
    pub size: String,
    pub installed_bytes: Option<u64>,
    pub default: Option<usize>,
    pub art: Art,
    pub paths: Vec<PathBuf>,
    pub played: u64,
}
macro_rules! game {
    ($id:literal,$name:literal,$accounts:expr,$installed:literal,$hours:literal,$last:expr,$size:expr,$pref:literal) => {
        Game {
            id: $id,
            name: $name.into(),
            profiles: $accounts,
            access: vec![],
            kind: 1,
            installed: $installed,
            hours: $hours,
            last: $last,
            installed_bytes: None,
            size: crate::tr_format!("{} ГБ", "{} GB", $size),
            default: Some($pref),
            paths: vec![],
            played: 0,
            art: Art {
                cover: Some(Source::Ready(Handle::from_bytes(
                    include_bytes!(concat!("../assets/demo/", $id, "-cover.jpg")).as_slice(),
                ))),
                head: Some(Source::Ready(Handle::from_bytes(
                    include_bytes!(concat!("../assets/demo/", $id, "-head.jpg")).as_slice(),
                ))),
                hero: Some(Source::Ready(Handle::from_bytes(
                    include_bytes!(concat!("../assets/demo/", $id, "-hero.jpg")).as_slice(),
                ))),
            },
        }
    };
}
const DEMO_GROUPS: [(&str, &str); 3] = [
    ("Пройти позже", "Play later"),
    ("С друзьями", "With friends"),
    ("Открытый мир", "Open world"),
];

fn demo_group(index: usize) -> &'static str {
    let (ru, en) = DEMO_GROUPS[index];
    crate::tr!(ru, en)
}

impl crate::App {
    /// Update cached presentation without rescanning Steam or replacing loaded artwork.
    pub(crate) fn relocalize_library(&mut self) {
        if let Some(local) = &mut self.local {
            local.info.relocalize_profiles();
            for game in self.db.games.iter_mut().filter(|g| g.installed) {
                game.size = crate::steam::disk_size(game.installed_bytes.unwrap_or_default());
            }
            return;
        }

        // Reuse only the labels from the offline fixture. The performance
        // samples repeat its rows and never change their underlying order.
        macro_rules! game {
            ($id:literal,$name:literal,$accounts:expr,$installed:literal,$hours:literal,$last:expr,$size:expr,$pref:literal) => {
                ($last, $size)
            };
        }
        let labels = include!("fixture.rs");
        for (game, (last, size)) in self.db.games.iter_mut().zip(labels.into_iter().cycle()) {
            game.last = last;
            game.size = crate::tr_format!("{size} ГБ", "{size} GB");
        }
        for (index, (ru, en)) in DEMO_GROUPS.into_iter().enumerate() {
            let current = crate::tr!(en, ru);
            if let Some(i) = self
                .db
                .org
                .collections
                .iter()
                .position(|c| c.name == current)
                && self.db.org.can_name(demo_group(index), Some(i))
            {
                self.db.org.collections[i].name = demo_group(index).into();
            }
        }
    }
}

fn demo() -> Vec<Game> {
    Vec::from(include!("fixture.rs"))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Installed,
    Missing,
    Family,
    Hidden,
    Personal,
    Games,
    Software,
    Demos,
    Starred,
    Account(usize),
    Collection(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Recent,
    Name,
    Hours,
}
pub struct Library {
    pub filter: Filter,
    pub sort: Sort,
    pub org: Organization,
    pub games: Vec<Game>,
    pub hidden: std::collections::BTreeSet<usize>,
}
impl Default for Library {
    fn default() -> Self {
        let games = demo();
        let ids = |indices: &[usize]| indices.iter().map(|&i| games[i].id).collect();
        let org = Organization {
            favorites: ids(&[0, 2, 3, 5, 8, 11]),
            collections: vec![
                Collection::new(demo_group(0), ids(&[2, 5, 7, 9, 10, 15, 16])),
                Collection::new(demo_group(1), ids(&[2, 12, 13, 16, 19, 22])),
                Collection::new(demo_group(2), ids(&[0, 1, 2, 3, 5, 6, 14, 19])),
            ],
        };
        Self {
            games,
            org,
            ..Self::empty()
        }
    }
}
impl Library {
    // The test data never opens Steam or reads a local account. Distinct handles
    // prevent the renderer from sharing a single texture for repeated artwork.
    pub fn sample(count: usize) -> Self {
        let template = Self::default();
        let unique = |art: &Option<Source>| match art {
            Some(Source::Ready(Handle::Bytes(_, b))) => {
                Some(Source::Ready(Handle::from_bytes(b.clone())))
            }
            other => other.clone(),
        };
        let games = (0..count)
            .map(|i| {
                let mut game = template.games[i % template.games.len()].clone();
                game.id = 3_000_000_000 + i as u32;
                game.name = format!("{} · {:04}", game.name, i + 1);
                game.art = Art {
                    cover: unique(&game.art.cover),
                    head: unique(&game.art.head),
                    hero: unique(&game.art.hero),
                };
                game
            })
            .collect();
        Self {
            games,
            ..Self::empty()
        }
    }
    pub fn empty() -> Self {
        Self {
            filter: Filter::All,
            hidden: Default::default(),
            sort: Sort::Recent,
            org: Organization::default(),
            games: vec![],
        }
    }
    pub fn refresh(&mut self, mut games: Vec<Game>) {
        // Steam can publish LastPlayed only on exit. A scan during the game
        // must not erase a newer, confirmed launch from this session.
        let played: std::collections::BTreeMap<_, _> = self
            .games
            .iter()
            .filter(|g| g.installed && g.played > 0)
            .map(|g| (g.id, g.played))
            .collect();
        for game in games.iter_mut().filter(|g| g.installed) {
            if let Some(&when) = played.get(&game.id) {
                game.played = game.played.max(when);
            }
        }
        self.games = games;
    }
    pub fn record_launch(&mut self, id: u32) {
        if let Some(i) = self.games.iter().position(|g| g.id == id)
            && self.matches(i, Filter::Installed)
            && let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        {
            self.games[i].played = self.games[i].played.max(now.as_secs());
        }
    }
    pub fn recent(&self, local: bool) -> Option<usize> {
        (0..self.games.len())
            .filter(|&i| {
                (!local || self.games[i].installed && self.games[i].played > 0)
                    && self.matches(i, Filter::All)
            })
            .min_by_key(|&i| std::cmp::Reverse(self.games[i].played))
    }
    pub fn starred(&self, i: usize) -> bool {
        self.org.favorites.contains(&self.games[i].id)
    }
    pub fn owner(&self, i: usize) -> Option<usize> {
        if !self.games[i].access.is_empty() {
            return None;
        }
        if let Filter::Account(a) = self.filter
            && self.games[i].profiles.contains(&a)
        {
            Some(a)
        } else {
            self.games[i].default
        }
    }
    pub fn visible_access(
        &self,
        i: usize,
    ) -> impl Iterator<Item = (usize, crate::licenses::Access)> + '_ {
        self.access_for(i, self.filter == Filter::Hidden)
    }
    fn access_for(
        &self,
        i: usize,
        hidden: bool,
    ) -> impl Iterator<Item = (usize, crate::licenses::Access)> + '_ {
        self.games[i]
            .access
            .iter()
            .copied()
            .filter(move |(p, v)| !self.hidden.contains(p) && v.hidden == hidden)
    }
    pub fn visible(&self, i: usize) -> bool {
        self.matches(i, self.filter)
    }
    fn matches(&self, i: usize, f: Filter) -> bool {
        let g = &self.games[i];
        if f != Filter::Hidden && !g.access.is_empty() && self.access_for(i, false).next().is_none()
        {
            return false;
        }
        match f {
            Filter::Hidden => self.access_for(i, true).next().is_some(),
            Filter::All => true,
            Filter::Installed => g.installed,
            Filter::Missing => !g.installed,
            Filter::Starred => self.starred(i),
            Filter::Account(a) => {
                !self.hidden.contains(&a)
                    && (g.profiles.contains(&a)
                        || self
                            .access_for(i, false)
                            .any(|(p, access)| p == a && (access.own || access.family > 0)))
            }
            Filter::Family => self.access_for(i, false).any(|(_, v)| v.family > 0),
            Filter::Personal => self.access_for(i, false).any(|(_, v)| v.own),
            Filter::Games => g.kind == 1,
            Filter::Software => g.kind == 2,
            Filter::Demos => g.kind == 8,
            Filter::Collection(c) => self
                .org
                .collections
                .get(c)
                .is_some_and(|group| group.games.contains(&g.id)),
        }
    }
    // The status bar describes all visible installations, independent of the current search.
    pub fn installations(&self) -> (usize, Option<u64>) {
        let mut count = 0;
        let mut total = Some(0_u64);
        for (i, game) in self.games.iter().enumerate() {
            if self.matches(i, Filter::Installed) {
                count += 1;
                total = total
                    .zip(game.installed_bytes)
                    .and_then(|(a, b)| a.checked_add(b));
            }
        }
        (count, total.filter(|_| count > 0))
    }
    pub fn count(&self, f: Filter) -> usize {
        (0..self.games.len())
            .filter(|&i| self.matches(i, f))
            .count()
    }
    pub fn ids(&self, query: &str) -> Vec<usize> {
        self.ids_for(self.filter, query)
    }
    pub fn ids_for(&self, filter: Filter, query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        let app_id = q.parse::<u32>().ok();
        let mut ids: Vec<_> = (0..self.games.len())
            .filter(|&i| {
                self.matches(i, filter)
                    && (q.is_empty()
                        || Some(self.games[i].id) == app_id
                        || self.games[i].name.to_lowercase().contains(&q))
            })
            .collect();
        match self.sort {
            // UI panels and account selectors hold stable game indices.
            // Reorder only the projection displayed in the grid and list.
            Sort::Recent => ids.sort_by_key(|&i| std::cmp::Reverse(self.games[i].played)),
            Sort::Name => ids.sort_by_key(|&i| self.games[i].name.to_lowercase()),
            Sort::Hours => {
                ids.sort_by_key(|&i| (std::cmp::Reverse(self.games[i].hours), self.games[i].id))
            }
        }
        ids
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recent_sort_keeps_game_indices_and_ignores_stale_snapshot() {
        let mut db = Library::default();
        assert_eq!(db.recent(true), None);
        let older = db.games.clone();
        let first = db.games[0].id;
        db.games[1].played = 200;
        assert_eq!(db.ids("")[0], 1);
        assert_eq!(db.recent(true), Some(1));
        assert_eq!(db.games[0].id, first);
        db.refresh(older);
        assert_eq!(db.ids("")[0], 1);
        db.sort = Sort::Name;
        let names = db.ids("");
        db.games[0].played = 300;
        assert_eq!(db.ids(""), names);
        assert_eq!(db.recent(true), Some(0));
        db.games[0].access = vec![(0, Default::default())];
        db.hidden.insert(0);
        assert_eq!(db.recent(true), Some(1));
        db.games[1].installed = false;
        assert_eq!(db.recent(true), None);
    }

    #[test]
    fn organization_survives_temporary_loss_and_reordering() {
        let mut db = Library::default();
        let mut games = db.games.clone();
        let original: Vec<_> = [Filter::Starred, Filter::Collection(0)]
            .map(|f| {
                db.filter = f;
                db.ids("")
                    .into_iter()
                    .map(|i| db.games[i].id)
                    .collect::<Vec<_>>()
            })
            .into_iter()
            .collect();
        db.refresh(vec![]);
        assert!(db.ids("").is_empty());
        games.reverse();
        db.refresh(games);
        for (f, mut expected) in [Filter::Starred, Filter::Collection(0)]
            .into_iter()
            .zip(original)
        {
            db.filter = f;
            expected.reverse();
            assert_eq!(
                db.ids("")
                    .into_iter()
                    .map(|i| db.games[i].id)
                    .collect::<Vec<_>>(),
                expected
            );
        }
    }
    #[test]
    fn benchmark_sizes_use_unique_ids_without_real_profiles() {
        for count in [300, 1000] {
            let db = Library::sample(count);
            let unique: std::collections::BTreeSet<_> = db.games.iter().map(|g| g.id).collect();
            assert_eq!(unique.len(), count);
            assert_eq!(db.count(Filter::All), count);
            assert!(
                db.games
                    .iter()
                    .all(|g| g.paths.is_empty() && g.access.is_empty())
            );
            assert!(!db.ids("ridgeway").is_empty());
        }
    }
    #[test]
    fn search_and_profiles() {
        let mut db = Library::default();
        assert_eq!(db.ids("  fIReLAnE "), [1]);
        db.filter = Filter::Account(1);
        assert!(db.ids("drift").is_empty());
        assert_eq!(db.ids("northfall"), [0]);
        assert_eq!(db.owner(0), Some(1));
        db.filter = Filter::All;
        assert_eq!(db.owner(0), Some(0));
    }
    #[test]
    fn distinct_and_valid() {
        use std::collections::HashSet;
        let games = demo();
        assert_eq!(games.len(), 24);
        assert_eq!(games.iter().map(|g| g.id).collect::<HashSet<_>>().len(), 24);
        for g in &games {
            assert!(g.profiles.contains(&g.default.unwrap()));
            assert!(g.profiles.iter().all(|i| *i < ACCOUNTS.len()));
        }
    }
    #[test]
    fn slices_and_order() {
        let mut db = Library::default();
        assert_eq!(db.count(Filter::Installed), 13);
        assert_eq!(db.count(Filter::Starred), 6);
        assert_eq!(db.count(Filter::Collection(1)), 6);
        db.sort = Sort::Hours;
        assert_eq!(db.ids("")[0], 22);
        db.filter = Filter::Missing;
        assert_eq!(db.ids("").len(), 11);
    }

    #[test]
    fn distribution_uses_independent_demo_data_and_original_images() {
        let catalog = demo();
        assert_eq!(catalog.len(), 24);
        for (i, g) in catalog.iter().enumerate() {
            assert_eq!(g.id, 3_100_000_001 + i as u32);
            for (art, expected) in [
                (&g.art.cover, (300, 450)),
                (&g.art.head, (320, 150)),
                (&g.art.hero, (1050, 339)),
            ] {
                let Some(Source::Ready(Handle::Bytes(_, b))) = art else {
                    panic!("missing demo art")
                };
                let reader = image::ImageReader::new(std::io::Cursor::new(b.as_ref()))
                    .with_guessed_format()
                    .unwrap();
                assert_eq!(reader.into_dimensions().unwrap(), expected);
            }
        }
        let mut d = crate::downloads::Downloads::default();
        d.demo();
        assert!(
            d.items
                .iter()
                .all(|t| catalog.iter().any(|g| g.id == t.id && !g.installed))
        );
    }
}
