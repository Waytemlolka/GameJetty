use super::*;
use crate::library::Library;

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "gamejetty-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn put(&self, file: &str, data: &str) {
        let path = self.0.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }
    fn install(&self, lib: &str, id: u32, state: u32) {
        self.put(&format!("{lib}/steamapps/appmanifest_{id}.acf"), &format!(r#""AppState" {{ "appid" "{id}" "name" "Игра {id}" "StateFlags" "{state}" "installdir" "app{id}" "LastOwner" "123" "SizeOnDisk" "300000000" }}"#));
        fs::create_dir_all(self.0.join(format!("{lib}/steamapps/common/app{id}"))).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
#[test]
fn two_libraries_duplicate_app_and_unknown_owner() {
    let f = Fixture::new();
    let extra =
        f.0.join("Другой диск")
            .display()
            .to_string()
            .replace('\\', "\\\\");
    f.put(
        "steamapps/libraryfolders.vdf",
        &format!(r#""libraryfolders" {{ "1" {{ "path" "{extra}" }} "2" "{extra}" }}"#),
    );
    f.put("config/loginusers.vdf",r#""users" { "76561198000000001" { "PersonaName" "Тест" "AccountName" "never-display" } "76561198000000002" {"PersonaName" "Тест"} }"#);
    f.install(".", 42, 4);
    f.install("Другой диск", 42, 4);
    f.install("Другой диск", 55, 6);
    f.install(".", 228980, 4);
    f.install(".", 66, 32);
    let res = scan(Some(f.0.clone()));
    assert_eq!(res.info.folders.len(), 2);
    assert_eq!(res.info.profiles.len(), 2);
    assert_eq!(res.info.profiles[0].name, "Тест");
    assert_ne!(res.info.profiles[0].id, res.info.profiles[1].id);
    assert_eq!(res.games.len(), 2);
    let mut db = Library::empty();
    db.refresh(res.games);
    assert_eq!(db.games[0].paths.len(), 2);
    assert_eq!(db.installations(), (2, Some(900_000_000)));
    assert_eq!(db.games[0].size, "600 МБ");
    db.games[0].installed_bytes = None;
    assert_eq!(db.installations(), (2, None));
    assert_eq!(db.owner(0), None);
    assert_eq!(db.ids("игра 55"), [1]);
    db.org.favorites.insert(db.games[1].id);
    db.org
        .collections
        .push(crate::organization::Collection::new(
            "Вечер",
            [db.games[1].id],
        ));
    db.refresh(scan(Some(f.0.clone())).games);
    assert_eq!(db.games.len(), 2);
    f.install(".", 10, 4);
    db.refresh(scan(Some(f.0.clone())).games);
    assert!(db.starred(2));
    assert_eq!(db.ids_for(crate::library::Filter::Collection(0), ""), [2]);
    assert_eq!(
        fs::read_to_string(f.0.join("steamapps/appmanifest_42.acf"))
            .unwrap()
            .matches("LastOwner")
            .count(),
        1
    );
}
#[test]
fn missing_steam_and_empty_library_are_distinct() {
    assert!(!scan(None).info.found);
    let f = Fixture::new();
    f.put("steamapps/libraryfolders.vdf", r#""libraryfolders" {}"#);
    let data = scan(Some(f.0.clone()));
    assert!(data.info.found && data.games.is_empty());
    assert_eq!(data.info.folders.len(), 1);
}
#[test]
fn history_distinguishes_empty_apps_from_read_errors_and_keeps_good_records() {
    let f = Fixture::new();
    let path = "userdata/111/config/localconfig.vdf";
    let history = || played(&f.0, steam_id(111).unwrap());
    assert!(history().incomplete);
    for bad in ["broken", r#""UserLocalConfigStore" {}"#] {
        f.put(path, bad);
        assert!(history().incomplete);
    }
    let write = |apps: &str| {
        f.put(path, &format!(
            r#""UserLocalConfigStore" {{ "Software" {{ "Valve" {{ "Steam" {{ "apps" {{ {apps} }} }} }} }} }}"#
        ));
    };
    write("");
    let empty = history();
    assert!(!empty.incomplete && empty.games.is_empty());
    write(r#""10" { "Playtime" "2" } "20" { "LastPlayed" "0" } "30" { "LastPlayed" "4" }"#);
    let complete = history();
    assert!(!complete.incomplete);
    assert_eq!(complete.games, BTreeSet::from([10, 30]));
    write(r#""10" { "Playtime" "broken" } "20" { "LastPlayed" "3" }"#);
    let partial = history();
    assert!(partial.incomplete);
    assert_eq!(partial.games, BTreeSet::from([20]));
}

#[test]
fn catalog_warning_allows_uninstall_but_read_failures_protect_the_previous_library() {
    use crate::licenses::{Access, Report};
    let f = Fixture::new();
    f.put(
        "config/loginusers.vdf",
        r#""users" { "76561198000000001" { "PersonaName" "Test" } }"#,
    );
    let snapshot = || {
        let mut state = scan(Some(f.0.clone()));
        // No appinfo cache. The license still supplies a valid AppID.
        add_licenses(&f.0, &mut state, |_| {
            let mut r = Report::default();
            r.games.insert(
                20,
                Access {
                    own: true,
                    ..Default::default()
                },
            );
            Some(r)
        });
        state
    };
    f.install(".", 10, 4);
    let previous = snapshot();
    fs::remove_file(f.0.join("steamapps/appmanifest_10.acf")).unwrap();
    f.install(".", 30, 4);
    let current = snapshot();
    assert_eq!(current.info.problems, 1);
    assert!(!current.is_incomplete_for(&previous.games));
    assert_eq!(
        current.games.iter().map(|g| g.id).collect::<Vec<_>>(),
        [30, 20]
    );
    f.put("steamapps/appmanifest_10.acf", "broken");
    let damaged = snapshot();
    assert!(damaged.is_incomplete_for(&previous.games));
    assert!(!damaged.is_incomplete_for(&current.games));
    assert!(scan(None).is_incomplete_for(&current.games));
}

#[test]
fn broken_metadata_and_stale_paths_are_skipped() {
    let f = Fixture::new();
    f.install(".", 10, 4);
    f.install(".", 11, 4);
    fs::remove_dir(f.0.join("steamapps/common/app11")).unwrap();
    f.put("steamapps/appmanifest_12.acf", "bad");
    f.put(
        "steamapps/appmanifest_13.acf",
        r#""AppState" {"appid" "13" "StateFlags" "4" "installdir" ".." }"#,
    );
    f.put(
        "steamapps/appmanifest_14.acf",
        r#""AppState" {"appid" "10" "StateFlags" "4" "installdir" "app10" }"#,
    );
    f.put("config/loginusers.vdf", "broken");
    let result = scan(Some(f.0.clone()));
    assert_eq!(result.games.len(), 1);
    assert!(result.info.profiles.is_empty());
    assert!(result.info.problems > 0);
    assert!(result.games[0].art.cover.is_none());
}
#[test]
#[ignore = "reads the current Windows Steam installation without logging identities"]
fn local_audit() {
    let a = discover();
    let b = discover();
    let embedded_bytes: usize = a
        .games
        .iter()
        .flat_map(|game| {
            [&game.art.cover, &game.art.head, &game.art.hero]
                .into_iter()
                .flatten()
        })
        .filter_map(|handle| match handle {
            Source::Ready(Handle::Bytes(_, bytes)) => Some(bytes.len()),
            _ => None,
        })
        .sum();
    println!("image_bytes_upper_bound={embedded_bytes}");
    println!("local_avatars={}", a.info.avatars.len());
    assert!(
        a.info
            .avatars
            .keys()
            .all(|id| a.info.profiles.iter().any(|p| p.id == *id))
    );
    assert_eq!(
        a.games
            .iter()
            .map(|g| g.id)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        a.games.len()
    );
    println!(
        "reports={} installed={} family={} missing={} shared={} unresolved={}",
        a.info.reports.len(),
        a.games.iter().filter(|g| g.installed).count(),
        a.games
            .iter()
            .filter(|g| g.access.iter().any(|(_, v)| v.family > 0))
            .count(),
        a.games.iter().filter(|g| !g.installed).count(),
        a.games.iter().filter(|g| g.access.len() > 1).count(),
        a.info.reports.values().map(|r| r.unresolved).sum::<usize>()
    );
    use crate::library::Filter;
    let mut db = Library::empty();
    db.refresh(a.games.clone());
    println!(
        "visible={} hidden={} family_visible={} installed_visible={} missing_visible={}",
        db.count(Filter::All),
        db.count(Filter::Hidden),
        db.count(Filter::Family),
        db.count(Filter::Installed),
        db.count(Filter::Missing)
    );
    for (index, profile) in a.info.profiles.iter().enumerate() {
        let Some(r) = a.info.reports.get(&profile.id) else {
            continue;
        };
        db.filter = Filter::Account(index);
        let visible_ids = db
            .ids("")
            .into_iter()
            .map(|idx| db.games[idx].id)
            .collect::<std::collections::BTreeSet<_>>();
        let expected = r
            .games
            .iter()
            .filter_map(|(&id, v)| (!v.hidden && (v.own || v.family > 0)).then_some(id))
            .collect::<std::collections::BTreeSet<_>>();
        assert!(visible_ids == expected);
        for mode in [Filter::Personal, Filter::Family] {
            db.refine(mode);
            let filtered = db
                .ids("")
                .into_iter()
                .map(|idx| db.games[idx].id)
                .collect::<std::collections::BTreeSet<_>>();
            let wanted = r
                .games
                .iter()
                .filter_map(|(&id, v)| {
                    (!v.hidden
                        && if mode == Filter::Personal {
                            v.own
                        } else {
                            v.family > 0
                        })
                    .then_some(id)
                })
                .collect::<std::collections::BTreeSet<_>>();
            assert!(filtered == wanted, "wrong licenses in section");
            db.refine(Filter::Missing);
            assert!(
                db.ids("")
                    .iter()
                    .all(|&idx| !db.games[idx].installed && wanted.contains(&db.games[idx].id))
            );
            db.refine(Filter::All);
        }
        assert!(visible_ids.is_disjoint(&r.local_only));
        assert_eq!(db.count(db.filter), visible_ids.len());
        if let Some(check) = a.info.checks.get(&profile.id) {
            println!(
                "GJCheck={} missing={} extra={} local_only={} waiting={}",
                check.total,
                check.missing,
                check.extra,
                r.local_only.len(),
                r.waiting
            )
        }
        println!(
            "visible_profile={} hidden_profile={}",
            visible_ids.len(),
            r.games.values().filter(|v| v.hidden).count()
        );
        println!(
            "profile={} own={} family={} both={}",
            r.games.len(),
            r.games.values().filter(|v| v.own).count(),
            r.games.values().filter(|v| v.family > 0).count(),
            r.games.values().filter(|v| v.family > 0 && v.own).count()
        )
    }
    let (mut inspected, mut rebuilt, mut unavailable) = (0, 0, 0);
    for game in &a.games {
        if let Some(Source::Deferred(request)) = &game.art.cover
            && matches!(request.as_ref(), crate::art::Request::Poster { .. })
        {
            inspected += 1;
            match crate::art::read(request) {
                Some(Handle::Rgba {
                    width: 300,
                    height: 450,
                    ..
                }) => rebuilt += 1,
                Some(_) => (),
                None => unavailable += 1,
            }
        }
    }
    println!("poster_candidates={inspected} rebuilt={rebuilt} unavailable={unavailable}");
    assert!(a.info.found);
    println!(
        "active profile recognized={}",
        a.info.profiles.iter().any(|p| Some(p.id) == a.info.active)
    );
    let ids = |data: &Snapshot| data.games.iter().map(|g| g.id).collect::<Vec<_>>();
    assert!(ids(&a) == ids(&b), "local library changed during audit");
    assert!(
        a.games
            .iter()
            .all(|g| g.default.is_none() && g.paths.iter().all(|path| path.is_dir()))
    );
    println!(
        "profiles={} folders={} titles={} covers={} issues={}",
        a.info.profiles.len(),
        a.info.folders.len(),
        a.games.len(),
        a.games.iter().filter(|g| g.art.cover.is_some()).count(),
        a.info.problems
    );
}

#[test]
fn invisible_profile_does_not_expose_login() {
    let f = Fixture::new();
    f.put("config/loginusers.vdf","\"users\" { \"76561198000009876\" { \"PersonaName\" \"\u{e0073}\" \"AccountName\" \"secret-login\" } }");
    let data = scan(Some(f.0.clone()));
    assert_eq!(data.info.profiles[0].name, "Профиль •9876");
}
#[test]
fn refresh_keeps_personal_choices_and_an_unavailable_scan_does_not_clear_data() {
    use crate::{App, Local, Msg, Panel};
    use std::sync::Arc;
    let f = Fixture::new();
    f.install(".", 123, 4);
    f.put(
        "config/loginusers.vdf",
        r#""users" { "76561198000000001" { "PersonaName" "Игрок" } }"#,
    );
    let mut app = App::with_library(Library::empty());
    app.local = Some(Local::default());
    let snapshot = || Msg::Scanned(Arc::new(scan(Some(f.0.clone()))));
    for action in [
        Msg::Scanned(Arc::new(scan(None))),
        snapshot(),
        Msg::Hide(76561198000000001),
        Msg::Star(123),
        Msg::Select(0),
        Msg::Escape,
        Msg::Layout(true),
        Msg::Layout(false),
        Msg::Show(Panel::Steam),
        snapshot(),
        Msg::Scanned(Arc::new(scan(None))),
    ] {
        let _ = app.update(action);
        let _ = app.view();
    }
    let local = app.local.as_ref().unwrap();
    assert!(local.stale);
    assert!(app.prefs.hidden.contains(&76561198000000001));
    assert_eq!(app.db.games.len(), 1);
    assert_eq!(app.db.owner(0), None);
    assert!(app.db.starred(0));
    fs::remove_file(f.0.join("steamapps/appmanifest_123.acf")).unwrap();
    let _ = app.update(snapshot());
    assert!(app.db.games.is_empty());
    assert!(!app.local.unwrap().stale);
}

#[test]
fn inactive_client_is_not_the_last_used_account() {
    assert_eq!(steam_id(0), None);
    assert_eq!(steam_id(39734273), Some(76561198000000001));
}
#[test]
fn profiles_merge_visibility_and_refresh() {
    use crate::{
        App, Local, Msg, Panel,
        library::Filter,
        licenses::{Access, Report},
    };
    use std::sync::Arc;
    let f = Fixture::new();
    let a = 76561198000000001;
    let b = a + 1;
    let c = b + 1;
    f.put("config/loginusers.vdf",&format!(r#""users" {{ "{a}" {{"PersonaName" "A"}} "{b}" {{"PersonaName" "B"}} "{c}" {{"PersonaName" "C"}} }}"#));
    f.install(".", 20, 4);
    let mut snapshot = scan(Some(f.0.clone()));
    add_licenses(&f.0, &mut snapshot, |profile| {
        let ids = if profile == a {
            vec![10, 20]
        } else if profile == b {
            vec![20, 30]
        } else {
            vec![30, 40]
        };
        Some(Report {
            games: ids
                .into_iter()
                .map(|id| {
                    (
                        id,
                        Access {
                            own: profile != b,
                            family: u32::from(profile == b),
                            hidden: false,
                        },
                    )
                })
                .collect(),
            ..Report::default()
        })
    });
    let mut app = App::with_library(Library::empty());
    app.local = Some(Local::default());
    let data = Arc::new(snapshot);
    let _ = app.update(Msg::Scanned(data.clone()));
    assert_eq!(app.db.count(Filter::All), 4);
    assert_eq!(app.db.count(Filter::Family), 2);
    assert_eq!(app.db.count(Filter::Missing), 3);
    let i = app.db.ids("10")[0];
    app.db.org.favorites.insert(app.db.games[i].id);
    app.db
        .org
        .collections
        .push(crate::organization::Collection::new(
            "test",
            [app.db.games[i].id],
        ));
    for msg in [
        Msg::Filter(Filter::Account(0)),
        Msg::Select(i),
        Msg::Hide(a),
        Msg::Scanned(data),
    ] {
        let _ = app.update(msg);
        let _ = app.view();
    }
    assert_eq!(app.panel, Panel::Closed);
    assert_eq!(app.db.filter, Filter::All);
    assert_eq!(app.db.count(Filter::All), 3);
    assert_eq!(app.db.count(Filter::Starred), 0);
    assert_eq!(app.db.count(Filter::Collection(0)), 0);
    assert_eq!(app.db.count(Filter::Installed), 1);
    assert!(app.db.ids("10").is_empty());
    let _ = app.update(Msg::Hide(b));
    assert_eq!(app.db.count(Filter::Installed), 0);
    assert_eq!(app.db.count(Filter::Family), 0);
    let _ = app.update(Msg::Hide(a));
    assert_eq!(app.db.count(Filter::Starred), 1);
    assert_eq!(app.db.count(Filter::Collection(0)), 1);
}

#[test]
fn png_with_steam_jpeg_filename_is_decodable() {
    let f = Fixture::new();
    let dir = f.0.join("appcache/librarycache/123");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("library_600x900.jpg");
    fs::write(&path, include_bytes!("../assets/icon.png")).unwrap();
    let Some(crate::art::Source::Deferred(source)) = artwork(&f.0, 123, false).cover else {
        panic!("keep only the file path until the cover is near the viewport")
    };
    let Some(Handle::Bytes(_, bytes)) = crate::art::read(&source) else {
        panic!("expected format-independent image")
    };
    assert!(image::load_from_memory(&bytes).is_ok());
    fs::write(&path, b"broken").unwrap();
    assert!(crate::art::read(&source).is_none());
    assert!(artwork(&f.0, 123, false).cover.is_none());
}

#[test]
fn steam_hidden_is_per_profile_and_does_not_remove_other_family_access() {
    use crate::{
        library::Filter,
        licenses::{Access, Report},
    };
    let f = Fixture::new();
    let a = steam_id(101).unwrap();
    let b = steam_id(202).unwrap();
    let path = "userdata/101/config/cloudstorage/cloud-storage-namespace-1.json";
    let data = serde_json::json!([
        ["user-collections.favorite",{"value":"ignored"}],
        ["user-collections.hidden",{"value":serde_json::json!({"id":"hidden","added":[10,20,30,30],"removed":[30]}).to_string()}]
    ]);
    f.put(path, &data.to_string());
    f.put(
        "config/loginusers.vdf",
        &format!(r#""users" {{ "{a}" {{"PersonaName" "A"}} "{b}" {{"PersonaName" "B"}} }}"#),
    );
    f.install(".", 10, 4);
    let snapshot = || {
        let mut state = scan(Some(f.0.clone()));
        add_licenses(&f.0, &mut state, |id| {
            let mut r = Report::default();
            for app in if id == a { vec![10, 20, 30] } else { vec![20] } {
                r.games.insert(
                    app,
                    Access {
                        own: id == a,
                        family: u32::from(id == b),
                        hidden: false,
                    },
                );
            }
            Some(r)
        });
        state
    };
    let mut db = Library::empty();
    db.refresh(snapshot().games);
    let idx = db.games.iter().position(|g| g.id == 10).unwrap();
    assert_eq!(db.installations(), (0, None));
    db.org.favorites.insert(db.games[idx].id);
    db.org
        .collections
        .push(crate::organization::Collection::new(
            "test",
            [db.games[idx].id],
        ));
    for filter in [Filter::Installed, Filter::Starred, Filter::Collection(0)] {
        assert_eq!(db.count(filter), 0)
    }
    assert_eq!(db.count(Filter::All), 2);
    assert_eq!(db.count(Filter::Account(0)), 1);
    assert_eq!(db.count(Filter::Family), 1);
    assert_eq!(db.count(Filter::Personal), 1);
    assert!(db.ids("10").is_empty());
    let shared = db.ids("20")[0];
    assert_eq!(db.visible_access(shared).next().unwrap().0, 1);
    db.filter = Filter::Hidden;
    assert_eq!(db.ids("").len(), 2);
    assert_eq!(db.visible_access(shared).next().unwrap().0, 0);
    assert_eq!(db.count(Filter::Account(1)), 1);
    db.hidden.insert(0);
    assert_eq!(db.count(Filter::Hidden), 0);
    assert_eq!(db.count(Filter::All), 1);
    db.hidden.clear();
    db.filter = Filter::All;
    f.put(path, "[]");
    db.refresh(snapshot().games);
    assert_eq!(db.count(Filter::All), 3);
    assert_eq!(db.count(Filter::Starred), 1);
    assert_eq!(db.count(Filter::Collection(0)), 1);
    f.put(path, "broken");
    assert!(snapshot().info.problems > 0);
}

#[test]
fn check_compares_ids_and_never_grants_rights() {
    use crate::licenses::{Access, Report};
    let f = Fixture::new();
    let path = "userdata/111/config/cloudstorage/cloud-storage-namespace-1.json";
    let profile = steam_id(111).unwrap();
    assert!(collections(&f.0, profile).unwrap().check.is_none());
    let record =
        serde_json::json!({"id":"uc-test","name":" GJCheck ","added":[10,20,20,30],"removed":[30]})
            .to_string();
    let mut data = serde_json::json!([
        ["user-collections.uc-test",{"value":record}],
        ["user-collections.hidden",{"value":serde_json::json!({"id":"hidden","added":[40]}).to_string()}]
    ]);
    f.put(path, &data.to_string());
    let ids = collections(&f.0, profile).unwrap().check.unwrap();
    let mut report = Report::default();
    for app in [10, 40] {
        report.games.insert(
            app,
            Access {
                own: true,
                hidden: app == 40,
                ..Default::default()
            },
        );
    }
    report.local_only.insert(50);
    let diff = compare(&ids, &report);
    assert_eq!((diff.total, diff.extra, diff.missing), (2, 1, 1));
    report.local_only = BTreeSet::from([20]);
    let exact = compare(&ids, &report);
    assert_eq!((exact.extra, exact.missing), (0, 0));
    assert!(!report.games.contains_key(&20));
    data.as_array_mut()
        .unwrap()
        .push(serde_json::json!(["user-collections.uc-duplicate",{"value":record}]));
    f.put(path, &data.to_string());
    let lists = collections(&f.0, profile).unwrap();
    assert!(lists.check.is_none());
    assert!(lists.hidden.contains(&40));
}

#[test]
fn active_download_is_not_a_broken_library() {
    let f = Fixture::new();
    f.install(".", 40, 4);
    let initial = scan(Some(f.0.clone())).info.problems;
    f.install(".", 41, 1026);
    f.install(".", 42, 2);
    let snapshot = scan(Some(f.0.clone()));
    assert_eq!(snapshot.info.problems, initial);
    assert_eq!(snapshot.games.len(), 1);
    f.put(
        "steamapps/appmanifest_41.acf",
        r#""AppState" { "appid" "88" "StateFlags" "1026" }"#,
    );
    assert_eq!(scan(Some(f.0.clone())).info.problems, initial + 1);
}

#[test]
fn organize_restart_and_manage_on_two_layouts() {
    use crate::{App, Filter, Msg, Panel};
    let f = Fixture::new();
    for id in [42, 55, 77] {
        f.install(".", id, 4);
    }
    let file = f.0.join("app/settings.json");
    let start = || {
        let mut a = App::local_at(Some(file.clone()));
        a.db.refresh(scan(Some(f.0.clone())).games);
        a
    };
    let mut a = start();
    assert!(a.db.org.collections.is_empty());
    assert!(!a.library_error && !a.save_error);
    for msg in [
        Msg::Fold(0),
        Msg::Toggle(2),
        Msg::Sidebar(false),
        Msg::Layout(true),
        Msg::Star(42),
        Msg::Show(Panel::New(None)),
        Msg::Draft("  Друзья  ".into()),
        Msg::Create(None),
        Msg::Show(Panel::Members(0)),
        Msg::Draft("Игра 5".into()),
        Msg::Assign(55, 0),
        Msg::Assign(42, 0),
        Msg::Show(Panel::Closed),
        Msg::Show(Panel::EditCollection(0)),
        Msg::Draft("Выходные".into()),
        Msg::RenameCollection(0),
    ] {
        let _ = a.update(msg);
        let _ = a.view();
    }
    assert_eq!(a.db.filter, Filter::Collection(0));
    assert_eq!(a.db.count(Filter::Collection(0)), 2);
    drop(a);
    let mut a = start();
    assert!(a.prefs.list && !a.prefs.sidebar && !a.prefs.enabled[2] && a.prefs.folded[0]);
    assert_eq!(a.db.org.collections[0].name, "Выходные");
    assert_eq!(a.db.ids_for(Filter::Starred, "42").len(), 1);
    assert_eq!(a.db.count(Filter::Collection(0)), 2);
    let text = fs::read_to_string(file.with_file_name("library.json")).unwrap();
    assert!(!text.contains("Игра") && !text.contains("steamapps"));
    a.db.refresh(vec![]);
    let _ = a.update(Msg::Star(999));
    let _ = a.update(Msg::Assign(999, 0));
    assert_eq!(a.db.org.favorites.len(), 1);
    assert_eq!(a.db.org.collections[0].games.len(), 2);
    a.db.refresh(scan(Some(f.0.clone())).games);
    for msg in [
        Msg::Resize(iced::Size::new(820., 560.)),
        Msg::Show(Panel::Navigation),
        Msg::Filter(Filter::Collection(0)),
        Msg::Show(Panel::EditCollection(0)),
        Msg::Show(Panel::DeleteCollection(0)),
        Msg::Escape,
        Msg::RemoveCollection(0),
        Msg::Sidebar(true),
        Msg::Toggle(2),
        Msg::Fold(0),
        Msg::Layout(false),
    ] {
        let _ = a.update(msg);
        let _ = a.view();
    }
    assert_eq!(a.db.org.collections.len(), 1, "cancelled removal");
    let _ = a.update(Msg::Show(Panel::DeleteCollection(0)));
    let _ = a.update(Msg::RemoveCollection(0));
    assert_eq!(a.db.filter, Filter::All);
    let a = start();
    assert!(!a.prefs.list && a.prefs.sidebar && a.prefs.enabled[2] && !a.prefs.folded[0]);
    assert!(a.db.org.collections.is_empty());
    assert_eq!(a.db.count(Filter::Starred), 1);
    assert_eq!(a.db.count(Filter::Installed), 3);
}
#[test]
fn unreadable_organization_is_preserved_and_does_not_disable_preferences() {
    use crate::{App, Msg};
    let f = Fixture::new();
    f.install(".", 53, 4);
    let file = f.0.join("settings.json");
    for malformed in [
        r#"{"favorites":[53],"collections":[],"v2":true}"#,
        r#"{"favorites":[53],"collections":[{"name":" ","games":[]}]}"#,
        "{broken",
    ] {
        f.put("library.json", malformed);
        let mut app = App::local_at(Some(file.clone()));
        app.db.refresh(scan(Some(f.0.clone())).games);
        assert!(app.library_error);
        let _ = app.update(Msg::Star(53));
        let _ = app.update(Msg::Layout(true));
        assert!(app.library_error && !app.save_error);
        assert_eq!(
            fs::read_to_string(f.0.join("library.json")).unwrap(),
            malformed
        );
        assert!(crate::settings::Settings::load(&file).unwrap().list);
    }
}

#[test]
fn unavailable_profile_keeps_a_private_archive_without_launch_permissions() {
    use crate::{
        App, Msg, Panel,
        licenses::{Access, Report},
    };
    let f = Fixture::new();
    let id = 76_561_198_000_000_001;
    let dir = f.0.join("GameJetty");
    fs::create_dir(&dir).unwrap();
    let report = Report {
        games: [
            (
                42,
                Access {
                    own: true,
                    ..Default::default()
                },
            ),
            (
                99,
                Access {
                    family: 1,
                    ..Default::default()
                },
            ),
        ]
        .into(),
        ..Default::default()
    };
    crate::storage::save(&dir.join(crate::storage::report_name(id)), &report).unwrap();
    fs::write(dir.join(crate::storage::report_name(id + 1)), b"{").unwrap();
    let snap = discover_at(None, Some(&dir));
    assert_eq!(snap.info.archives[&id].games.len(), 2);
    assert!(snap.info.damaged.contains(&(id + 1)));
    assert!(snap.games.is_empty() && snap.info.profiles.is_empty());
    let mut app = App::local_at(Some(dir.join("settings.json")));
    let _ = app.update(Msg::Scanned(std::sync::Arc::new(snap)));
    assert!(app.archive(id).is_some());
    let _ = app.update(Msg::Show(Panel::Archive(id, 0)));
    assert!(app.launch_users(0).is_empty());
    app.prefs.hidden.insert(id);
    assert!(app.archive(id).is_none());
    f.put(
        "config/loginusers.vdf",
        &format!(r#""users" {{ "{id}" {{ "PersonaName" "Тест" }} }}"#),
    );
    f.install(".", 42, 4);
    let snap = discover_at(Some(f.0.clone()), Some(&dir));
    assert_eq!(snap.info.reports[&id].games.len(), 2);
    assert!(!snap.info.archives.contains_key(&id));
    assert!(snap.games.iter().any(|g| g.id == 99 && !g.installed));
}
#[test]
fn local_mode_drops_all_steam_commands_and_redacts_messages() {
    use crate::{App, Local, Msg, Panel};
    let mut app = App {
        local: Some(Local::default()),
        ..App::default()
    };
    let id = 76_561_198_000_000_001;
    let _ = app.update(Msg::LocalOnly(true));
    for action in [
        Msg::Import(id),
        Msg::SwitchAccount(id),
        Msg::Play(42, id),
        Msg::Install(99, id),
        Msg::Uninstall(42),
        Msg::OpenDownloads,
    ] {
        let _ = app.update(action);
        assert!(app.launch.is_none());
        assert!(!app.local.as_ref().unwrap().importing);
        assert_eq!(app.panel, Panel::SteamOptions);
        assert!(app.local_only());
    }
    assert_eq!(app.tray_after(Some(id)).units(), 0);
    app.inspect();
    let _ = app.update(Msg::SwitchAccount(id));
    assert_eq!(app.panel, Panel::Privacy);
    assert!(app.launch.is_none());
    for msg in [
        Msg::Draft("private name".into()),
        Msg::Search("private search".into()),
        Msg::Import(id),
    ] {
        let text = format!("{msg:?}");
        assert!(!text.contains("private") && !text.contains(&id.to_string()));
    }
}
#[test]
fn erasure_needs_matching_confirmation_and_idle_local_library() {
    use crate::{App, Msg, Panel, storage::Scope};
    let f = Fixture::new();
    let file = f.0.join("GameJetty/settings.json");
    crate::settings::Settings::default().save(&file).unwrap();
    let mut app = App::local_at(Some(file.clone()));
    let id = 76_561_198_000_000_001;
    app.prefs.hidden.insert(id);
    let _ = app.update(Msg::Show(Panel::Privacy));
    assert!(!app.may_erase(Scope::All));
    app.panel = Panel::Erase(Scope::Profile(id));
    assert!(!app.may_erase(Scope::All));
    assert!(!app.may_erase(Scope::Profile(id + 1)));
    assert!(app.may_erase(Scope::Profile(id)));
    app.local.as_mut().unwrap().importing = true;
    assert!(!app.may_erase(Scope::Profile(id)));
    app.local.as_mut().unwrap().importing = false;
    app.local.as_mut().unwrap().scanning = true;
    let _ = app.update(Msg::Erase(Scope::Profile(id)));
    assert!(app.prefs.hidden.contains(&id));
    assert!(file.is_file());
    app.local.as_mut().unwrap().scanning = false;
    app.inspect();
    assert!(!app.may_erase(Scope::Profile(id)));
    assert!(app.local_only() && app.file.is_none() && app.library_file.is_none());
}

#[test]
fn damaged_settings_fail_closed_before_discovery_or_dispatch() {
    use crate::{App, Msg};
    let f = Fixture::new();
    let library = r#"{"favorites":[570],"collections":[{"name":"Private group","games":[570]}]}"#;
    f.put("GameJetty/library.json", library);
    for invalid in [r#"{"hidden":["bad"]}"#, r#"{"new_format":true}"#, "{"] {
        f.put("GameJetty/settings.json", invalid);
        let file = f.0.join("GameJetty/settings.json");
        let mut app = App::local_at(Some(file.clone()));
        let _ = app.update(Msg::LocalOnly(false));
        assert!(app.save_error && app.local_only());
        assert_eq!(app.update(Msg::Refresh).units(), 0);
        assert!(app.db.games.is_empty());
        assert!(app.db.org.favorites.is_empty() && app.db.org.collections.is_empty());
        assert!(app.library_file.is_none());
        assert!(!app.can_manage_external());
        assert_eq!(fs::read_to_string(&file).unwrap(), invalid);
        assert_eq!(
            fs::read_to_string(file.with_file_name("library.json")).unwrap(),
            library
        );
    }
}

#[test]
fn only_local_paths_are_accepted() {
    for blocked in [
        r"\\example.invalid\games",
        r"\\?\UNC\example.invalid\games",
        r"C:\Games\..\other",
        r"C:Steam",
        r"relative\game",
    ] {
        assert!(!local_path(Path::new(blocked)));
    }
    assert!(local_path(&std::env::temp_dir()));
}

#[test]
fn forgetting_refreshes_visible_list_without_revoking_other_family_copies() {
    use crate::{
        App, Filter, Panel,
        licenses::{Access, Report},
    };
    let f = Fixture::new();
    let a = steam_id(101).unwrap();
    let b = steam_id(202).unwrap();
    f.put(
        "config/loginusers.vdf",
        &format!(r#""users" {{ "{a}" {{"PersonaName" "A"}} "{b}" {{"PersonaName" "B"}} }}"#),
    );
    f.install(".", 10, 4);
    let mut snap = scan(Some(f.0.clone()));
    add_licenses(&f.0, &mut snap, |id| {
        let mut r = Report::default();
        for app in if id == a { vec![10, 20, 30] } else { vec![20] } {
            r.games.insert(
                app,
                Access {
                    own: id == a,
                    family: u32::from(id == b),
                    hidden: false,
                },
            );
        }
        Some(r)
    });
    let mut app = App::local_at(Some(f.0.join("settings.json")));
    app.db.refresh(snap.games);
    app.local.as_mut().unwrap().info = snap.info;
    app.panel = Panel::Privacy;
    app.db.filter = Filter::Account(0);
    app.prefs.preferred.insert(20, a);
    app.db.org.favorites.insert(30);
    app.clear_profile(a);
    assert_eq!(app.db.filter, Filter::All);
    assert!(app.db.org.favorites.contains(&30));
    assert!(app.db.games.iter().all(|g| g.id != 30));
    assert!(!app.saved_users().contains(&a));
    let game = app.db.games.iter().position(|g| g.id == 20).unwrap();
    assert_eq!(app.selected_user(game), Some(b));
    let installed = app.db.games.iter().position(|g| g.id == 10).unwrap();
    assert!(app.db.games[installed].installed);
    assert!(app.launch_users(installed).is_empty());
}

#[test]
fn legacy_steam_strip_is_replaced_only_when_needed() {
    use crate::art::{Source, read};
    use image::{ImageBuffer, ImageFormat, Rgb};
    let f = Fixture::new();
    let dir = f.0.join("appcache/librarycache/123");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("library_600x900.jpg");
    let poster = || {
        let Some(Source::Deferred(key)) = artwork(&f.0, 123, false).cover else {
            panic!("posters are composed lazily");
        };
        read(&key).unwrap()
    };
    let strip = ImageBuffer::from_fn(600, 900, |x, y| {
        if (132..414).contains(&y) && (x + y) % 2 == 1 {
            Rgb([255u8, 230, 60])
        } else {
            Rgb([10, 14, 20])
        }
    });
    strip.save_with_format(&file, ImageFormat::Png).unwrap();
    let before = fs::read(&file).unwrap();
    let hero = dir.join("library_hero.jpg");
    let wide = ImageBuffer::from_fn(960, 540, |x, _y| {
        if (300..660).contains(&x) {
            Rgb([240u8, 50, 10])
        } else {
            Rgb([10, 20, 225])
        }
    });
    wide.save(&hero).unwrap();
    let Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = poster()
    else {
        panic!("blurred strips should be replaced")
    };
    assert_eq!((width, height), (300, 450));
    assert!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .take(300 * 363)
            .all(|p| p[0] > 175 && p[2] < 80)
    );
    assert_eq!(fs::read(&file).unwrap(), before);
    fs::write(&hero, b"invalid").unwrap();
    let Handle::Rgba { width, height, .. } = poster() else {
        panic!("use the sharp area of the strip if other art is absent")
    };
    assert_eq!((width, height), (300, 450));
    wide.save(&hero).unwrap();
    let original = ImageBuffer::from_fn(600, 900, |x, y| {
        Rgb([((x + y) % 255) as u8, (y % 153) as u8, 205])
    });
    original.save_with_format(&file, ImageFormat::Png).unwrap();
    let Handle::Bytes(_, bytes) = poster() else {
        panic!("keep native illustrations")
    };
    assert_eq!(&bytes[..], fs::read(&file).unwrap().as_slice());
    fs::remove_file(&file).unwrap();
    assert!(matches!(poster(), Handle::Rgba { .. }));
    fs::write(
        dir.join("library_capsule.jpg"),
        include_bytes!("../assets/demo/3100000001-cover.jpg"),
    )
    .unwrap();
    assert!(matches!(
        artwork(&f.0, 123, false).cover,
        Some(Source::Ready(_))
    ));
}
