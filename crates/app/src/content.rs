//! Content packs: sounds and widget plugins raptaboard downloads
//! when the user asks, from a **source**: a `catalog.json` on the web
//! listing packs, each with its license and credits and its files' URLs,
//! sizes and SHA-256 checksums. A file's URL may be its maker's own server,
//! as for a video decoder that may only be downloaded from there.
//!
//! The official source is raptaboard-content's latest GitHub release
//! ([`OFFICIAL`]); its catalog is signed (Ed25519, `catalog.json.sig`
//! beside it) and only used if the signature checks with a key built in
//! here ([`OFFICIAL_KEYS`]). A source the user adds is anything else with
//! a catalog in the same format; it isn't signed, so the Content window
//! says to add only sources you trust. Every file is checked against the
//! catalog's size and checksum before it's kept, whatever the source.
//!
//! Installed packs live in `~/.raptaboard/content/<pack id>/`: the files
//! and `pack.json` (the catalog's entry for it, and the source it came
//! from). An install downloads into `<id>.partial` first and moves it into
//! place only once every file checks, so a failed or interrupted one leaves
//! the pack as it was. Nothing here is needed at an event: packs are
//! installed beforehand and used from disk, and raptaboard works the same
//! without them.
//!
//! The catalog format (`format` 1) is made by raptaboard-content's
//! `scripts/build_catalog.py`; change both together.
//!
//! Downloads run on a thread of their own ([`Content`]); the window asks
//! for them and picks up what happened each frame, so a slow or missing
//! network never holds up the dashboard.

use raptaboard_plugin_host::{Manifest, runtime::Limits};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::sound::{LayeredSound, SoundFiles, SoundLayers};

/// The official source's catalog: raptaboard-content's latest release.
pub const OFFICIAL: &str =
    "https://github.com/tuffinmuffin/raptaboard-content/releases/latest/download/catalog.json";
/// The official source's repository on GitHub.
pub const OFFICIAL_REPO: &str = "tuffinmuffin/raptaboard-content";
/// Its releases, newest first, for when the latest has no catalog (a
/// release that failed or is still publishing): GitHub's API.
pub const OFFICIAL_RELEASES: &str =
    "https://api.github.com/repos/tuffinmuffin/raptaboard-content/releases?per_page=10";
/// How many older releases are tried when the latest has no catalog.
const FALLBACK_RELEASES: usize = 3;

/// The keys the official catalog may be signed with (raw Ed25519 public
/// keys): raptaboard-content's `catalog-key.pub`. When the key changes,
/// keep the old one here too for a release or two.
pub const OFFICIAL_KEYS: &[[u8; 32]] = &[[
    0x25, 0x90, 0x99, 0x96, 0x2c, 0x7a, 0x84, 0xcd, 0x52, 0xe1, 0xbf, 0xdc, 0x67, 0x34, 0xd9, 0x89,
    0x4e, 0x71, 0x00, 0x3d, 0xe6, 0x2b, 0x35, 0xae, 0x2d, 0xbb, 0x34, 0xea, 0x94, 0x20, 0xbf, 0xde,
]];

/// The catalog format this raptaboard reads.
pub const FORMAT: u32 = 1;
/// The folder packs are installed in, inside `~/.raptaboard`.
pub const DIR_NAME: &str = "content";
/// The largest catalog read: 1 MB (a catalog is a few kilobytes).
const CATALOG_LIMIT: u64 = 1 << 20;
/// The largest pack file read: 200 MB.
const FILE_LIMIT: u64 = 200 << 20;
/// How long to wait for a server to answer before giving up: short, so a
/// network with no internet (the robot's, an event's) fails quickly.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// How long a catalog may take altogether.
const CATALOG_TIMEOUT: Duration = Duration::from_secs(15);
/// How long one pack file may take altogether.
const FILE_TIMEOUT: Duration = Duration::from_secs(300);

/// A source's list of packs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Catalog {
    /// The format, [`FORMAT`]; a newer one needs a newer raptaboard.
    pub format: u32,
    /// Which release of the source this is (`v1`).
    #[serde(default)]
    pub release: String,
    /// Its packs.
    pub packs: Vec<Pack>,
}

/// A pack as a catalog lists it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pack {
    /// Its id, also its folder's name: lowercase letters, digits and dashes.
    pub id: String,
    /// Its name, shown in the Content window.
    pub name: String,
    /// Its version (`1.0.0`); a higher one is an update.
    pub version: String,
    /// What it holds, in a word, if the catalog says (older catalogs did:
    /// `sounds`); what it holds is its sections, [`Pack::contents`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
    /// The oldest raptaboard it works with.
    pub min_app: String,
    /// One line saying what's in it.
    pub summary: String,
    /// Its license, in a line.
    pub license: String,
    /// Its full credits and license text, shown before installing.
    pub credits: String,
    /// Ticked in the list offered on the first run.
    #[serde(default)]
    pub suggested: bool,
    /// Its sounds. One may have a new name, or a built-in sound's name
    /// (`disabled 1`), which it then plays in place of the built-in one
    /// (see [`crate::sound::SoundLayers`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sounds: Vec<PackSound>,
    /// Its images, for widgets that show one (a Boolean Box). Not used yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<PackItem>,
    /// Its fields (WPILib field JSON files, each naming its image, also in
    /// the pack), for the Field widget while it's installed
    /// ([`crate::fields::use_packs`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<PackItem>,
    /// Its widget plugins (`.wasm` components, each with its manifest
    /// beside it), loaded while it's installed (`crate::plugins`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plugins: Vec<PackPlugin>,
    /// Its layouts (layout `.json` files) to start from, or take tabs from.
    /// Not used yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layouts: Vec<PackItem>,
    /// Its video decoders, for cameras over WebRTC: a library for each kind of
    /// computer, named for what it unpacks (`h264`). raptaboard loads only
    /// ones whose maker's checksum it knows ([`crate::cameras::Decoder`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decoders: Vec<PackItem>,
    /// Its files: everything the sections use, and any data they read.
    pub files: Vec<PackFile>,
}

/// A sound in a pack: offered under `name`, played from `file`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackSound {
    /// The name it's offered under: a new one, or a built-in sound's
    /// (`disabled 1`) to play in its place.
    pub name: String,
    /// One of the pack's files.
    pub file: String,
}

/// An image, field or plugin in a pack: one of its files, and the name it's
/// offered under (if not the file's).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackItem {
    /// The name it's offered under; the file's name if not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// One of the pack's files.
    pub file: String,
}

/// A widget plugin in a pack: its `.wasm` component, and its manifest
/// (raptaboard's `plugin.toml`) beside it, named for it (`alerts.wasm`,
/// `alerts.toml`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackPlugin {
    /// The plugin's name, from its manifest: its widgets are saved as
    /// `plugin:<name>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its `.wasm`, one of the pack's files.
    pub file: String,
    /// What its manifest asks for (`publish`, `sound`, `background`,
    /// `storage`), shown before installing. A plugin asking for more once
    /// installed isn't loaded.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<String>,
    /// What else its manifest needs (a tab, the mouse, more than the usual
    /// limits), shown before installing and held to like `permissions`.
    /// None from a catalog made before needs were listed: not checked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs: Option<PluginNeeds>,
}

/// What a plugin needs beyond drawing a widget, from its manifest: the tab
/// it fills, holding the mouse, and its `[limits]`. Only what it asks for.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PluginNeeds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub capture_mouse: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_mb: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage_kb: Option<u32>,
}

impl PluginNeeds {
    /// The needs of the plugin with manifest `m`.
    pub fn of(m: &Manifest) -> Self {
        PluginNeeds {
            tab: m.tab.clone(),
            capture_mouse: m.capture_mouse,
            memory_mb: m.limits.memory_mb,
            call_ms: m.limits.call_ms,
            storage_kb: m.limits.storage_kb,
        }
    }

    /// The limits these needs allow: the usual, with what they ask for.
    fn limits(&self) -> Limits {
        let d = Limits::default();
        Limits {
            call_ms: self.call_ms.map_or(d.call_ms, u64::from),
            memory_bytes: self
                .memory_mb
                .map_or(d.memory_bytes, |mb| (mb as usize) << 20),
            storage_bytes: self
                .storage_kb
                .map_or(d.storage_bytes, |kb| u64::from(kb) << 10),
            ..d
        }
    }

    /// What the plugin with manifest `m` needs beyond these, in words (empty
    /// if nothing): a plugin needing more than its catalog said isn't loaded.
    ///
    /// ```
    /// use raptaboard::content::PluginNeeds;
    /// use raptaboard_plugin_host::Manifest;
    /// let m = Manifest::from_toml("name='g'\nversion='0'\napi='0.3'\ntab='Game'\n\
    ///     [limits]\nmemory_mb=192\n").unwrap();
    /// assert!(PluginNeeds::of(&m).beyond(&m).is_empty());
    /// assert_eq!(PluginNeeds::default().beyond(&m), ["the Game tab", "more memory"]);
    /// ```
    pub fn beyond(&self, m: &Manifest) -> Vec<String> {
        let (have, asked) = (self.limits(), Limits::for_manifest(m));
        let mut more = Vec::new();
        if let Some(tab) = m.tab.as_ref().filter(|t| self.tab.as_ref() != Some(*t)) {
            more.push(format!("the {tab} tab"));
        }
        for (over, what) in [
            (m.capture_mouse && !self.capture_mouse, "the mouse"),
            (asked.memory_bytes > have.memory_bytes, "more memory"),
            (asked.call_ms > have.call_ms, "more time each call"),
            (asked.storage_bytes > have.storage_bytes, "more saved space"),
        ] {
            if over {
                more.push(what.to_string());
            }
        }
        more
    }
}

impl PackPlugin {
    /// Its manifest's file name: the `.wasm`'s with `.toml`.
    ///
    /// ```
    /// use raptaboard::content::PackPlugin;
    /// let p = PackPlugin { name: None, file: "alerts.wasm".into(), permissions: vec![], needs: None };
    /// assert_eq!(p.manifest(), "alerts.toml");
    /// ```
    pub fn manifest(&self) -> String {
        let stem = self.file.strip_suffix(".wasm").unwrap_or(&self.file);
        format!("{stem}.toml")
    }

    /// What it may do and needs, for people: "plays sounds, runs while its
    /// tab is closed", "fills the Doom tab, …, uses up to 192 MB of memory",
    /// or "nothing more than draw".
    ///
    /// ```
    /// use raptaboard::content::PackPlugin;
    /// let p = PackPlugin { name: None, file: "a.wasm".into(), permissions: vec!["sound".into()], needs: None };
    /// assert_eq!(p.may(), "plays sounds");
    /// ```
    pub fn may(&self) -> String {
        let needs = self.needs.clone().unwrap_or_default();
        let mut words: Vec<String> = Vec::new();
        if let Some(tab) = &needs.tab {
            words.push(format!("fills the {tab} tab"));
        }
        if needs.capture_mouse {
            words.push("holds the mouse while its tab has the keyboard".into());
        }
        words.extend(self.permissions.iter().map(|p| match p.as_str() {
            "publish" => "sends values to the robot".into(),
            "sound" => "plays sounds".into(),
            "background" => "runs while its tab is closed".into(),
            "storage" => match needs.storage_kb {
                Some(kb) => format!("saves its settings on this computer (up to {kb} KB)"),
                None => "saves its settings on this computer".into(),
            },
            other => other.to_string(),
        }));
        if let Some(mb) = needs.memory_mb {
            words.push(format!("uses up to {mb} MB of memory"));
        }
        if let Some(ms) = needs.call_ms {
            words.push(format!("may work up to {ms} ms at a time"));
        }
        if words.is_empty() {
            return "nothing more than draw".into();
        }
        words.join(", ")
    }
}

/// A plugin in an installed pack, ready to load.
#[derive(Debug, Clone, PartialEq)]
pub struct InstalledPlugin {
    /// The pack's id and name.
    pub pack: String,
    pub pack_name: String,
    /// When the pack was installed: where two packs have a plugin of one
    /// name, the newest install's is used.
    pub installed_at: u64,
    /// The plugin's name, if the catalog gave it.
    pub name: Option<String>,
    /// Its `.wasm` and manifest, in the pack's folder.
    pub wasm: PathBuf,
    pub manifest: PathBuf,
    /// The pack's folder, where the plugin's other files are.
    pub folder: PathBuf,
    /// What the catalog said it asks for.
    pub permissions: Vec<String>,
    /// What the catalog said it needs (None from a catalog before needs).
    pub needs: Option<PluginNeeds>,
}

impl Pack {
    /// What it holds, in words: "4 sounds", "2 images, 1 plugin".
    ///
    /// ```
    /// # let pack: raptaboard::content::Pack = serde_json::from_value(serde_json::json!({
    /// #   "id": "p", "name": "P", "version": "1.0.0", "min_app": "0.1.0", "summary": "",
    /// #   "license": "", "credits": "",
    /// #   "sounds": [{"name": "a", "file": "a.mp3"}, {"name": "b", "file": "b.mp3"}],
    /// #   "images": [{"file": "c.svg"}], "files": []})).unwrap();
    /// assert_eq!(pack.contents(), "2 sounds, 1 image");
    /// ```
    pub fn contents(&self) -> String {
        // One for each kind of computer, of which this is one.
        let decoders: HashSet<_> = self.decoders.iter().map(|d| &d.name).collect();
        let parts: Vec<String> = [
            (self.sounds.len(), "sound"),
            (self.images.len(), "image"),
            (self.fields.len(), "field"),
            (self.plugins.len(), "plugin"),
            (self.layouts.len(), "layout"),
            (decoders.len(), "video decoder"),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, what)| format!("{n} {what}{}", if n == 1 { "" } else { "s" }))
        .collect();
        if parts.is_empty() {
            format!("{} files", self.files.len())
        } else {
            parts.join(", ")
        }
    }

    /// A line for each of its plugins saying what it may do, shown before
    /// installing: "Plugin alerts: plays sounds".
    pub fn plugin_lines(&self) -> Vec<String> {
        self.plugins
            .iter()
            .map(|p| {
                let name = p.name.as_deref().unwrap_or(&p.file);
                format!("Plugin {name}: {}", p.may())
            })
            .collect()
    }

    /// What to know before installing it from the catalog at `source`: what
    /// each plugin may do, and which other servers its files come from.
    ///
    /// ```
    /// # let pack: raptaboard::content::Pack = serde_json::from_value(serde_json::json!({
    /// #   "id": "p", "name": "P", "version": "1.0.0", "min_app": "0.1.0", "summary": "",
    /// #   "license": "", "credits": "", "files": [
    /// #   {"path": "a", "url": "https://github.com/us/a", "size": 1, "sha256": ""},
    /// #   {"path": "b", "url": "https://maker.example/b", "size": 1, "sha256": ""}]})).unwrap();
    /// let ours = "https://github.com/us/catalog.json";
    /// assert_eq!(pack.notes(ours), ["Downloads from maker.example"]);
    /// ```
    pub fn notes(&self, source: &str) -> Vec<String> {
        let mut hosts: Vec<&str> = (self.files_here())
            .filter_map(|f| host(&f.url))
            .filter(|h| Some(*h) != host(source))
            .collect();
        hosts.sort_unstable();
        hosts.dedup();
        let mut notes = self.plugin_lines();
        if !hosts.is_empty() {
            notes.push(format!("Downloads from {}", hosts.join(", ")));
        }
        notes
    }

    /// The files it installs on this computer.
    pub fn files_here(&self) -> impl Iterator<Item = &PackFile> {
        self.files
            .iter()
            .filter(|f| f.only.as_ref().is_none_or(Computer::is_this))
    }

    /// Every file its sections use (a plugin's manifest too).
    fn used_files(&self) -> Vec<String> {
        let items = self
            .images
            .iter()
            .chain(&self.fields)
            .chain(&self.layouts)
            .chain(&self.decoders)
            .map(|i| i.file.clone());
        self.sounds
            .iter()
            .map(|s| s.file.clone())
            .chain(items)
            .chain(
                self.plugins
                    .iter()
                    .flat_map(|p| [p.file.clone(), p.manifest()]),
            )
            .collect()
    }
}

/// The server in a web address.
fn host(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    rest.split(['/', '?']).next()
}

/// A kind of computer a pack's file is for, in Rust's names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Computer {
    /// `windows`, `macos` or `linux`.
    pub os: String,
    /// Its processor: `x86_64`, or `aarch64` for ARM.
    pub arch: String,
}

impl Computer {
    /// The kind this raptaboard was built for.
    pub fn this() -> Computer {
        Computer {
            os: std::env::consts::OS.into(),
            arch: std::env::consts::ARCH.into(),
        }
    }

    fn is_this(&self) -> bool {
        *self == Computer::this()
    }
}

/// How a compressed file is unpacked, and what comes out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Unpack {
    /// How it's compressed: `bz2`.
    #[serde(rename = "as")]
    pub kind: String,
    /// The unpacked file's size, in bytes.
    pub size: u64,
    /// Its SHA-256 checksum, in lowercase hex.
    pub sha256: String,
}

impl Unpack {
    /// `bytes` unpacked and checked, or what's wrong with them.
    fn unpack(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        use std::io::Read;
        if self.kind != "bz2" {
            return Err(format!("is packed as {:?}, which isn't known", self.kind));
        }
        let mut out = Vec::new();
        // One byte more, so one that's too large shows.
        bzip2::read::BzDecoder::new(bytes)
            .take(self.size.min(FILE_LIMIT) + 1)
            .read_to_end(&mut out)
            .map_err(|e| format!("can't be unpacked: {e}"))?;
        let good =
            out.len() as u64 == self.size && sha256_hex(&out).eq_ignore_ascii_case(&self.sha256);
        good.then_some(out)
            .ok_or_else(|| "unpacked to something other than the catalog says".into())
    }
}

/// A file in a pack.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PackFile {
    /// Its name in the pack's folder: no folders, no `..`.
    pub path: String,
    /// Where to download it.
    pub url: String,
    /// Its size as downloaded, in bytes.
    pub size: u64,
    /// Its SHA-256 checksum as downloaded, in lowercase hex.
    pub sha256: String,
    /// The one kind of computer it's for; every kind if not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only: Option<Computer>,
    /// How it's unpacked, if it comes compressed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unpack: Option<Unpack>,
}

/// A pack installed on this computer: `content/<id>/pack.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Installed {
    /// The catalog URL it was installed from.
    pub source: String,
    /// When it was installed (or last updated), in seconds since 1970: the
    /// newest install wins where packs give the same sound.
    #[serde(default)]
    pub installed_at: u64,
    /// The catalog's entry for it, as it was when installed.
    pub pack: Pack,
}

/// What's remembered about the packs between runs: `content/state.json`.
/// A file from before 0.3.0's release (`{"offered": true}`) reads as no
/// version yet, so it counts as an upgrade.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// The raptaboard version that last started, for the first start of a
    /// new one ([`crate::upgrade`]).
    pub last_version: Option<String>,
    /// The list of packs is still to be offered: set on the first start
    /// and after an upgrade, cleared once it's answered (so if it couldn't
    /// be read, offline, it's offered at the next start).
    pub offer_pending: bool,
    /// The packs offered so far, by id: offered again after an upgrade,
    /// they aren't ticked, and the update notice doesn't call them new.
    pub shown: Vec<String>,
    /// Packs the update notice was dismissed for, by id, at the version
    /// it showed: it shows them again only for a newer one.
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub dismissed: HashMap<String, String>,
    /// The user turned the installed video decoder off.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub decoder_off: bool,
}

/// Something new from the sources, for the update notice.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    /// A newer version of an installed pack.
    Update {
        /// The pack, as the catalog has it now.
        pack: Pack,
        /// The version installed.
        from: String,
    },
    /// A pack not offered before.
    New(Pack),
}

impl News {
    /// The pack it's about.
    pub fn pack(&self) -> &Pack {
        match self {
            News::Update { pack, .. } | News::New(pack) => pack,
        }
    }
}

/// The update notice's words for `news`: "1 update, 2 new packs".
///
/// ```
/// use raptaboard::content::news_text;
/// assert_eq!(news_text(&[]), "");
/// ```
pub fn news_text(news: &[News]) -> String {
    let updates = news
        .iter()
        .filter(|n| matches!(n, News::Update { .. }))
        .count();
    let new = news.len() - updates;
    let mut parts = Vec::new();
    if updates > 0 {
        parts.push(format!(
            "{updates} update{}",
            if updates == 1 { "" } else { "s" }
        ));
    }
    if new > 0 {
        parts.push(format!("{new} new pack{}", if new == 1 { "" } else { "s" }));
    }
    parts.join(", ")
}

/// When to check the sources in the background: every so often, only while
/// it's quiet (the robot not enabled, no list of packs showing), and a
/// check that couldn't run waits for the next quiet moment.
#[derive(Debug, Clone, Default)]
pub struct CheckTimer {
    /// When the next check is due; `None` before the first.
    next: Option<std::time::Instant>,
}

impl CheckTimer {
    /// The first check `delay` after `now` (a moment after starting, so
    /// it doesn't hold up opening the window).
    pub fn starting(now: std::time::Instant, delay: Duration) -> CheckTimer {
        CheckTimer {
            next: Some(now + delay),
        }
    }

    /// Whether to check now, given how often (`None`: never) and whether
    /// it's quiet. If so, the next check is `every` from now.
    ///
    /// ```
    /// use std::time::{Duration, Instant};
    /// use raptaboard::content::CheckTimer;
    /// let start = Instant::now();
    /// let hour = Some(Duration::from_secs(3600));
    /// let mut timer = CheckTimer::starting(start, Duration::from_secs(30));
    /// assert!(!timer.due(start, hour, true)); // not yet
    /// let later = start + Duration::from_secs(31);
    /// assert!(!timer.due(later, hour, false)); // the robot is enabled
    /// assert!(timer.due(later, hour, true));
    /// assert!(!timer.due(later, hour, true)); // the next is in an hour
    /// assert!(!timer.due(later + Duration::from_secs(7200), None, true)); // off
    /// ```
    pub fn due(&mut self, now: std::time::Instant, every: Option<Duration>, quiet: bool) -> bool {
        let Some(every) = every else {
            return false;
        };
        let next = *self.next.get_or_insert(now);
        if now < next || !quiet {
            return false;
        }
        self.next = Some(now + every);
        true
    }
}

/// Whether `id` can be a pack's folder name.
///
/// ```
/// use raptaboard::content::is_pack_id;
/// assert!(is_pack_id("fan-clips"));
/// assert!(!is_pack_id("../home") && !is_pack_id("Fan") && !is_pack_id(""));
/// ```
pub fn is_pack_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('-')
        && !id.ends_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Whether `name` can be a file in a pack's folder: letters, digits and
/// `. _ -`, not starting with a dot (so no `..` and no hidden files).
///
/// ```
/// use raptaboard::content::is_file_name;
/// assert!(is_file_name("fire1.mp3"));
/// assert!(!is_file_name("../x") && !is_file_name("a/b") && !is_file_name(".."));
/// ```
pub fn is_file_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// A version's numbers, `1.2.3` → `(1, 2, 3)`; anything after a `-` (a
/// prerelease) is ignored, and what doesn't read counts as 0.
///
/// ```
/// use raptaboard::content::version;
/// assert_eq!(version("0.3.0"), (0, 3, 0));
/// assert_eq!(version("1.2.3-rc.1"), (1, 2, 3));
/// assert!(version("1.10.0") > version("1.9.9"));
/// ```
pub fn version(v: &str) -> (u64, u64, u64) {
    let mut parts = v
        .split('-')
        .next()
        .unwrap_or("")
        .split('.')
        .map(|p| p.trim().parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

/// This raptaboard's version.
pub fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

impl Catalog {
    /// Read a catalog, checking what raptaboard relies on: a format it
    /// knows, and pack ids and file names that stay inside the pack's
    /// folder. A pack with a bad id or file is a bad catalog: the source
    /// is broken, so none of it is trusted.
    pub fn parse(bytes: &[u8]) -> Result<Catalog, String> {
        // The format first, so a newer one says so rather than failing on
        // a field it changed.
        #[derive(Deserialize)]
        struct Format {
            format: u32,
        }
        let format: Format =
            serde_json::from_slice(bytes).map_err(|e| format!("not a catalog: {e}"))?;
        if format.format != FORMAT {
            return Err(format!(
                "catalog format {} needs a newer raptaboard (this one reads {FORMAT})",
                format.format
            ));
        }
        let catalog: Catalog =
            serde_json::from_slice(bytes).map_err(|e| format!("not a catalog: {e}"))?;
        let mut ids = HashSet::new();
        for pack in &catalog.packs {
            if !is_pack_id(&pack.id) {
                return Err(format!("pack id {:?} isn't allowed", pack.id));
            }
            if !ids.insert(pack.id.as_str()) {
                return Err(format!("pack {} is listed twice", pack.id));
            }
            for f in &pack.files {
                if !is_file_name(&f.path) || f.path == Installed::FILE {
                    return Err(format!("{}: file name {:?} isn't allowed", pack.id, f.path));
                }
            }
            for file in pack.used_files() {
                if !pack.files.iter().any(|f| f.path == file) {
                    return Err(format!(
                        "{}: it uses {file}, which it doesn't have",
                        pack.id
                    ));
                }
            }
        }
        Ok(catalog)
    }
}

/// Check `signature` (raw, 64 bytes) of `bytes` against `keys`.
pub fn verify(bytes: &[u8], signature: &[u8], keys: &[[u8; 32]]) -> Result<(), String> {
    let signature: [u8; 64] = signature
        .try_into()
        .map_err(|_| "the catalog's signature isn't 64 bytes".to_string())?;
    let signature = Signature::from_bytes(&signature);
    let good = keys.iter().any(|key| {
        VerifyingKey::from_bytes(key).is_ok_and(|k| k.verify_strict(bytes, &signature).is_ok())
    });
    if good {
        Ok(())
    } else {
        Err("the catalog's signature doesn't match raptaboard's key".into())
    }
}

/// `bytes`' SHA-256 checksum, in lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Where a pack stands against what's installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Not on this computer.
    Available,
    /// Installed, this version or newer.
    Installed,
    /// An older version is installed.
    Update {
        /// The version installed.
        from: String,
    },
    /// Needs a newer raptaboard than this one.
    NeedsApp,
}

/// Where `pack` stands, given the installed copy (if any).
///
/// ```
/// use raptaboard::content::{status, Status};
/// # let pack = |v: &str, app: &str| serde_json::from_value::<raptaboard::content::Pack>(serde_json::json!({
/// #   "id": "p", "name": "P", "version": v, "kind": "sounds", "min_app": app,
/// #   "summary": "", "license": "", "credits": "", "files": []})).unwrap();
/// assert_eq!(status(&pack("1.0.0", "0.1.0"), None), Status::Available);
/// assert_eq!(status(&pack("1.0.0", "99.0.0"), None), Status::NeedsApp);
/// ```
pub fn status(pack: &Pack, installed: Option<&Installed>) -> Status {
    match installed {
        Some(i) if version(&i.pack.version) >= version(&pack.version) => Status::Installed,
        _ if version(&pack.min_app) > version(app_version()) => Status::NeedsApp,
        Some(i) => Status::Update {
            from: i.pack.version.clone(),
        },
        None => Status::Available,
    }
}

/// Downloads `url`, at most `limit` bytes.
pub type Fetch = dyn Fn(&str, u64) -> Result<Vec<u8>, String> + Send + Sync;

/// The packs folder: what's installed, installing and removing.
#[derive(Debug, Clone)]
pub struct Store {
    /// `~/.raptaboard/content`.
    pub dir: PathBuf,
}

impl Installed {
    /// The file in a pack's folder saying what it is.
    pub const FILE: &'static str = "pack.json";
}

impl Store {
    /// The packs folder `dir` (made when first needed).
    pub fn new(dir: impl Into<PathBuf>) -> Store {
        Store { dir: dir.into() }
    }

    /// The folder pack `id` is installed in.
    pub fn pack_dir(&self, id: &str) -> PathBuf {
        self.dir.join(id)
    }

    /// Every pack installed, in id order. A folder without a readable
    /// `pack.json` (or one for another id) isn't a pack and is skipped.
    pub fn installed(&self) -> Vec<Installed> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut out: Vec<Installed> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                if !is_pack_id(&name) {
                    return None;
                }
                let text = std::fs::read(e.path().join(Installed::FILE)).ok()?;
                let installed: Installed = serde_json::from_slice(&text).ok()?;
                (installed.pack.id == name).then_some(installed)
            })
            .collect();
        out.sort_by(|a, b| a.pack.id.cmp(&b.pack.id));
        out
    }

    /// Download `pack` from `source` with `fetch` and install it in place
    /// of any older copy. Each file must match the catalog's size and
    /// checksum; if one doesn't (or can't be had), nothing changes.
    pub fn install(&self, source: &str, pack: &Pack, fetch: &Fetch) -> Result<(), String> {
        if !is_pack_id(&pack.id) {
            return Err(format!("pack id {:?} isn't allowed", pack.id));
        }
        let partial = self.dir.join(format!("{}.partial", pack.id));
        let _ = std::fs::remove_dir_all(&partial);
        std::fs::create_dir_all(&partial).map_err(|e| format!("can't make {partial:?}: {e}"))?;
        let result = self.fill(&partial, source, pack, fetch);
        if result.is_err() {
            let _ = std::fs::remove_dir_all(&partial);
            return result;
        }
        let target = self.pack_dir(&pack.id);
        let old = self.dir.join(format!("{}.old", pack.id));
        let _ = std::fs::remove_dir_all(&old);
        if target.exists() {
            patiently(|| std::fs::rename(&target, &old))
                .map_err(|e| format!("can't replace {}: {e}", pack.id))?;
        }
        if let Err(e) = std::fs::rename(&partial, &target) {
            // Put the old copy back.
            let _ = std::fs::rename(&old, &target);
            let _ = std::fs::remove_dir_all(&partial);
            return Err(format!("can't install {}: {e}", pack.id));
        }
        let _ = std::fs::remove_dir_all(&old);
        Ok(())
    }

    /// Download `pack`'s files into `folder`, checked, then its `pack.json`.
    fn fill(&self, folder: &Path, source: &str, pack: &Pack, fetch: &Fetch) -> Result<(), String> {
        if !pack.files.is_empty() && pack.files_here().next().is_none() {
            let Computer { os, arch } = Computer::this();
            return Err(format!("{} has nothing for {os} on {arch}", pack.name));
        }
        for f in pack.files_here() {
            if !is_file_name(&f.path) || f.path == Installed::FILE {
                return Err(format!("file name {:?} isn't allowed", f.path));
            }
            let mut bytes = fetch(&f.url, f.size.min(FILE_LIMIT))?;
            if bytes.len() as u64 != f.size {
                return Err(format!(
                    "{} is {} bytes, not the {} the catalog says",
                    f.path,
                    bytes.len(),
                    f.size
                ));
            }
            if !sha256_hex(&bytes).eq_ignore_ascii_case(&f.sha256) {
                return Err(format!("{} doesn't match the catalog's checksum", f.path));
            }
            if let Some(unpack) = &f.unpack {
                bytes = (unpack.unpack(&bytes)).map_err(|e| format!("{} {e}", f.path))?;
            }
            std::fs::write(folder.join(&f.path), &bytes)
                .map_err(|e| format!("can't save {}: {e}", f.path))?;
        }
        let installed_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let record = Installed {
            source: source.to_owned(),
            installed_at,
            pack: pack.clone(),
        };
        let json = serde_json::to_vec_pretty(&record).map_err(|e| e.to_string())?;
        std::fs::write(folder.join(Installed::FILE), json)
            .map_err(|e| format!("can't save {}: {e}", Installed::FILE))
    }

    /// Remove pack `id`. Removing one that isn't there is fine.
    pub fn remove(&self, id: &str) -> Result<(), String> {
        if !is_pack_id(id) {
            return Err(format!("pack id {id:?} isn't allowed"));
        }
        match patiently(|| std::fs::remove_dir_all(self.pack_dir(id))) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("can't remove {id}: {e}"))
            }
            _ => Ok(()),
        }
    }

    /// The sounds the installed packs offer, each name with every pack
    /// that has it, newest install first.
    pub fn sounds(&self) -> SoundLayers {
        let mut layers = SoundLayers::default();
        for i in self.installed() {
            let dir = self.pack_dir(&i.pack.id);
            for s in &i.pack.sounds {
                layers.add(
                    &s.name,
                    LayeredSound {
                        pack: i.pack.id.clone(),
                        pack_name: i.pack.name.clone(),
                        path: dir.join(&s.file),
                        installed_at: i.installed_at,
                    },
                );
            }
        }
        layers
    }

    /// The plugins the installed packs hold, in pack id order.
    pub fn plugins(&self) -> Vec<InstalledPlugin> {
        let mut out = Vec::new();
        for i in self.installed() {
            let dir = self.pack_dir(&i.pack.id);
            for p in &i.pack.plugins {
                out.push(InstalledPlugin {
                    pack: i.pack.id.clone(),
                    pack_name: i.pack.name.clone(),
                    installed_at: i.installed_at,
                    name: p.name.clone(),
                    wasm: dir.join(&p.file),
                    manifest: dir.join(p.manifest()),
                    folder: dir.clone(),
                    permissions: p.permissions.clone(),
                    needs: p.needs.clone(),
                });
            }
        }
        out
    }

    /// The installed packs' field files, the newest install first.
    pub fn fields(&self) -> Vec<PathBuf> {
        let mut installed = self.installed();
        installed.sort_by_key(|i| std::cmp::Reverse(i.installed_at));
        let files = installed.iter().flat_map(|i| {
            let dir = self.pack_dir(&i.pack.id);
            i.pack.fields.iter().map(move |f| dir.join(&f.file))
        });
        files.collect()
    }

    /// The installed H.264 decoder for this computer, from the pack
    /// installed last, and that pack's id.
    fn decoder(&self) -> Option<(String, PathBuf)> {
        let mut installed = self.installed();
        installed.sort_by_key(|i| std::cmp::Reverse(i.installed_at));
        installed.into_iter().find_map(|i| {
            let here: Vec<&PackFile> = i.pack.files_here().collect();
            let named = |d: &&PackItem| d.name.as_deref() == Some("h264");
            let mut decoders = i.pack.decoders.iter().filter(named);
            let file = decoders.find_map(|d| here.iter().find(|f| f.path == d.file))?;
            Some((
                i.pack.id.clone(),
                self.pack_dir(&i.pack.id).join(&file.path),
            ))
        })
    }

    /// What's remembered between runs; the default if nothing is yet.
    pub fn state(&self) -> State {
        std::fs::read(self.dir.join("state.json"))
            .ok()
            .and_then(|t| serde_json::from_slice(&t).ok())
            .unwrap_or_default()
    }

    /// Remember `state` for the next run.
    pub fn save_state(&self, state: &State) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let json = serde_json::to_vec_pretty(state).map_err(|e| e.to_string())?;
        crate::whole_file::write(&self.dir.join("state.json"), json).map_err(|e| e.to_string())
    }
}

/// Do something with a pack's folder, trying for a second: Windows refuses
/// while a stream that's ending still has the pack's decoder open.
fn patiently(act: impl Fn() -> std::io::Result<()>) -> std::io::Result<()> {
    for _ in 0..10 {
        match act() {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                std::thread::sleep(Duration::from_millis(100));
            }
            done => return done,
        }
    }
    act()
}

/// Download and check the catalog at `url`: signed with one of `keys` if
/// any are given (its signature is at `url` + `.sig`), else unsigned.
pub fn fetch_catalog(url: &str, keys: &[[u8; 32]], fetch: &Fetch) -> Result<Catalog, String> {
    let bytes = fetch(url, CATALOG_LIMIT)?;
    if !keys.is_empty() {
        let signature = fetch(&format!("{url}.sig"), 64)?;
        verify(&bytes, &signature, keys)?;
    }
    Catalog::parse(&bytes)
}

/// A release of the official source, from GitHub's API.
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    /// When it was published (`2026-11-26T07:57:48Z`): GitHub's list
    /// isn't newest first (it gave v5, v4, v6-pre.1).
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
}

impl Release {
    /// Whether it has a signed catalog.
    fn has_catalog(&self) -> bool {
        let has = |name: &str| self.assets.iter().any(|a| a.name == name);
        has("catalog.json") && has("catalog.json.sig")
    }

    /// Its catalog's URL.
    fn catalog_url(&self) -> String {
        format!(
            "https://github.com/{OFFICIAL_REPO}/releases/download/{}/catalog.json",
            self.tag_name
        )
    }
}

/// The official source's releases, newest published first (those without
/// a date last, as listed), drafts left out.
fn releases(fetch: &Fetch) -> Result<Vec<Release>, String> {
    let all: Vec<Release> = fetch(OFFICIAL_RELEASES, CATALOG_LIMIT)
        .and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string()))?;
    let mut list: Vec<Release> = all.into_iter().filter(|r| !r.draft).collect();
    // RFC 3339 times in UTC sort as text.
    list.sort_by(|a, b| b.published_at.cmp(&a.published_at));
    Ok(list)
}

/// The official catalog: the latest release's, or if that has none (its
/// release failed or is still publishing), the newest release before it
/// that has one, with a note saying so. With `prereleases`, the newest
/// release's, a pre-release or not (packs being tried before they're
/// released), and the released one with a note if none can be had. Signed
/// either way. Offline, it stops at the first error.
pub fn fetch_official(
    keys: &[[u8; 32]],
    fetch: &Fetch,
    prereleases: bool,
) -> Result<(Catalog, Option<String>), String> {
    if prereleases {
        let why = match releases(fetch) {
            Ok(list) => {
                let mut why = "none of its releases has a usable catalog".to_string();
                for release in list
                    .iter()
                    .filter(|r| r.has_catalog())
                    .take(FALLBACK_RELEASES)
                {
                    match fetch_catalog(&release.catalog_url(), keys, fetch) {
                        Ok(catalog) => {
                            let note = release.prerelease.then(|| {
                                format!(
                                    "Pre-release packs ({}): for trying before they're released.",
                                    release.tag_name
                                )
                            });
                            return Ok((catalog, note));
                        }
                        Err(e) if is_offline(&e) => return Err(e),
                        Err(e) => why = e,
                    }
                }
                why
            }
            Err(e) if is_offline(&e) => return Err(e),
            Err(e) => format!("couldn't list its releases: {e}"),
        };
        let (catalog, note) = fetch_official(keys, fetch, false)?;
        let said = format!("No pre-release catalog ({why}), so these are the released packs.");
        let note = match note {
            Some(n) => format!("{said} {n}"),
            None => said,
        };
        return Ok((catalog, Some(note)));
    }
    let first = match fetch_catalog(OFFICIAL, keys, fetch) {
        Ok(catalog) => return Ok((catalog, None)),
        Err(e) if is_offline(&e) => return Err(e),
        Err(e) => e,
    };
    let gave_up = |why: String| {
        format!(
            "The official source's latest release has no usable catalog ({first}). A content \
             release may have failed or still be publishing; try again in a few minutes.{why}"
        )
    };
    let releases = match releases(fetch) {
        Ok(r) => r,
        Err(e) => return Err(gave_up(format!(" (Couldn't list its releases: {e}.)"))),
    };
    let newest = releases.first().map(|r| r.tag_name.clone());
    for release in releases
        .iter()
        .filter(|r| !r.prerelease && r.has_catalog())
        .take(FALLBACK_RELEASES)
    {
        if let Ok(catalog) = fetch_catalog(&release.catalog_url(), keys, fetch) {
            let newest = newest.unwrap_or_else(|| "the latest".into());
            let note = format!(
                "The newest content release ({newest}) has no usable catalog ({first}), so \
                 these packs are from {} instead.",
                release.tag_name
            );
            return Ok((catalog, Some(note)));
        }
    }
    Err(gave_up(String::new()))
}

/// Whether a download error means the network can't reach the server at
/// all (offline, or a network with no internet), not that the server
/// answered with something wrong.
fn is_offline(e: &str) -> bool {
    e.ends_with("(offline?)")
}

/// Download over HTTPS (or HTTP, for a source on the local network) with
/// short timeouts, checking certificates against the computer's own (so
/// networks that add their own certificate work, as a browser would).
/// `limit` is the most bytes read.
pub fn http_get(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let total = if limit <= CATALOG_LIMIT {
        CATALOG_TIMEOUT
    } else {
        FILE_TIMEOUT
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_global(Some(total))
        .user_agent(format!("raptaboard/{}", app_version()))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(|e| short_error(url, &e))?;
    // ureq stops at its limit even when the body ends exactly there, so
    // one byte more, and the size checked here.
    let bytes = response
        .body_mut()
        .with_config()
        .limit(limit.saturating_add(1))
        .read_to_vec()
        .map_err(|e| short_error(url, &e))?;
    if bytes.len() as u64 > limit {
        return Err(format!("{url}: the file is larger than expected"));
    }
    Ok(bytes)
}

/// An error in a few words, with the host it was for.
fn short_error(url: &str, e: &ureq::Error) -> String {
    let host = url
        .split("://")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .unwrap_or(url);
    // The file asked for, without any query.
    let file = url
        .split('?')
        .next()
        .and_then(|u| u.rsplit('/').next())
        .unwrap_or(url);
    match e {
        ureq::Error::StatusCode(404) => format!("{host} has no {file} (404)"),
        ureq::Error::StatusCode(code) => format!("{host}: the server said {code} for {file}"),
        ureq::Error::Timeout(_) => format!("{host}: no answer (offline?)"),
        ureq::Error::HostNotFound => format!("{host}: not found (offline?)"),
        ureq::Error::Io(_) | ureq::Error::ConnectionFailed => {
            format!("{host}: can't connect (offline?)")
        }
        ureq::Error::BodyExceedsLimit(_) => format!("{host}: the file is larger than expected"),
        other => format!("{host}: {other}"),
    }
}

/// A source the packs come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Its catalog's URL.
    pub url: String,
    /// The official one: signed, can't be removed.
    pub official: bool,
    /// For the official one: its newest catalog, a pre-release's too
    /// ([`fetch_official`]); the setting `content_prereleases`.
    pub prereleases: bool,
}

/// The sources: the official one (its pre-releases too, with
/// `prereleases`), then those the user added.
pub fn sources(added: &[String], prereleases: bool) -> Vec<Source> {
    std::iter::once(Source {
        url: OFFICIAL.into(),
        official: true,
        prereleases,
    })
    .chain(
        added
            .iter()
            .filter(|u| u.as_str() != OFFICIAL)
            .map(|u| Source {
                url: u.clone(),
                official: false,
                prereleases: false,
            }),
    )
    .collect()
}

impl Source {
    /// Read this source's catalog: the official one signed with one of
    /// `keys` (an older release's, with a note, if the latest has none:
    /// [`fetch_official`]), any other unsigned. The Content window's
    /// checks and `raptaboard packs` both read sources this way.
    pub fn read(self, keys: &[[u8; 32]], fetch: &Fetch) -> Checked {
        let (catalog, note) = if self.official {
            match fetch_official(keys, fetch, self.prereleases) {
                Ok((c, note)) => (Ok(c), note),
                Err(e) => (Err(e), None),
            }
        } else {
            (fetch_catalog(&self.url, &[], fetch), None)
        };
        Checked {
            source: self,
            catalog,
            note,
        }
    }
}

/// Every pack the sources `checked` offer, with its source: where two
/// sources have a pack of one id, the first source's (the official one
/// comes first).
pub fn offers(checked: &[Checked]) -> Vec<(&Source, &Pack)> {
    let mut seen = HashSet::new();
    checked
        .iter()
        .filter_map(|c| c.catalog.as_ref().ok().map(|cat| (&c.source, cat)))
        .flat_map(|(s, cat)| cat.packs.iter().map(move |p| (s, p)))
        .filter(|(_, p)| seen.insert(p.id.clone()))
        .collect()
}

/// A source as last checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    /// The source.
    pub source: Source,
    /// Its catalog, or why it couldn't be had.
    pub catalog: Result<Catalog, String>,
    /// Something to know about the catalog it did get (an older release's).
    pub note: Option<String>,
}

/// What the download thread is asked to do.
enum Job {
    /// Read these sources' catalogs.
    Check(Vec<Source>),
    /// Install this pack from this source.
    Install(String, Box<Pack>),
    /// Remove this pack.
    Remove(String),
}

/// What the download thread did.
enum Done {
    /// The sources' catalogs, read.
    Checked(Vec<Checked>),
    /// A pack installed, or why not.
    Installed(String, Result<(), String>),
    /// A pack removed, or why not.
    Removed(String, Result<(), String>),
}

/// Installing or removing a pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Installing (or updating) it.
    Install,
    /// Removing it.
    Remove,
}

/// What became of an install or remove.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// Which it was.
    pub action: Action,
    /// The pack: the version installed, or the one removed.
    pub pack: Pack,
    /// Whether it worked, or why not.
    pub result: Result<(), String>,
}

impl Outcome {
    /// What happened, in a sentence or two for the user.
    ///
    /// ```
    /// use raptaboard::content::{Action, Outcome, Pack};
    /// # let pack: Pack = serde_json::from_value(serde_json::json!({
    /// #   "id": "fan-clips", "name": "IT Crowd clips", "version": "1.0.0", "kind": "sounds",
    /// #   "min_app": "0.1.0", "summary": "", "license": "", "credits": "",
    /// #   "sounds": [{"name": "fire 1", "file": "fire1.mp3"}],
    /// #   "files": [{"path": "fire1.mp3", "url": "https://x/f", "size": 1, "sha256": ""}]})).unwrap();
    /// let done = Outcome { action: Action::Install, pack, result: Ok(()) };
    /// assert_eq!(done.describe(), "Installed IT Crowd clips 1.0.0. Its sounds: fire 1.");
    /// ```
    pub fn describe(&self) -> String {
        let name = &self.pack.name;
        match (&self.action, &self.result) {
            (Action::Install, Ok(())) => {
                let sounds: Vec<&str> = self.pack.sounds.iter().map(|s| s.name.as_str()).collect();
                let mut text = format!("Installed {name} {}.", self.pack.version);
                if !sounds.is_empty() {
                    text.push_str(&format!(" Its sounds: {}.", sounds.join(", ")));
                }
                text
            }
            (Action::Install, Err(e)) => {
                format!("Couldn't install {name}: {e}. Nothing was changed.")
            }
            (Action::Remove, Ok(())) => format!("Removed {name}."),
            (Action::Remove, Err(e)) => format!("Couldn't remove {name}: {e}."),
        }
    }
}

/// The packs as the app knows them: what's installed, the sources as last
/// checked, and a thread that does the downloading.
pub struct Content {
    /// The packs folder.
    store: Store,
    /// Asks the download thread to do something.
    jobs: Sender<Job>,
    /// What it did.
    done: Receiver<Done>,
    /// What's installed.
    pub installed: Vec<Installed>,
    /// The sources as last checked, once they have been.
    pub checked: Option<Vec<Checked>>,
    /// A check is under way.
    pub checking: bool,
    /// Sources to check again once the check under way ends (they changed
    /// while it ran).
    again: Option<Vec<Source>>,
    /// Packs being installed or removed, by id.
    pub busy: HashSet<String>,
    /// What's being done to each pack in `busy`, and to which version.
    requested: HashMap<String, (Action, Pack)>,
    /// Every install and remove finished, oldest first.
    pub outcomes: Vec<Outcome>,
    /// What the update notice shows ([`Content::news`]).
    news: Vec<News>,
    /// The installed sounds, shared with the sound thread.
    sounds: SoundFiles,
    /// What's installed changed since the window last loaded the packs'
    /// plugins (true at first, so it loads them).
    pub packs_changed: bool,
    /// The installed video decoder and its pack, and whether it's to be used.
    decoder: Option<(String, PathBuf)>,
    decoder_on: bool,
}

impl Content {
    /// Packs in `dir`, downloaded over the internet; the sounds they offer
    /// go to `sounds`.
    pub fn new(dir: impl Into<PathBuf>, sounds: SoundFiles) -> Content {
        Content::with_fetch(dir, sounds, OFFICIAL_KEYS.to_vec(), Box::new(http_get))
    }

    /// Packs in `dir`, downloaded with `fetch`, the official catalog
    /// checked against `keys` (tests use their own of both).
    pub fn with_fetch(
        dir: impl Into<PathBuf>,
        sounds: SoundFiles,
        keys: Vec<[u8; 32]>,
        fetch: Box<Fetch>,
    ) -> Content {
        let store = Store::new(dir);
        let (jobs, inbox) = mpsc::channel::<Job>();
        let (outbox, done) = mpsc::channel::<Done>();
        let worker = store.clone();
        // If the thread can't start, nothing downloads: jobs just wait.
        let _ = std::thread::Builder::new()
            .name("raptaboard-content".into())
            .spawn(move || {
                while let Ok(job) = inbox.recv() {
                    let result = match job {
                        Job::Check(sources) => Done::Checked(
                            sources
                                .into_iter()
                                .map(|s| s.read(&keys, &*fetch))
                                .collect(),
                        ),
                        Job::Install(source, pack) => {
                            let r = worker.install(&source, &pack, &*fetch);
                            Done::Installed(pack.id, r)
                        }
                        Job::Remove(id) => {
                            let r = worker.remove(&id);
                            Done::Removed(id, r)
                        }
                    };
                    if outbox.send(result).is_err() {
                        break;
                    }
                }
            });
        let mut content = Content {
            store,
            jobs,
            done,
            installed: Vec::new(),
            checked: None,
            checking: false,
            again: None,
            busy: HashSet::new(),
            requested: HashMap::new(),
            outcomes: Vec::new(),
            news: Vec::new(),
            sounds,
            packs_changed: true,
            decoder: None,
            decoder_on: true,
        };
        content.refresh();
        content
    }

    /// What the update notice would show now: from the last check, packs
    /// with a newer version than installed and suggested packs never
    /// offered, less those dismissed at that version.
    pub fn news(&self) -> &[News] {
        &self.news
    }

    /// Work out [`Content::news`] again (after a check, an install, a
    /// dismissal).
    pub fn refresh_news(&mut self) {
        let state = self.state();
        let news: Vec<News> = self
            .offered()
            .into_iter()
            .filter_map(|(_, pack)| {
                let item = match status(pack, self.installed(&pack.id)) {
                    Status::Update { from } => News::Update {
                        pack: pack.clone(),
                        from,
                    },
                    Status::Available if !state.shown.contains(&pack.id) => News::New(pack.clone()),
                    _ => return None,
                };
                (state.dismissed.get(&pack.id) != Some(&pack.version)).then_some(item)
            })
            .collect();
        self.news = news;
    }

    /// Hide the update notice for what it shows now, until something
    /// newer.
    pub fn dismiss_news(&mut self) -> Result<(), String> {
        let mut state = self.state();
        for n in &self.news {
            let pack = n.pack();
            state
                .dismissed
                .insert(pack.id.clone(), pack.version.clone());
        }
        self.save_state(&state)?;
        self.refresh_news();
        Ok(())
    }

    /// The packs folder.
    pub fn dir(&self) -> &Path {
        &self.store.dir
    }

    /// The plugins the installed packs hold.
    pub fn plugins(&self) -> Vec<InstalledPlugin> {
        self.store.plugins()
    }

    /// Use the installed packs' plugins and fields, if the packs changed since
    /// the last time (or this is the first): `None` if they didn't, else
    /// what's wrong with those that can't be used.
    pub fn use_changed(&mut self) -> Option<Vec<String>> {
        if !std::mem::take(&mut self.packs_changed) {
            return None;
        }
        let plugins = crate::plugins::use_packs(self.dir(), &self.plugins());
        let fields = crate::fields::use_packs(self.dir(), &self.store.fields());
        let plugins = plugins.iter().map(|p| format!("Plugin not loaded: {p}"));
        let fields = fields.iter().map(|p| format!("Field not loaded: {p}"));
        Some(plugins.chain(fields).collect())
    }

    /// Read what's installed again, and share its sounds.
    fn refresh(&mut self) {
        self.packs_changed = true;
        self.installed = self.store.installed();
        if let Ok(mut sounds) = self.sounds.write() {
            *sounds = self.store.sounds();
        }
        self.read_decoder();
    }

    /// Read again which decoder is installed and whether it's on: a tab's
    /// window hears of neither from the main one.
    pub fn read_decoder(&mut self) {
        self.decoder = self.store.decoder();
        self.decoder_on = !self.store.state().decoder_off;
    }

    /// The video decoder to use: installed, turned on, and not about to be
    /// replaced or removed.
    pub fn decoder(&self) -> Option<&Path> {
        let (pack, file) = self.decoder.as_ref()?;
        (self.decoder_on && !self.busy.contains(pack)).then_some(file)
    }

    /// Whether the decoder is to be used.
    pub fn decoder_on(&self) -> bool {
        self.decoder_on
    }

    /// Turn the decoder on or off, for the next runs too.
    pub fn set_decoder_on(&mut self, on: bool) -> Result<(), String> {
        self.decoder_on = on;
        let mut state = self.store.state();
        state.decoder_off = !on;
        self.store.save_state(&state)
    }

    /// Read `sources`' catalogs: now, or once the check under way ends.
    pub fn check(&mut self, sources: Vec<Source>) {
        if self.checking {
            self.again = Some(sources);
        } else if self.jobs.send(Job::Check(sources)).is_ok() {
            self.checking = true;
        }
    }

    /// Install (or update) `pack` from the catalog at `source`.
    pub fn install(&mut self, source: &str, pack: &Pack) {
        if self.busy.insert(pack.id.clone()) {
            self.requested
                .insert(pack.id.clone(), (Action::Install, pack.clone()));
            let _ = self
                .jobs
                .send(Job::Install(source.into(), Box::new(pack.clone())));
        }
    }

    /// Remove pack `id` (if it's installed).
    pub fn remove(&mut self, id: &str) {
        let Some(installed) = self.installed(id).map(|i| i.pack.clone()) else {
            return;
        };
        if self.busy.insert(id.to_owned()) {
            self.requested
                .insert(id.to_owned(), (Action::Remove, installed));
            let _ = self.jobs.send(Job::Remove(id.to_owned()));
        }
    }

    /// The newest finished install or remove of pack `id`, if any.
    pub fn outcome(&self, id: &str) -> Option<&Outcome> {
        self.outcomes.iter().rev().find(|o| o.pack.id == id)
    }

    /// Pick up what the download thread has done. Returns whether anything
    /// changed (to draw again).
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok(done) = self.done.try_recv() {
            changed = true;
            match done {
                Done::Checked(checked) => {
                    self.checked = Some(checked);
                    self.checking = false;
                    self.refresh_news();
                    if let Some(sources) = self.again.take() {
                        self.check(sources);
                    }
                }
                Done::Installed(id, result) | Done::Removed(id, result) => {
                    self.busy.remove(&id);
                    if let Some((action, pack)) = self.requested.remove(&id) {
                        self.outcomes.push(Outcome {
                            action,
                            pack,
                            result,
                        });
                    }
                    self.refresh();
                    self.refresh_news();
                }
            }
        }
        changed
    }

    /// Whether the download thread has nothing left to do.
    pub fn idle(&self) -> bool {
        !self.checking && self.busy.is_empty()
    }

    /// The installed copy of pack `id`, if any.
    pub fn installed(&self, id: &str) -> Option<&Installed> {
        self.installed.iter().find(|i| i.pack.id == id)
    }

    /// Every pack installed.
    pub fn all_installed(&self) -> &[Installed] {
        &self.installed
    }

    /// Every pack the checked sources offer, with the source it's from,
    /// the first source listing an id winning.
    pub fn offered(&self) -> Vec<(&Source, &Pack)> {
        self.checked.as_deref().map_or_else(Vec::new, offers)
    }

    /// What's remembered between runs.
    pub fn state(&self) -> State {
        self.store.state()
    }

    /// Remember `state` for the next run.
    pub fn save_state(&self, state: &State) -> Result<(), String> {
        self.store.save_state(state)
    }
}

#[cfg(test)]
pub(crate) mod tests {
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
        let back: PackPlugin =
            serde_json::from_value(serde_json::to_value(&plugin).unwrap()).unwrap();
        assert_eq!(back, plugin);
        let old: PackPlugin =
            serde_json::from_value(serde_json::json!({"file": "a.wasm"})).unwrap();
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
        let mut content =
            Content::with_fetch(&dir, SoundFiles::default(), vec![public], web.fetch());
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
}
