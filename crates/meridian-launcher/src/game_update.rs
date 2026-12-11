//! The game behind Play, kept current from the player's own nightly builds
//! (`zoof-cmd/horizon` releases named `nightly-YYYY-MM-DD-<commit>`): a check finds a newer
//! build, the player decides whether to download it, and the library it brings (`libarmorizon.so`,
//! checked against the release's `SHA256SUMS`) starts the next time they press Play.
//!
//! The downloaded library lives in `<root>/game-lib/<tag>.so`; `<root>/game-lib/current.txt`
//! names it. `HorizonGameActivity` (Java) loads that file instead of the packaged
//! `libhorizon_game.so` when both are there.

use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

const RELEASES: &str = "https://api.github.com/repos/zoof-cmd/horizon/releases?per_page=20";
/// Where the release's files may come from: its own download links only.
const DOWNLOADS: &str = "https://github.com/zoof-cmd/horizon/releases/download/";
const LIBRARY: &str = "libarmorizon.so";
const SUMS: &str = "SHA256SUMS";
const TAG_PREFIX: &str = "nightly-";
const MAX_REPLY: u64 = 4 * 1024 * 1024;
const MAX_LIBRARY: u64 = 512 * 1024 * 1024;
const DIR: &str = "game-lib";
const CURRENT: &str = "current.txt";

/// The build packaged in this APK (`ARMORIZON_GAME_TAG` at build time), if one was.
pub fn bundled_tag() -> Option<&'static str> {
    option_env!("ARMORIZON_GAME_TAG").filter(|t| !t.is_empty())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub tag: String,
    pub size: u64,
    url: String,
    sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    Checking,
    /// The newest build is the one Play starts.
    UpToDate(String),
    /// A newer build: downloaded only when the player asks.
    Available(Offer),
    Downloading { tag: String, done: u64, total: u64 },
    /// Downloaded and checked: Play starts it.
    Ready(String),
    Failed(String),
}

/// Checks and downloads on a worker each; the launcher reads [`Updater::state`] as it draws.
#[derive(Clone, Default)]
pub struct Updater {
    /// None (tests, desktop): checks do nothing.
    root: Option<PathBuf>,
    state: Arc<Mutex<State>>,
    cancel: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
}

impl Updater {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root: Some(root),
            ..Self::default()
        }
    }

    pub fn state(&self) -> State {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The build Play starts: the downloaded one, else the packaged one.
    pub fn installed(&self) -> Option<String> {
        self.root.as_deref().and_then(installed_tag)
    }

    /// Looks for a newer build without blocking. Ignored while a check or download runs.
    pub fn check(&self) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let generation;
        {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if matches!(*state, State::Checking | State::Downloading { .. }) {
                return;
            }
            generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
            *state = State::Checking;
        }
        let me = self.clone();
        let spawned = std::thread::Builder::new()
            .name("armorizon-game-check".into())
            .spawn(move || {
                let installed = installed_tag(&root);
                let result = match latest(installed.as_deref()) {
                    Ok((offer, newer)) => decide(offer, installed.as_deref(), newer),
                    Err(error) => State::Failed(error),
                };
                me.set_if_current(generation, result);
            });
        if spawned.is_err() {
            self.set_if_current(generation, State::Failed("Could not start the update check.".into()));
        }
    }

    /// Downloads the offered build, checks it and makes it the one Play starts.
    pub fn download(&self) {
        let Some(root) = self.root.clone() else { return; };
        let (offer, generation) = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let State::Available(offer) = &*state else { return; };
            let offer = offer.clone();
            let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
            self.cancel.store(false, Ordering::Relaxed);
            *state = State::Downloading { tag: offer.tag.clone(), done: 0, total: offer.size };
            (offer, generation)
        };
        let me = self.clone();
        let spawned = std::thread::Builder::new()
            .name("armorizon-game-download".into())
            .spawn(move || {
                let tag = offer.tag.clone();
                let result = match me.fetch(&root, &offer, generation) {
                    Ok(()) => State::Ready(tag),
                    Err(_) if me.cancel.load(Ordering::Relaxed) => State::Available(offer),
                    Err(error) => State::Failed(error),
                };
                me.set_if_current(generation, result);
            });
        if spawned.is_err() {
            self.set_if_current(generation, State::Failed("Could not start the download.".into()));
        }
    }

    pub fn cancel(&self) {
        let _state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Play starts the packaged build again (after a downloaded one failed to start, say).
    pub fn use_bundled(&self) -> Result<(), String> {
        let Some(root) = &self.root else {
            return Ok(());
        };
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.cancel.store(true, Ordering::Relaxed);
        let dir = root.join(DIR);
        match fs::remove_file(dir.join(CURRENT)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                *state = State::Idle;
                return Err(e.to_string());
            }
            _ => {}
        }
        remove_libraries(&dir, None);
        *state = State::Idle;
        Ok(())
    }

    fn set_if_current(&self, generation: u64, next: State) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if self.generation.load(Ordering::Relaxed) == generation {
            *state = next;
        }
    }

    fn interrupted(&self, generation: u64) -> bool {
        self.cancel.load(Ordering::Relaxed) || self.generation.load(Ordering::Relaxed) != generation
    }

    fn fetch(&self, root: &Path, offer: &Offer, generation: u64) -> Result<(), String> {
        let failed = || "Could not download the game. Try again later.".to_owned();
        let response = agent()
            .get(&offer.url)
            .set("User-Agent", "Armorizon-launcher")
            .call()
            .map_err(|_| failed())?;
        self.fetch_reader(root, offer, generation, response.into_reader())
    }

    fn fetch_reader(&self, root: &Path, offer: &Offer, generation: u64, reader: impl Read) -> Result<(), String> {
        let dir = root.join(DIR);
        fs::create_dir_all(&dir).map_err(|e| format!("Could not prepare the game folder: {e}"))?;
        let part = dir.join(format!("{}.{}.so.part", offer.tag, generation));
        let result = (|| {
            self.fetch_into(&part, offer, generation, reader)?;
            let _state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if self.interrupted(generation) { return Err("cancelled".into()); }
            let file = format!("{}.so", offer.tag);
            let already_current = current_file(root).as_deref() == Some(file.as_str());
            fs::rename(&part, dir.join(&file))
                .map_err(|e| format!("Could not keep the downloaded game: {e}"))?;
            if !already_current {
                crate::sources::write_file(&dir.join(CURRENT), format!("{file}\n").as_bytes())?;
            }
            remove_libraries(&dir, Some(&file));
            Ok(())
        })();
        let _ = fs::remove_file(&part);
        result
    }

    fn fetch_into(&self, part: &Path, offer: &Offer, generation: u64, reader: impl Read) -> Result<(), String> {
        let failed = || "Could not download the game. Try again later.".to_owned();
        let mut reader = reader.take(offer.size + 1);
        let mut out = fs::File::create(part).map_err(|e| format!("Could not save the game: {e}"))?;
        let mut hash = Sha256::new();
        let mut buf = vec![0; 256 * 1024];
        let mut done = 0u64;
        let mut head = Vec::with_capacity(20);
        loop {
            if self.interrupted(generation) {
                return Err("cancelled".into());
            }
            let n = reader.read(&mut buf).map_err(|_| failed())?;
            if n == 0 {
                break;
            }
            let chunk = &buf[..n];
            if head.len() < 20 {
                head.extend_from_slice(&chunk[..chunk.len().min(20 - head.len())]);
            }
            hash.update(chunk);
            out.write_all(chunk)
                .map_err(|e| format!("Could not save the game: {e}"))?;
            done += n as u64;
            self.set_if_current(generation, State::Downloading {
                tag: offer.tag.clone(),
                done,
                total: offer.size,
            });
        }
        if done != offer.size {
            return Err(failed());
        }
        if hex(&hash.finalize()) != offer.sha256 {
            return Err("The downloaded game did not match its checksum.".into());
        }
        if !is_arm64_elf(&head) {
            return Err("The downloaded file is not an Android ARM64 library.".into());
        }
        out.sync_all()
            .map_err(|e| format!("Could not save the game: {e}"))?;
        Ok(())
    }
}

/// The downloaded build's tag, else the packaged one's.
pub fn installed_tag(root: &Path) -> Option<String> {
    current_file(root)
        .and_then(|f| f.strip_suffix(".so").map(str::to_owned))
        .or_else(|| bundled_tag().map(str::to_owned))
}

/// `current.txt`'s file name, when it names a library that is there.
fn current_file(root: &Path) -> Option<String> {
    let dir = root.join(DIR);
    let name = fs::read_to_string(dir.join(CURRENT)).ok()?;
    let name = name.trim();
    (valid_file_name(name) && dir.join(name).is_file()).then(|| name.to_owned())
}

/// What Java accepts too: a plain `<tag>.so`, no path.
fn valid_file_name(name: &str) -> bool {
    name.ends_with(".so")
        && name.len() <= 128
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        && !name.starts_with('.')
}

fn remove_libraries(dir: &Path, keep: Option<&str>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".so") && Some(name.as_str()) != keep {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .build()
}

fn get_small(url: &str, accept: &str) -> Result<Vec<u8>, String> {
    let failed = || "Could not check for game updates. Try again later.".to_owned();
    let response = agent()
        .get(url)
        .set("User-Agent", "Armorizon-launcher")
        .set("Accept", accept)
        .call()
        .map_err(|_| failed())?;
    let mut body = Vec::new();
    response
        .into_reader()
        .take(MAX_REPLY + 1)
        .read_to_end(&mut body)
        .map_err(|_| failed())?;
    if body.len() as u64 > MAX_REPLY {
        return Err(failed());
    }
    Ok(body)
}

/// The newest nightly with an ARM64 library and its checksums.
fn latest(installed: Option<&str>) -> Result<(Offer, bool), String> {
    let releases = get_small(RELEASES, "application/vnd.github+json")?;
    let ((tag, size, url, sums_url, digest), newer) = pick_release(&releases, installed)
        .ok_or_else(|| "There is no Android game build in the releases yet.".to_owned())?;
    let sums = get_small(&sums_url, "application/octet-stream")?;
    let sha256 = sum_for(&String::from_utf8_lossy(&sums), LIBRARY)
        .ok_or_else(|| "The release's checksums do not list the game.".to_owned())?;
    // GitHub's own record of the file, when it gives one, must agree with the release's list.
    if digest.is_some_and(|d| d != sha256) {
        return Err("The release's checksums do not agree.".into());
    }
    Ok((Offer {
        tag,
        size,
        url,
        sha256,
    }, newer))
}

type Picked = (String, u64, String, String, Option<String>);

fn pick_release(body: &[u8], installed: Option<&str>) -> Option<(Picked, bool)> {
    let releases: serde_json::Value = serde_json::from_slice(body).ok()?;
    let releases = releases.as_array()?;
    let order = |release: &serde_json::Value| {
        let published = release.get("published_at")?.as_str()?;
        // GitHub returns UTC timestamps in this fixed-width format.
        if published.len() != 20 || !published.ends_with('Z') {
            return None;
        }
        Some((published.to_owned(), release.get("id")?.as_u64()?))
    };
    let installed_order = releases.iter().filter(|release| {
        release.get("draft").and_then(|v| v.as_bool()) == Some(false)
            && release.get("tag_name").and_then(|v| v.as_str()) == installed
    }).filter_map(&order).max();
    let (picked_order, picked) = releases.iter().filter_map(|release| {
        if release.get("draft").and_then(|v| v.as_bool()) != Some(false) {
            return None;
        }
        let order = order(release)?;
        let tag = release.get("tag_name")?.as_str()?;
        if !tag.starts_with(TAG_PREFIX) || !valid_file_name(&format!("{tag}.so")) {
            return None;
        }
        let assets = release.get("assets")?.as_array()?;
        let asset = |name: &str| {
            assets.iter().find(|a| {
                a.get("name").and_then(|v| v.as_str()) == Some(name)
                    && a.get("state").and_then(|v| v.as_str()) == Some("uploaded")
            })
        };
        let url_of = |a: &serde_json::Value| {
            let url = a.get("browser_download_url")?.as_str()?;
            url.starts_with(DOWNLOADS).then(|| url.to_owned())
        };
        let lib = asset(LIBRARY)?;
        let size = lib.get("size")?.as_u64().filter(|&s| s > 0 && s <= MAX_LIBRARY)?;
        let digest = lib
            .get("digest")
            .and_then(|v| v.as_str())
            .and_then(|d| d.strip_prefix("sha256:"))
            .map(str::to_ascii_lowercase);
        Some((order, (tag.to_owned(), size, url_of(lib)?, url_of(asset(SUMS)?)?, digest)))
    }).max_by(|a, b| a.0.cmp(&b.0))?;
    Some((picked, installed_order.is_some_and(|order| picked_order > order)))
}

/// `sha256sum` output: `<64 hex>  <name>` (or ` *<name>`).
fn sum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (sum, file) = line.split_once(char::is_whitespace)?;
        let file = file.trim_start().trim_start_matches('*');
        (file == name && sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| sum.to_ascii_lowercase())
    })
}

/// Offer `latest` unless Play already starts it, or a build at least as new.
fn decide(latest: Offer, installed: Option<&str>, proven_newer: bool) -> State {
    let date = |tag: &str| tag.strip_prefix(TAG_PREFIX).and_then(|t| t.get(..10)).map(str::to_owned);
    match installed {
        Some(tag) if tag == latest.tag => State::UpToDate(latest.tag),
        Some(tag) if date(tag).is_some() && (date(tag) > date(&latest.tag)
            || (date(tag) == date(&latest.tag) && !proven_newer)) => {
            State::UpToDate(tag.to_owned())
        }
        _ => State::Available(latest),
    }
}

fn is_arm64_elf(head: &[u8]) -> bool {
    // ELF magic, 64-bit, little-endian, e_machine EM_AARCH64 (183).
    head.len() >= 20
        && head[..4] == *b"\x7fELF"
        && head[4] == 2
        && head[5] == 1
        && u16::from_le_bytes([head[18], head[19]]) == 183
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        root: PathBuf,
        updater: Updater,
        offer: Offer,
        bytes: Vec<u8>,
    }

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "armorizon-update-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let dir = root.join(DIR);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("old.so"), b"previous game").unwrap();
            fs::write(dir.join(CURRENT), b"old.so\n").unwrap();
            let mut bytes = vec![0; 24];
            bytes[..6].copy_from_slice(b"\x7fELF\x02\x01");
            bytes[18..20].copy_from_slice(&183u16.to_le_bytes());
            let offer = Offer {
                tag: "nightly-test".into(), size: bytes.len() as u64,
                url: String::new(), sha256: hex(&Sha256::digest(&bytes)),
            };
            let updater = Updater::new(root.clone());
            updater.generation.store(1, Ordering::Relaxed);
            *updater.state.lock().unwrap() = State::Downloading {
                tag: offer.tag.clone(), done: 0, total: offer.size,
            };
            Self { root, updater, offer, bytes }
        }

        fn unchanged(&self) {
            assert_eq!(current_file(&self.root).as_deref(), Some("old.so"));
            assert_eq!(fs::read(self.root.join(DIR).join("old.so")).unwrap(), b"previous game");
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.root); }
    }

    struct OnRead<F> {
        bytes: std::io::Cursor<Vec<u8>>,
        callback: Option<F>,
    }

    impl<F: FnOnce()> Read for OnRead<F> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if let Some(callback) = self.callback.take() { callback(); }
            self.bytes.read(buf)
        }
    }

    #[test]
    fn bad_size_and_checksum_keep_the_active_game() {
        for bad_size in [true, false] {
            let f = Fixture::new();
            let mut offer = f.offer.clone();
            if bad_size { offer.size += 1; } else { offer.sha256 = "0".repeat(64); }
            assert!(f.updater.fetch_reader(&f.root, &offer, 1, &f.bytes[..]).is_err());
            f.unchanged();
            assert!(!f.root.join(DIR).join("nightly-test.so").exists());
        }
    }

    #[test]
    fn cancellation_during_read_keeps_the_active_game() {
        let f = Fixture::new();
        let reader = OnRead { bytes: std::io::Cursor::new(f.bytes.clone()), callback: Some(|| f.updater.cancel()) };
        assert!(f.updater.fetch_reader(&f.root, &f.offer, 1, reader).is_err());
        f.unchanged();
    }

    #[test]
    fn bundled_during_read_invalidates_the_old_download() {
        let f = Fixture::new();
        let reader = OnRead { bytes: std::io::Cursor::new(f.bytes.clone()), callback: Some(|| f.updater.use_bundled().unwrap()) };
        assert!(f.updater.fetch_reader(&f.root, &f.offer, 1, reader).is_err());
        f.updater.set_if_current(1, State::Ready(f.offer.tag.clone()));
        assert_eq!(f.updater.state(), State::Idle);
        assert_eq!(current_file(&f.root), None);
        assert!(!f.root.join(DIR).join("nightly-test.so").exists());
    }

    #[test]
    fn repeated_download_during_read_is_ignored() {
        let f = Fixture::new();
        let reader = OnRead { bytes: std::io::Cursor::new(f.bytes.clone()), callback: Some(|| {
            f.updater.download();
            assert_eq!(f.updater.generation.load(Ordering::Relaxed), 1);
            f.unchanged();
        }) };
        f.updater.fetch_reader(&f.root, &f.offer, 1, reader).unwrap();
        assert_eq!(current_file(&f.root).as_deref(), Some("nightly-test.so"));
    }

    #[test]
    fn old_download_cannot_remove_or_overwrite_a_retry() {
        let f = Fixture::new();
        let reader = OnRead { bytes: std::io::Cursor::new(f.bytes.clone()), callback: Some(|| {
            f.updater.use_bundled().unwrap();
            f.updater.generation.store(3, Ordering::Relaxed);
            f.updater.cancel.store(false, Ordering::Relaxed);
            f.updater.fetch_reader(&f.root, &f.offer, 3, &f.bytes[..]).unwrap();
        }) };
        assert!(f.updater.fetch_reader(&f.root, &f.offer, 1, reader).is_err());
        assert_eq!(current_file(&f.root).as_deref(), Some("nightly-test.so"));
        assert_eq!(fs::read(f.root.join(DIR).join("nightly-test.so")).unwrap(), f.bytes);
    }

    #[test]
    fn verified_download_is_published_after_complete_read() {
        let f = Fixture::new();
        let reader = OnRead { bytes: std::io::Cursor::new(f.bytes.clone()), callback: Some(|| f.unchanged()) };
        f.updater.fetch_reader(&f.root, &f.offer, 1, reader).unwrap();
        assert_eq!(current_file(&f.root).as_deref(), Some("nightly-test.so"));
        assert_eq!(fs::read(f.root.join(DIR).join("nightly-test.so")).unwrap(), f.bytes);
        assert!(!f.root.join(DIR).join("old.so").exists());
    }

    fn release(tag: &str, draft: bool, with_lib: bool) -> serde_json::Value {
        let base = format!("{DOWNLOADS}{tag}/");
        let mut assets = vec![serde_json::json!({
            "name": SUMS, "state": "uploaded", "size": 452,
            "browser_download_url": format!("{base}{SUMS}"),
        })];
        if with_lib {
            assets.push(serde_json::json!({
                "name": LIBRARY, "state": "uploaded", "size": 133131392,
                "digest": "sha256:A291E488",
                "browser_download_url": format!("{base}{LIBRARY}"),
            }));
        }
        serde_json::json!({"tag_name": tag, "draft": draft, "prerelease": true, "assets": assets,
            "published_at": "2026-12-06T12:00:00Z", "id": 1})
    }

    #[test]
    fn picks_the_newest_published_nightly_with_a_library() {
        let body = serde_json::json!([
            release("nightly-2026-12-08-aaaaaaa", true, true),
            release("nightly-2026-12-07-bbbbbbb", false, false),
            release("v1.0.0", false, true),
            release("nightly-2026-12-06-b717132", false, true),
        ]);
        let ((tag, size, url, sums, digest), _) =
            pick_release(body.to_string().as_bytes(), None).unwrap();
        assert_eq!(tag, "nightly-2026-12-06-b717132");
        assert_eq!(size, 133131392);
        assert!(url.ends_with("/nightly-2026-12-06-b717132/libarmorizon.so"));
        assert!(sums.ends_with("/SHA256SUMS"));
        assert_eq!(digest.as_deref(), Some("a291e488"));
    }

    #[test]
    fn a_link_outside_the_release_downloads_is_refused() {
        let mut r = release("nightly-2026-12-06-b717132", false, true);
        r["assets"][1]["browser_download_url"] = "https://example.com/libarmorizon.so".into();
        assert!(pick_release(serde_json::json!([r]).to_string().as_bytes(), None).is_none());
    }

    #[test]
    fn checksums_are_read_from_sha256sum_output() {
        let a = "a".repeat(64);
        let text = format!("{}  other.zip\n{a} *libarmorizon.so\n", "b".repeat(64));
        assert_eq!(sum_for(&text, LIBRARY), Some(a));
        assert_eq!(sum_for("short  libarmorizon.so", LIBRARY), None);
    }

    #[test]
    fn only_a_newer_build_is_offered() {
        let offer = |tag: &str| Offer {
            tag: tag.into(),
            size: 1,
            url: String::new(),
            sha256: String::new(),
        };
        let latest = "nightly-2026-12-07-ccccccc";
        assert_eq!(decide(offer(latest), Some(latest), false), State::UpToDate(latest.into()));
        assert!(matches!(
            decide(offer(latest), Some("nightly-2026-12-06-b717132"), false),
            State::Available(_)
        ));
        assert!(matches!(decide(offer(latest), None, false), State::Available(_)));
        assert_eq!(
            decide(offer(latest), Some("nightly-2026-12-09-ddddddd"), false),
            State::UpToDate("nightly-2026-12-09-ddddddd".into())
        );
    }

    #[test]
    fn same_day_releases_are_ordered_independently_of_list_position() {
        let older = "nightly-2026-12-06-b717132";
        let newer = "nightly-2026-12-06-619ce29";
        let mut a = release(older, false, true);
        let mut b = release(newer, false, true);
        a["published_at"] = "2026-12-06T10:00:00Z".into();
        a["id"] = 200.into();
        b["published_at"] = "2026-12-06T11:00:00Z".into();
        b["id"] = 100.into();
        for releases in [vec![a.clone(), b.clone()], vec![b.clone(), a.clone()]] {
            let body = serde_json::to_vec(&releases).unwrap();
            for installed in [older, newer, "nightly-2026-12-06-unknown"] {
                let ((tag, size, url, _, _), proven_newer) =
                    pick_release(&body, Some(installed)).unwrap();
                assert_eq!(tag, newer);
                let result = decide(Offer { tag, size, url, sha256: String::new() },
                    Some(installed), proven_newer);
                if installed == older {
                    assert!(matches!(result, State::Available(_)));
                } else {
                    assert_eq!(result, State::UpToDate(installed.into()));
                }
            }
        }
        // The same tags can also be published in the opposite order.
        a["published_at"] = "2026-12-06T12:00:00Z".into();
        for releases in [vec![a.clone(), b.clone()], vec![b.clone(), a.clone()]] {
            let body = serde_json::to_vec(&releases).unwrap();
            let ((tag, size, url, _, _), proven_newer) =
                pick_release(&body, Some(newer)).unwrap();
            assert_eq!(tag, older);
            assert!(matches!(decide(Offer { tag, size, url, sha256: String::new() },
                Some(newer), proven_newer), State::Available(_)));
            let ((tag, _, _, _, _), proven_newer) = pick_release(&body, Some(older)).unwrap();
            assert_eq!(tag, older);
            assert!(!proven_newer);
        }
        // Equal publication times use the release ID as the tie-breaker.
        b["published_at"] = a["published_at"].clone();
        b["id"] = 201.into();
        let body = serde_json::to_vec(&[b, a]).unwrap();
        let ((tag, _, _, _, _), proven_newer) = pick_release(&body, Some(older)).unwrap();
        assert_eq!(tag, newer);
        assert!(proven_newer);
    }

    #[test]
    fn current_names_only_a_plain_library_that_is_there() {
        let root = std::env::temp_dir().join(format!("armorizon-game-lib-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = root.join(DIR);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(CURRENT), "../evil.so\n").unwrap();
        assert_eq!(current_file(&root), None);
        fs::write(dir.join(CURRENT), "nightly-2026-12-07-ccccccc.so\n").unwrap();
        assert_eq!(current_file(&root), None, "named but missing");
        fs::write(dir.join("nightly-2026-12-07-ccccccc.so"), b"x").unwrap();
        fs::write(dir.join("nightly-2026-12-01-old.so"), b"x").unwrap();
        assert_eq!(installed_tag(&root).as_deref(), Some("nightly-2026-12-07-ccccccc"));
        let updater = Updater::new(root.clone());
        updater.use_bundled().unwrap();
        assert_eq!(current_file(&root), None);
        assert!(!dir.join("nightly-2026-12-01-old.so").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn only_an_arm64_elf_is_kept() {
        let mut head = vec![0x7f, b'E', b'L', b'F', 2, 1, 1, 0];
        head.resize(18, 0);
        head.extend_from_slice(&183u16.to_le_bytes());
        assert!(is_arm64_elf(&head));
        head[18] = 62; // x86-64
        assert!(!is_arm64_elf(&head));
    }
}
