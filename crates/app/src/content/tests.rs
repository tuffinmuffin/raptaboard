//! The content packs' tests: the catalog, its signature, the store and the
//! downloads, against a pretend web.

// Tests written by Claude.

#[test]
fn a_plugins_needs_come_from_its_catalog_and_are_shown() {
    let plugin: PackPlugin = serde_json::from_value(serde_json::json!({
        "name": "doom", "file": "doom.wasm", "permissions": ["sound", "storage"],
        "needs": {"tab": "Doom", "capture_mouse": true, "memory_mb": 192, "call_ms": 500}
    }))
    .unwrap();
    assert_eq!(
        plugin.may(),
        "fills the Doom tab, holds the mouse while its tab has the keyboard, plays sounds, \
         saves its settings on this computer, uses up to 192 MB of memory, \
         may work up to 500 ms at a time"
    );
    // Saved space goes with storage.
    let mut more = plugin.clone();
    more.needs.as_mut().unwrap().storage_kb = Some(256);
    assert!(
        more.may()
            .contains("saves its settings on this computer (up to 256 KB)")
    );
    // Kept as it came, and a catalog from before needs gave none.
    let back: PackPlugin = serde_json::from_value(serde_json::to_value(&plugin).unwrap()).unwrap();
    assert_eq!(back, plugin);
    let old: PackPlugin = serde_json::from_value(serde_json::json!({"file": "a.wasm"})).unwrap();
    assert_eq!(old.needs, None);
    assert_eq!(old.may(), "nothing more than draw");
}

#[test]
fn a_plugin_needing_more_than_its_catalog_said_is_named_for_each() {
    let m = Manifest::from_toml(
        "name='g'\nversion='0'\napi='0.3'\ntab='Game'\ncapture_mouse=true\n\
         [limits]\nmemory_mb=192\ncall_ms=500\nstorage_kb=256\n",
    )
    .unwrap();
    let said = PluginNeeds::of(&m);
    assert!(said.beyond(&m).is_empty());
    assert_eq!(
        PluginNeeds::default().beyond(&m),
        [
            "the Game tab",
            "the mouse",
            "more memory",
            "more time each call",
            "more saved space"
        ]
    );
    // Another tab, or less of each than it asks.
    let other = PluginNeeds {
        tab: Some("Other".into()),
        memory_mb: Some(191),
        call_ms: Some(499),
        storage_kb: Some(255),
        ..said.clone()
    };
    assert_eq!(other.beyond(&m).len(), 4);
    // More than it asks is fine; leaving a limit out is the usual one.
    let roomy = PluginNeeds {
        memory_mb: Some(512),
        ..said.clone()
    };
    assert!(roomy.beyond(&m).is_empty());
    let usual =
        Manifest::from_toml("name='w'\nversion='0'\napi='0.3'\n[match]\ntype='X'\n").unwrap();
    assert!(PluginNeeds::default().beyond(&usual).is_empty());
    let small = PluginNeeds {
        memory_mb: Some(32),
        ..Default::default()
    };
    assert_eq!(small.beyond(&usual), ["more memory"]);
}
use super::*;
use ed25519_dalek::{Signer, SigningKey};
use std::sync::{Arc, Mutex};

/// A signing key for tests, and its public key.
pub fn test_key() -> (SigningKey, [u8; 32]) {
    let key = SigningKey::from_bytes(&[7u8; 32]);
    let public = key.verifying_key().to_bytes();
    (key, public)
}

/// A pack of sounds, `files` each holding its own name as bytes,
/// served from `base`.
pub fn sound_pack(id: &str, version: &str, files: &[(&str, &str)], base: &str) -> Pack {
    Pack {
        id: id.into(),
        name: format!("Pack {id}"),
        version: version.into(),
        kind: "sounds".into(),
        min_app: "0.1.0".into(),
        summary: "Some sounds.".into(),
        license: "CC0".into(),
        credits: "Made by us.".into(),
        suggested: true,
        sounds: files
            .iter()
            .map(|(name, file)| PackSound {
                name: (*name).into(),
                file: (*file).into(),
            })
            .collect(),
        images: Vec::new(),
        fields: Vec::new(),
        plugins: Vec::new(),
        layouts: Vec::new(),
        decoders: Vec::new(),
        files: files
            .iter()
            .map(|(_, file)| PackFile {
                path: (*file).into(),
                url: format!("{base}/{id}.{file}"),
                size: file.len() as u64,
                sha256: sha256_hex(file.as_bytes()),
                ..PackFile::default()
            })
            .collect(),
    }
}

/// A pack with a decoder for this computer, compressed on its maker's
/// server, and one for another. Also this computer's file, compressed.
pub fn decoder_pack(id: &str) -> (Pack, Vec<u8>) {
    use std::io::Read;
    let mut packed = Vec::new();
    let level = bzip2::Compression::best();
    let mut packer = bzip2::read::BzEncoder::new(&b"the decoder"[..], level);
    packer.read_to_end(&mut packed).unwrap();
    let mut pack = sound_pack(id, "1.0.0", &[], "https://x");
    pack.kind = String::new();
    let decoder = |file: &str| PackItem {
        name: Some("h264".into()),
        file: file.into(),
    };
    // The other computer's first: this one's has to be looked for.
    pack.decoders = vec![decoder("other.dll"), decoder("decoder.dll")];
    let here = PackFile {
        path: "decoder.dll".into(),
        url: "https://maker.example/decoder.dll.bz2".into(),
        size: packed.len() as u64,
        sha256: sha256_hex(&packed),
        only: Some(Computer::this()),
        unpack: Some(Unpack {
            kind: "bz2".into(),
            size: 11,
            sha256: sha256_hex(b"the decoder"),
        }),
    };
    let other = PackFile {
        path: "other.dll".into(),
        url: "https://maker.example/other.dll".into(),
        only: Some(Computer {
            os: "plan9".into(),
            arch: "pdp11".into(),
        }),
        ..here.clone()
    };
    pack.files = vec![other, here];
    (pack, packed)
}

/// A pretend web: URL → bytes, recording what was asked for.
#[derive(Clone, Default)]
pub struct Web {
    pub files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    pub asked: Arc<Mutex<Vec<String>>>,
}

impl Web {
    /// Serve `catalog` at `url`, signed with `key` (if given), and
    /// every file in it (each holds its own name).
    pub fn serve(&self, url: &str, catalog: &Catalog, key: Option<&SigningKey>) {
        let bytes = serde_json::to_vec(catalog).unwrap();
        let mut files = self.files.lock().unwrap();
        if let Some(key) = key {
            let sig = key.sign(&bytes).to_bytes().to_vec();
            files.insert(format!("{url}.sig"), sig);
        }
        files.insert(url.into(), bytes);
        for pack in &catalog.packs {
            for f in &pack.files {
                files.insert(f.url.clone(), f.path.clone().into_bytes());
            }
        }
    }

    pub fn fetch(&self) -> Box<Fetch> {
        let web = self.clone();
        Box::new(move |url: &str, limit: u64| {
            web.asked.lock().unwrap().push(url.into());
            match web.files.lock().unwrap().get(url) {
                Some(b) if b.len() as u64 > limit => Err("too big".into()),
                Some(b) => Ok(b.clone()),
                None => Err(format!("{url}: not found (404)")),
            }
        })
    }
}

/// An empty folder for a test.
pub fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join("raptaboard-content-tests")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn catalog(packs: Vec<Pack>) -> Catalog {
    Catalog {
        format: FORMAT,
        release: "v1".into(),
        packs,
    }
}

/// The real official source, over the internet: its catalog is signed
/// with the built-in key and its files match. Needs the internet, so
/// ignored: `cargo test -p raptaboard --lib official_catalog -- --ignored`.
#[test]
#[ignore]
fn the_official_catalog_downloads_and_checks() {
    let catalog = fetch_catalog(OFFICIAL, OFFICIAL_KEYS, &http_get).unwrap();
    assert!(!catalog.packs.is_empty());
    let store = Store::new(folder("official"));
    for pack in &catalog.packs {
        store.install(OFFICIAL, pack, &http_get).unwrap();
    }
    assert_eq!(store.installed().len(), catalog.packs.len());
    // With the latest release broken, GitHub's real list of releases
    // finds one with a catalog.
    let broken = |url: &str, limit: u64| {
        if url == OFFICIAL {
            Err("github.com has no catalog.json (404)".to_string())
        } else {
            http_get(url, limit)
        }
    };
    let (older, note) = fetch_official(OFFICIAL_KEYS, &broken, false).unwrap();
    assert!(!older.packs.is_empty() && note.is_some(), "{note:?}");
    // Somewhere with no server: a quick error, not a hang.
    let start = std::time::Instant::now();
    assert!(http_get("https://10.255.255.1/catalog.json", 1000).is_err());
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn the_official_key_is_the_content_repos() {
    // raptaboard-content's catalog-key.pub, base64.
    let b64 = "JZCZlix6hM1S4b/cZzTZiU5xAD3mKzWuLbs06pQgv94=";
    let alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bits = 0u32;
    let mut n = 0;
    let mut out = Vec::new();
    for c in b64.trim_end_matches('=').chars() {
        bits = (bits << 6) | alphabet.find(c).unwrap() as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    assert_eq!(OFFICIAL_KEYS, &[<[u8; 32]>::try_from(out).unwrap()]);
    assert!(VerifyingKey::from_bytes(&OFFICIAL_KEYS[0]).is_ok());
}

#[test]
fn a_signed_catalog_checks_and_a_changed_one_doesnt() {
    let (key, public) = test_key();
    let web = Web::default();
    let cat = catalog(vec![sound_pack(
        "beeps",
        "1.0.0",
        &[("beep", "beep.mp3")],
        "https://x",
    )]);
    web.serve("https://x/catalog.json", &cat, Some(&key));
    let fetch = web.fetch();
    assert_eq!(
        fetch_catalog("https://x/catalog.json", &[public], &*fetch),
        Ok(cat)
    );
    // Changed after signing: refused.
    let mut files = web.files.lock().unwrap();
    let body = files.get_mut("https://x/catalog.json").unwrap();
    *body = String::from_utf8(body.clone())
        .unwrap()
        .replace("CC0", "CC1")
        .into_bytes();
    drop(files);
    let err = fetch_catalog("https://x/catalog.json", &[public], &*fetch).unwrap_err();
    assert!(err.contains("signature"), "{err}");
    // Signed by someone else: refused.
    let other = SigningKey::from_bytes(&[9u8; 32])
        .verifying_key()
        .to_bytes();
    web.serve("https://x/catalog.json", &catalog(vec![]), Some(&key));
    assert!(fetch_catalog("https://x/catalog.json", &[other], &*fetch).is_err());
    // An unsigned source (no keys) isn't asked for a signature.
    web.asked.lock().unwrap().clear();
    assert!(fetch_catalog("https://x/catalog.json", &[], &*fetch).is_ok());
    assert_eq!(*web.asked.lock().unwrap(), ["https://x/catalog.json"]);
}

#[test]
fn a_catalog_that_would_leave_its_folder_is_refused() {
    let mut pack = sound_pack("beeps", "1.0.0", &[("beep", "beep.mp3")], "https://x");
    let ok = serde_json::to_vec(&catalog(vec![pack.clone()])).unwrap();
    assert!(Catalog::parse(&ok).is_ok());
    pack.files[0].path = "../beep.mp3".into();
    let bad = serde_json::to_vec(&catalog(vec![pack.clone()])).unwrap();
    assert!(Catalog::parse(&bad).unwrap_err().contains("isn't allowed"));
    pack.files[0].path = "beep.mp3".into();
    pack.id = "../up".into();
    let bad = serde_json::to_vec(&catalog(vec![pack])).unwrap();
    assert!(Catalog::parse(&bad).unwrap_err().contains("isn't allowed"));
    let newer = br#"{"format": 2, "packs": [{"whatever": true}]}"#;
    assert!(
        Catalog::parse(newer)
            .unwrap_err()
            .contains("newer raptaboard")
    );
}

/// GitHub's list of releases, newest first: each tag and whether it
/// has the catalog's two files.
pub fn releases(tags: &[(&str, bool)]) -> Vec<u8> {
    let marked: Vec<(&str, bool, bool)> = tags.iter().map(|(t, w)| (*t, *w, false)).collect();
    releases_marked(&marked)
}

/// The same, with whether each is a pre-release: (tag, has the
/// catalog, pre-release).
pub fn releases_marked(tags: &[(&str, bool, bool)]) -> Vec<u8> {
    let list: Vec<serde_json::Value> = tags
        .iter()
        .map(|(tag, whole, pre)| {
            let assets: Vec<serde_json::Value> = if *whole {
                vec![
                    serde_json::json!({"name": "catalog.json"}),
                    serde_json::json!({"name": "catalog.json.sig"}),
                ]
            } else {
                vec![]
            };
            serde_json::json!({"tag_name": tag, "draft": false, "prerelease": pre, "assets": assets})
        })
        .collect();
    serde_json::to_vec(&list).unwrap()
}

pub fn release_url(tag: &str) -> String {
    format!("https://github.com/{OFFICIAL_REPO}/releases/download/{tag}/catalog.json")
}

#[test]
fn the_official_urls_name_the_same_repo() {
    assert!(OFFICIAL.contains(OFFICIAL_REPO) && OFFICIAL_RELEASES.contains(OFFICIAL_REPO));
}

#[test]
fn a_pack_two_sources_have_is_offered_once_from_the_first() {
    let checked = |url: &str, version: &str| Checked {
        source: Source {
            url: url.into(),
            official: false,
            prereleases: false,
        },
        catalog: Ok(catalog(vec![sound_pack(
            "beeps",
            version,
            &[],
            "https://x",
        )])),
        note: None,
    };
    let unread = Checked {
        catalog: Err("offline".into()),
        ..checked("https://down", "9.0.0")
    };
    let all = [
        unread,
        checked("https://a", "1.0.0"),
        checked("https://b", "2.0.0"),
    ];
    let offered = offers(&all);
    assert_eq!(offered.len(), 1);
    assert_eq!(
        (offered[0].0.url.as_str(), offered[0].1.version.as_str()),
        ("https://a", "1.0.0")
    );
}

#[test]
fn a_latest_release_without_a_catalog_falls_back_to_the_one_before() {
    let (key, public) = test_key();
    let web = Web::default();
    // v2's release failed: latest points at it, and it has no catalog.
    let v1 = catalog(vec![sound_pack(
        "beeps",
        "1.0.0",
        &[("beep", "beep.mp3")],
        "https://x",
    )]);
    web.serve(&release_url("v1"), &v1, Some(&key));
    web.files.lock().unwrap().insert(
        OFFICIAL_RELEASES.into(),
        releases(&[("v2", false), ("v1", true)]),
    );
    let (got, note) = fetch_official(&[public], &*web.fetch(), false).unwrap();
    assert_eq!(got, v1);
    let note = note.unwrap();
    assert!(note.contains("v2") && note.contains("from v1"), "{note}");
    // The latest working: no note, no list asked for.
    web.serve(OFFICIAL, &v1, Some(&key));
    web.asked.lock().unwrap().clear();
    assert_eq!(
        fetch_official(&[public], &*web.fetch(), false).unwrap().1,
        None
    );
    assert!(
        !web.asked
            .lock()
            .unwrap()
            .iter()
            .any(|u| u == OFFICIAL_RELEASES)
    );
}

#[test]
fn with_prereleases_the_newest_release_is_read_a_prerelease_too() {
    let (key, public) = test_key();
    let web = Web::default();
    let pack = |version| {
        catalog(vec![sound_pack(
            "beeps",
            version,
            &[("beep", "beep.mp3")],
            "https://x",
        )])
    };
    let (v1, pre) = (pack("1.0.0"), pack("2.0.0"));
    web.serve(OFFICIAL, &v1, Some(&key));
    web.serve(&release_url("v1"), &v1, Some(&key));
    web.serve(&release_url("v2-pre.1"), &pre, Some(&key));
    let list = |tags: &[(&str, bool, bool)]| {
        web.files
            .lock()
            .unwrap()
            .insert(OFFICIAL_RELEASES.into(), releases_marked(tags));
    };
    // The newest, v3-pre.1, is still publishing (no catalog yet).
    list(&[
        ("v3-pre.1", false, true),
        ("v2-pre.1", true, true),
        ("v1", true, false),
    ]);
    // Without the setting: the released one, no note.
    assert_eq!(
        fetch_official(&[public], &*web.fetch(), false).unwrap(),
        (v1.clone(), None)
    );
    let (got, note) = fetch_official(&[public], &*web.fetch(), true).unwrap();
    assert_eq!(got, pre);
    assert!(note.unwrap().contains("v2-pre.1"));
    // A released catalog newest: it, with no note.
    list(&[("v1", true, false), ("v0-pre.9", true, true)]);
    assert_eq!(
        fetch_official(&[public], &*web.fetch(), true).unwrap(),
        (v1.clone(), None)
    );
    // A pre-release must be signed too: one signed by another key is
    // passed over.
    let other = SigningKey::from_bytes(&[9u8; 32]);
    web.serve(&release_url("v2-pre.1"), &pre, Some(&other));
    list(&[("v2-pre.1", true, true), ("v1", true, false)]);
    assert_eq!(
        fetch_official(&[public], &*web.fetch(), true).unwrap(),
        (v1.clone(), None)
    );
    // The list can't be had (GitHub's API limits how often): the
    // released packs, saying so.
    web.files.lock().unwrap().remove(OFFICIAL_RELEASES);
    let (got, note) = fetch_official(&[public], &*web.fetch(), true).unwrap();
    assert_eq!(got, v1);
    let note = note.unwrap();
    assert!(
        note.contains("No pre-release catalog") && note.contains("released packs"),
        "{note}"
    );
}

#[test]
fn the_newest_release_is_the_last_published_not_the_first_listed() {
    let (key, public) = test_key();
    let web = Web::default();
    let pack = |id| {
        catalog(vec![sound_pack(
            id,
            "1.0.0",
            &[("beep", "beep.mp3")],
            "https://x",
        )])
    };
    web.serve(&release_url("v5"), &pack("released"), Some(&key));
    web.serve(&release_url("v6-pre.1"), &pack("trying"), Some(&key));
    // As GitHub listed them on 2026-11-26.
    let release = |tag: &str, pre: bool, at: &str| {
        serde_json::json!({"tag_name": tag, "prerelease": pre, "published_at": at,
            "assets": [{"name": "catalog.json"}, {"name": "catalog.json.sig"}]})
    };
    let list = serde_json::json!([
        release("v5", false, "2026-11-26T07:40:16Z"),
        release("v4", false, "2026-11-26T04:00:35Z"),
        release("v6-pre.1", true, "2026-11-26T07:57:48Z"),
    ]);
    web.files
        .lock()
        .unwrap()
        .insert(OFFICIAL_RELEASES.into(), serde_json::to_vec(&list).unwrap());
    let (got, note) = fetch_official(&[public], &*web.fetch(), true).unwrap();
    assert_eq!(got.packs[0].id, "trying");
    assert!(note.unwrap().contains("v6-pre.1"));
}

#[test]
fn no_usable_release_says_why_clearly() {
    let (_, public) = test_key();
    let web = Web::default();
    web.files
        .lock()
        .unwrap()
        .insert(OFFICIAL_RELEASES.into(), releases(&[("v2", false)]));
    let err = fetch_official(&[public], &*web.fetch(), false).unwrap_err();
    assert!(
        err.contains("may have failed or still be publishing"),
        "{err}"
    );
    // Can't list them either: still says what happened.
    let empty = Web::default();
    let err = fetch_official(&[public], &*empty.fetch(), false).unwrap_err();
    assert!(err.contains("Couldn't list its releases"), "{err}");
}

#[test]
fn offline_doesnt_try_the_release_list() {
    let (_, public) = test_key();
    let asked = Arc::new(Mutex::new(Vec::<String>::new()));
    let log = asked.clone();
    let offline: Box<Fetch> = Box::new(move |url: &str, _| {
        log.lock().unwrap().push(url.into());
        Err("github.com: can't connect (offline?)".into())
    });
    let err = fetch_official(&[public], &*offline, false).unwrap_err();
    assert!(err.contains("offline"), "{err}");
    assert_eq!(*asked.lock().unwrap(), [OFFICIAL]);
}

#[test]
fn install_update_and_remove() {
    let dir = folder("install");
    let store = Store::new(&dir);
    let web = Web::default();
    let v1 = sound_pack("beeps", "1.0.0", &[("beep", "beep.mp3")], "https://x");
    web.serve("https://x/c.json", &catalog(vec![v1.clone()]), None);
    let fetch = web.fetch();
    store.install("https://x/c.json", &v1, &*fetch).unwrap();
    let [installed] = &store.installed()[..] else {
        panic!("one pack")
    };
    assert_eq!(installed.pack, v1);
    assert_eq!(installed.source, "https://x/c.json");
    assert_eq!(
        std::fs::read(dir.join("beeps/beep.mp3")).unwrap(),
        b"beep.mp3"
    );
    assert_eq!(
        store
            .sounds()
            .resolve(&crate::sound::SoundRef::Name("beep".into())),
        Some(dir.join("beeps/beep.mp3"))
    );

    let v2 = sound_pack("beeps", "1.1.0", &[("boop", "boop.mp3")], "https://x");
    assert_eq!(
        status(&v2, Some(installed)),
        Status::Update {
            from: "1.0.0".into()
        }
    );
    web.serve("https://x/c.json", &catalog(vec![v2.clone()]), None);
    store.install("https://x/c.json", &v2, &*fetch).unwrap();
    assert_eq!(status(&v2, store.installed().first()), Status::Installed);
    // The old version's files went with it.
    assert!(!dir.join("beeps/beep.mp3").exists());
    assert!(dir.join("beeps/boop.mp3").exists());
    assert!(!dir.join("beeps.partial").exists() && !dir.join("beeps.old").exists());

    store.remove("beeps").unwrap();
    assert!(store.installed().is_empty() && !dir.join("beeps").exists());
    store.remove("beeps").unwrap();
}

#[test]
fn where_packs_share_a_sound_the_newest_install_wins() {
    use crate::sound::SoundRef;
    let dir = folder("layers");
    let store = Store::new(&dir);
    let web = Web::default();
    let a = sound_pack(
        "aaa",
        "1.0.0",
        &[("fire 1", "a.mp3"), ("horn", "horn.mp3")],
        "https://x",
    );
    let b = sound_pack("bbb", "1.0.0", &[("fire 1", "b.mp3")], "https://x");
    web.serve(
        "https://x/c.json",
        &catalog(vec![a.clone(), b.clone()]),
        None,
    );
    store
        .install("https://x/c.json", &a, &*web.fetch())
        .unwrap();
    store
        .install("https://x/c.json", &b, &*web.fetch())
        .unwrap();
    // Installed in the same second: set the times as if b came later.
    for (id, at) in [("aaa", 100), ("bbb", 200)] {
        let path = dir.join(id).join(Installed::FILE);
        let mut i: Installed = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        i.installed_at = at;
        std::fs::write(&path, serde_json::to_vec(&i).unwrap()).unwrap();
    }
    let layers = store.sounds();
    let file = |s: &str| layers.resolve(&SoundRef::parse(s));
    assert_eq!(file("fire 1"), Some(dir.join("bbb/b.mp3")));
    assert_eq!(file("pack:aaa/fire 1"), Some(dir.join("aaa/a.mp3")));
    assert_eq!(file("builtin:fire 1"), None);
    // A new name, from one pack.
    assert_eq!(file("horn"), Some(dir.join("aaa/horn.mp3")));
    assert_eq!(layers.names(), ["fire 1", "horn"]);
    let packs: Vec<&str> = layers
        .layers("fire 1")
        .iter()
        .map(|s| s.pack.as_str())
        .collect();
    assert_eq!(packs, ["bbb", "aaa"]);
    // Removing the newest falls back to the next.
    store.remove("bbb").unwrap();
    assert_eq!(
        store.sounds().resolve(&SoundRef::parse("fire 1")),
        Some(dir.join("aaa/a.mp3"))
    );
}

#[test]
fn a_pack_can_mix_sections_but_not_name_files_it_lacks() {
    let mut pack = sound_pack("mixed", "1.0.0", &[("horn", "horn.mp3")], "https://x");
    pack.images.push(PackItem {
        name: Some("raptor".into()),
        file: "horn.mp3".into(),
    });
    pack.layouts.push(PackItem {
        name: Some("Match".into()),
        file: "match.json".into(),
    });
    let missing = serde_json::to_vec(&catalog(vec![pack.clone()])).unwrap();
    assert!(Catalog::parse(&missing).unwrap_err().contains("match.json"));
    pack.layouts[0].file = "horn.mp3".into();
    let ok = serde_json::to_vec(&catalog(vec![pack.clone()])).unwrap();
    assert_eq!(
        Catalog::parse(&ok).unwrap().packs[0].contents(),
        "1 sound, 1 image, 1 layout"
    );
    pack.plugins.push(PackPlugin {
        name: None,
        file: "doom.wasm".into(),
        permissions: vec![],
        needs: None,
    });
    let bad = serde_json::to_vec(&catalog(vec![pack.clone()])).unwrap();
    assert!(Catalog::parse(&bad).unwrap_err().contains("doom.wasm"));
    // A plugin's manifest is one of its files too: with its .wasm there
    // (any file the pack has stands in), the manifest is what's missing.
    pack.plugins[0].file = "horn.mp3".into();
    let wanted = pack.plugins[0].manifest();
    let bad = serde_json::to_vec(&catalog(vec![pack])).unwrap();
    assert!(Catalog::parse(&bad).unwrap_err().contains(&wanted));
    // An older catalog's kind still reads.
    let old = br#"{"format": 1, "packs": [{"id": "p", "name": "P", "version": "1.0.0",
        "kind": "sounds", "min_app": "0.1.0", "summary": "", "license": "", "credits": "",
        "files": []}]}"#;
    assert_eq!(Catalog::parse(old).unwrap().packs[0].kind, "sounds");
}

#[test]
fn the_news_is_updates_and_unseen_packs_less_those_dismissed() {
    let (key, public) = test_key();
    let web = Web::default();
    let dir = folder("news");
    let old = sound_pack("beeps", "1.0.0", &[("beep", "beep.mp3")], "https://x");
    web.serve(OFFICIAL, &catalog(vec![old.clone()]), Some(&key));
    Store::new(&dir)
        .install(OFFICIAL, &old, &*web.fetch())
        .unwrap();
    let mut seen = sound_pack("seen", "1.0.0", &[("a", "a.mp3")], "https://x");
    seen.suggested = false;
    let fresh = sound_pack("fresh", "1.0.0", &[("b", "b.mp3")], "https://x");
    let mut future = sound_pack("future", "1.0.0", &[("c", "c.mp3")], "https://x");
    future.min_app = "99.0.0".into();
    let newer = sound_pack("beeps", "1.1.0", &[("beep", "beep.mp3")], "https://x");
    web.serve(
        OFFICIAL,
        &catalog(vec![newer.clone(), seen, fresh, future]),
        Some(&key),
    );
    Store::new(&dir)
        .save_state(&State {
            shown: vec!["beeps".into(), "seen".into()],
            ..Default::default()
        })
        .unwrap();
    let mut content = Content::with_fetch(&dir, SoundFiles::default(), vec![public], web.fetch());
    content.check(sources(&[], false));
    while !content.idle() || content.checked.is_none() {
        content.poll();
        std::thread::sleep(Duration::from_millis(10));
    }
    let about: Vec<(&str, bool)> = content
        .news()
        .iter()
        .map(|n| (n.pack().id.as_str(), matches!(n, News::Update { .. })))
        .collect();
    // An update, and a pack never offered; not one seen before, nor one
    // needing a newer raptaboard.
    assert_eq!(about, [("beeps", true), ("fresh", false)]);
    assert_eq!(news_text(content.news()), "1 update, 1 new pack");
    content.dismiss_news().unwrap();
    assert!(content.news().is_empty());
    assert_eq!(content.state().dismissed["beeps"], "1.1.0");
    // Something newer than what was dismissed shows again.
    let newest = sound_pack("beeps", "1.2.0", &[("beep", "beep.mp3")], "https://x");
    web.serve(OFFICIAL, &catalog(vec![newest]), Some(&key));
    content.check(sources(&[], false));
    content.checked = None;
    while !content.idle() || content.checked.is_none() {
        content.poll();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(news_text(content.news()), "1 update");
}

#[test]
fn a_file_that_doesnt_match_leaves_the_old_copy() {
    let dir = folder("mismatch");
    let store = Store::new(&dir);
    let web = Web::default();
    let v1 = sound_pack("beeps", "1.0.0", &[("beep", "beep.mp3")], "https://x");
    web.serve("https://x/c.json", &catalog(vec![v1.clone()]), None);
    store
        .install("https://x/c.json", &v1, &*web.fetch())
        .unwrap();

    let v2 = sound_pack("beeps", "2.0.0", &[("beep", "beep.mp3")], "https://y");
    web.serve("https://y/c.json", &catalog(vec![v2.clone()]), None);
    // Same size, different bytes: the checksum catches it.
    web.files
        .lock()
        .unwrap()
        .insert("https://y/beeps.beep.mp3".into(), b"BEEP.MP3".to_vec());
    let err = store
        .install("https://y/c.json", &v2, &*web.fetch())
        .unwrap_err();
    assert!(err.contains("checksum"), "{err}");
    // A missing file: the download's error.
    web.files.lock().unwrap().remove("https://y/beeps.beep.mp3");
    let err = store
        .install("https://y/c.json", &v2, &*web.fetch())
        .unwrap_err();
    assert!(err.contains("404"), "{err}");
    // Version 1 is still installed, whole.
    assert_eq!(store.installed()[0].pack.version, "1.0.0");
    assert_eq!(
        std::fs::read(dir.join("beeps/beep.mp3")).unwrap(),
        b"beep.mp3"
    );
    assert!(!dir.join("beeps.partial").exists());
}

#[test]
fn a_pack_for_a_newer_app_isnt_offered_to_install() {
    let mut pack = sound_pack("beeps", "1.0.0", &[("beep", "beep.mp3")], "https://x");
    pack.min_app = "99.0.0".into();
    assert_eq!(status(&pack, None), Status::NeedsApp);
    pack.min_app = app_version().into();
    assert_eq!(status(&pack, None), Status::Available);
}

#[test]
fn the_state_is_remembered_and_an_old_file_reads_as_an_upgrade() {
    let store = Store::new(folder("state"));
    assert_eq!(store.state(), State::default());
    let state = State {
        last_version: Some("0.3.0".into()),
        offer_pending: false,
        shown: vec!["fan-clips".into()],
        ..Default::default()
    };
    store.save_state(&state).unwrap();
    assert_eq!(store.state(), state);
    // Written by a 0.3.0 development build.
    std::fs::write(store.dir.join("state.json"), br#"{"offered": true}"#).unwrap();
    let mut old = store.state();
    assert_eq!(old.last_version, None);
    assert_eq!(crate::upgrade::start(&mut old), Some(None));
    assert!(old.offer_pending);
    assert_eq!(old.last_version.as_deref(), Some(app_version()));
}

#[test]
fn the_download_thread_checks_installs_and_shares_sounds() {
    let (key, public) = test_key();
    let web = Web::default();
    let pack = sound_pack("beeps", "1.0.0", &[("beep", "beep.mp3")], "https://x");
    web.serve(OFFICIAL, &catalog(vec![pack.clone()]), Some(&key));
    let other = sound_pack("more", "1.0.0", &[("boop", "boop.mp3")], "https://y");
    web.serve("https://y/c.json", &catalog(vec![other]), None);
    let sounds = SoundFiles::default();
    let dir = folder("thread");
    let mut content = Content::with_fetch(&dir, sounds.clone(), vec![public], web.fetch());
    let wait = |content: &mut Content| {
        for _ in 0..500 {
            content.poll();
            if content.idle() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the download thread didn't finish");
    };
    content.check(sources(
        &["https://y/c.json".into(), "https://z/none.json".into()],
        false,
    ));
    wait(&mut content);
    let checked = content.checked.clone().unwrap();
    assert_eq!(checked.len(), 3);
    assert!(checked[0].catalog.is_ok() && checked[1].catalog.is_ok());
    assert!(checked[2].catalog.as_ref().unwrap_err().contains("404"));
    let offered: Vec<&str> = content
        .offered()
        .iter()
        .map(|(_, p)| p.id.as_str())
        .collect();
    assert_eq!(offered, ["beeps", "more"]);

    content.install(OFFICIAL, &pack);
    wait(&mut content);
    let done = content.outcome("beeps").unwrap();
    assert_eq!((done.action, &done.result), (Action::Install, &Ok(())));
    assert!(done.describe().contains("Its sounds: beep"));
    assert!(content.installed("beeps").is_some());
    assert_eq!(
        sounds.read().unwrap().layers("beep")[0].path,
        dir.join("beeps/beep.mp3")
    );

    content.remove("beeps");
    wait(&mut content);
    assert!(content.installed.is_empty() && sounds.read().unwrap().is_empty());
}

#[test]
fn a_compressed_file_is_checked_packed_and_unpacked() {
    let (mut pack, packed) = decoder_pack("d");
    assert_eq!(pack.contents(), "1 video decoder");
    let web = Web::default();
    web.files
        .lock()
        .unwrap()
        .insert(pack.files[1].url.clone(), packed);
    let store = Store::new(folder("unpacked"));
    let good = pack.files[1].clone();
    let install = |pack: &Pack| store.install("https://x/c.json", pack, &*web.fetch());
    for (change, says) in [
        ((|u| u.size = 5) as fn(&mut Unpack), "something other"),
        (|u| u.size = 500, "something other"),
        (|u| u.sha256 = "00".into(), "something other"),
        (|u| u.kind = "zip".into(), "isn't known"),
    ] {
        change(pack.files[1].unpack.as_mut().unwrap());
        let why = install(&pack).unwrap_err();
        assert!(why.contains(says), "{why}");
        assert_eq!(store.decoder(), None);
        pack.files[1] = good.clone();
    }
    install(&pack).unwrap();
    let (from, file) = store.decoder().unwrap();
    assert_eq!(from, "d");
    assert_eq!(std::fs::read(file).unwrap(), b"the decoder");

    // Nothing for this computer.
    pack.files.remove(1);
    assert!(install(&pack).unwrap_err().contains("has nothing for"));
}
