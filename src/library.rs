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
    pub external: bool,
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
            external: false,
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
                game.size = if game.external {
                    crate::tr!("Сторонняя игра", "Non-Steam game").into()
                } else {
                    crate::steam::disk_size(game.installed_bytes.unwrap_or_default())
                };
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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
    External,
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
impl Filter {
    fn group(self) -> u8 {
        match self {
            Self::Missing | Self::Installed => 1,
            Self::Personal | Self::Family | Self::Hidden => 2,
            Self::Games | Self::Software | Self::Demos | Self::External => 3,
            Self::Starred => 4,
            _ => 0,
        }
    }
}

pub struct Library {
    // Session-only. Each section remembers its own independent choices.
    refinements: std::collections::BTreeMap<Filter, Vec<Filter>>,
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
            pinned: Default::default(),
            external: Default::default(),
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
            refinements: Default::default(),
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
    pub fn pinned(&self, i: usize) -> bool {
        self.org.pinned.contains(&self.games[i].id)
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
        self.access_for(i, self.showing_hidden())
            .filter(move |(p, _)| !matches!(self.filter, Filter::Account(a) if *p != a))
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
    pub fn conditions(&self) -> &[Filter] {
        self.refinements
            .get(&self.filter)
            .map_or(&[], Vec::as_slice)
    }
    pub fn showing_hidden(&self) -> bool {
        self.filter == Filter::Hidden || self.conditions().contains(&Filter::Hidden)
    }
    fn with_choice(&self, f: Filter, toggle: bool) -> Vec<Filter> {
        if f == Filter::All {
            return Vec::new();
        }
        let mut next = self.conditions().to_vec();
        if f.group() == 0 || f.group() == self.filter.group() {
            return next;
        }
        let active = next.contains(&f);
        next.retain(|v| v.group() != f.group());
        if !active || !toggle {
            next.push(f);
        }
        next
    }
    pub(crate) fn forget_external_filter(&mut self) {
        if self.filter == Filter::External {
            self.filter = Filter::All;
        }
        self.refinements.retain(|section, choices| {
            choices.retain(|choice| *choice != Filter::External);
            *section != Filter::External && !choices.is_empty()
        });
    }
    pub fn refine(&mut self, f: Filter) {
        let next = self.with_choice(f, true);
        if next.is_empty() {
            self.refinements.remove(&self.filter);
        } else {
            self.refinements.insert(self.filter, next);
        }
    }
    pub fn choice_count(&self, f: Filter) -> usize {
        let choices = self.with_choice(f, false);
        (0..self.games.len())
            .filter(|&i| self.matches_with(i, self.filter, &choices))
            .count()
    }
    pub fn remap_sections(&mut self, remap: impl Fn(Filter) -> Option<Filter>) {
        self.refinements = std::mem::take(&mut self.refinements)
            .into_iter()
            .filter_map(|(key, value)| Some((remap(key)?, value)))
            .collect();
        self.filter = remap(self.filter).unwrap_or(Filter::All);
    }
    pub fn visible(&self, i: usize) -> bool {
        self.matches_with(i, self.filter, self.conditions())
    }
    fn matches(&self, i: usize, f: Filter) -> bool {
        self.matches_with(i, f, &[])
    }
    fn matches_with(&self, i: usize, section: Filter, choices: &[Filter]) -> bool {
        let g = &self.games[i];
        let hidden = section == Filter::Hidden || choices.contains(&Filter::Hidden);
        let account = if let Filter::Account(a) = section {
            Some(a)
        } else {
            None
        };
        let license = |mode: Filter| {
            self.access_for(i, hidden).any(|(p, access)| {
                account.is_none_or(|a| a == p)
                    && match mode {
                        Filter::Family => access.family > 0,
                        Filter::Personal => access.own,
                        _ => access.own || access.family > 0,
                    }
            })
        };
        if (hidden || !g.access.is_empty()) && !license(Filter::All) {
            return false;
        }
        let matches = |f: Filter| match f {
            Filter::Account(a) => {
                !self.hidden.contains(&a) && (!g.access.is_empty() || g.profiles.contains(&a))
            }
            Filter::Hidden | Filter::All => true,
            Filter::Installed => g.installed,
            Filter::Missing => !g.installed,
            Filter::Starred => self.starred(i),
            Filter::Family | Filter::Personal => license(f),
            Filter::Games => g.kind == 1,
            Filter::External => g.external,
            Filter::Software => g.kind == 2,
            Filter::Demos => g.kind == 8,
            Filter::Collection(c) => self
                .org
                .collections
                .get(c)
                .is_some_and(|group| group.games.contains(&g.id)),
        };
        matches(section) && choices.iter().copied().all(matches)
    }
    // Only Steam manifests include a reliable installed size. Local executables can share a directory.
    pub fn installations(&self) -> (usize, Option<u64>) {
        let mut count = 0;
        let mut total = Some(0_u64);
        for (i, game) in self.games.iter().enumerate() {
            if !game.external && self.matches(i, Filter::Installed) {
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
        self.find_ids(self.filter, self.conditions(), query)
    }
    pub fn ids_for(&self, filter: Filter, query: &str) -> Vec<usize> {
        self.find_ids(filter, &[], query)
    }
    pub fn result_count(&self, query: &str) -> usize {
        self.matching_ids(self.filter, self.conditions(), query)
            .count()
    }
    fn matching_ids<'a>(
        &'a self,
        filter: Filter,
        choices: &'a [Filter],
        query: &str,
    ) -> impl Iterator<Item = usize> + 'a {
        let q = query.trim().to_lowercase();
        let app_id = q.parse::<u32>().ok();
        (0..self.games.len()).filter(move |&i| {
            self.matches_with(i, filter, choices)
                && (q.is_empty()
                    || Some(self.games[i].id) == app_id
                    || self.games[i].name.to_lowercase().contains(&q))
        })
    }
    fn find_ids(&self, filter: Filter, choices: &[Filter], query: &str) -> Vec<usize> {
        let mut ids: Vec<_> = self.matching_ids(filter, choices, query).collect();
        match self.sort {
            // UI panels and account selectors hold stable game indices.
            // Reorder only the projection displayed in the grid and list.
            Sort::Recent => ids.sort_by_key(|&i| std::cmp::Reverse(self.games[i].played)),
            // Lowercase once per matching title instead of twice per comparison.
            Sort::Name => ids.sort_by_cached_key(|&i| self.games[i].name.to_lowercase()),
            Sort::Hours => {
                ids.sort_by_key(|&i| (std::cmp::Reverse(self.games[i].hours), self.games[i].id))
            }
        }
        // Stable partition of the current selection only. Search, visibility and
        // the chosen order still apply inside both groups.
        if !self.org.pinned.is_empty() {
            ids.sort_by_key(|&i| !self.pinned(i));
        }
        ids
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pins_order_visible_projection_without_duplicates_or_leaking_hidden_games() {
        let mut db = Library::default();
        let legacy = serde_json::to_string(&db.org).unwrap();
        assert!(!legacy.contains("pinned"));
        db.org = serde_json::from_str(&legacy).unwrap();
        let pin = db.games[3].id;
        db.org.pinned.insert(pin);
        let saved = serde_json::to_string(&db.org).unwrap();
        db.org = serde_json::from_str(&saved).unwrap();
        assert!(db.org.pinned.contains(&pin));
        assert!(db.org.portable().pinned.is_empty());
        for sort in [Sort::Name, Sort::Recent, Sort::Hours] {
            db.sort = sort;
            let ids = db.ids("");
            assert_eq!(ids[0], 3);
            assert_eq!(ids.iter().filter(|&&i| i == 3).count(), 1);
            assert_eq!(ids.len(), db.games.len());
        }
        db.games[3].access = vec![(
            1,
            crate::licenses::Access {
                own: true,
                ..Default::default()
            },
        )];
        assert!(db.ids_for(Filter::Account(0), "").iter().all(|&i| i != 3));
        db.hidden.insert(1);
        assert!(!db.ids("").contains(&3));
        assert!(db.ids(&pin.to_string()).is_empty());
    }

    #[test]
    fn name_sort_is_stable_and_counts_match_combined_search() {
        let mut db = Library::default();
        db.games.truncate(4);
        for (i, title) in ["Якорь", "ёж", "МАЯК", "маяк"].into_iter().enumerate() {
            db.games[i].name = title.to_owned();
            db.games[i].installed = i != 0;
        }
        db.sort = Sort::Name;
        assert_eq!(db.ids("Маяк"), [2, 3]);
        assert_eq!(db.ids("ёЖ"), [1]);
        db.filter = Filter::Installed;
        for term in ["", "я", "МАЯ", "Ёж", "3100000004", "3100000001", "нет"] {
            assert_eq!(db.result_count(term), db.ids(term).len());
        }
        assert_eq!(db.result_count("я"), 2);
    }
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

#[cfg(test)]
mod section_tests {
    use super::*;
    use crate::licenses::Access;

    #[test]
    fn license_must_belong_to_this_account_and_refinements_follow_the_section() {
        let mut db = Library::default();
        db.games.truncate(3);
        let own = Access {
            own: true,
            ..Default::default()
        };
        let family = Access {
            family: 1,
            ..Default::default()
        };
        for game in &mut db.games {
            game.profiles = &[];
            game.installed = true;
        }
        db.games[0].access = vec![(0, own), (1, family)];
        db.games[1].access = vec![(0, family), (1, own)];
        db.games[1].installed = false;
        db.games[2].access = vec![(0, family)];
        db.filter = Filter::Account(0);
        db.refine(Filter::Family);
        assert_eq!(db.ids(""), [1, 2]);
        db.refine(Filter::Missing);
        assert_eq!(db.ids(""), [1]);
        assert_eq!(db.count(Filter::Account(0)), 3);
        db.filter = Filter::Account(1);
        assert_eq!(db.ids(""), [0, 1]);
        db.refine(Filter::Family);
        assert_eq!(db.ids(""), [0]);
        db.filter = Filter::Account(0);
        assert_eq!(db.ids(""), [1]);
        db.refine(Filter::All);
        assert_eq!(db.ids(""), [0, 1, 2]);
        db.filter = Filter::Collection(0);
        db.refine(Filter::Starred);
        assert_eq!(db.ids(""), [2]);
        db.filter = Filter::Installed;
        db.refine(Filter::Family);
        assert_eq!(db.ids(""), [0, 2]);
        db.filter = Filter::All;
        assert_eq!(db.ids("").len(), 3);
    }
    #[test]
    fn hidden_licenses_do_not_leak_between_accounts_or_enable_play() {
        let mut db = Library::default();
        db.games.truncate(1);
        db.games[0].profiles = &[];
        db.games[0].access = vec![
            (
                0,
                Access {
                    family: 1,
                    hidden: true,
                    ..Default::default()
                },
            ),
            (
                1,
                Access {
                    own: true,
                    ..Default::default()
                },
            ),
        ];
        db.filter = Filter::Account(0);
        assert!(db.ids("").is_empty());
        db.refine(Filter::Hidden);
        assert_eq!(db.ids(""), [0]);
        assert!(db.showing_hidden());
        db.filter = Filter::Account(1);
        db.refine(Filter::Hidden);
        assert!(db.ids("").is_empty());
        db.filter = Filter::Account(0);
        db.hidden.insert(0);
        assert!(db.ids("").is_empty());
    }
}
