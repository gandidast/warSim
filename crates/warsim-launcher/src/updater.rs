use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

pub const DEFAULT_GITHUB_REPO: &str = match option_env!("WARSIM_GITHUB_REPO") {
    Some(r) if !r.is_empty() => r,
    _ => "",
};

pub const LAUNCHER_CONFIG_FILE: &str = "launcher_config.ron";
pub const INSTALLED_STATE_FILE: &str = "installed.ron";
pub const GAME_DIR_NAME: &str = "game";
pub const GAME_EXE_NAME: &str = "warsim-app.exe";
const PRESETS_REL_PATH: &str = "data/presets/custom_teams.ron";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LauncherConfig {
    pub github_repo: String,
    #[serde(default = "default_true")]
    pub auto_check_on_start: bool,
    #[serde(default = "default_true")]
    pub auto_close_on_launch: bool,
}

fn default_true() -> bool {
    true
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            github_repo: DEFAULT_GITHUB_REPO.to_string(),
            auto_check_on_start: true,
            auto_close_on_launch: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledState {
    pub version: String,
    #[serde(default)]
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub title: String,
    pub body: String,
    pub published_at: String,
    pub asset_name: String,
    pub download_url: String,
    pub asset_size: u64,
    pub expected_sha256: Option<String>,
    pub sha256_url: Option<String>,
}

#[derive(Clone, Debug)]
pub enum WorkerEvent {
    CheckSucceeded(ReleaseInfo),
    CheckFailed(String),
    DownloadProgress {
        downloaded: u64,
        total: u64,
        speed_bps: f64,
    },
    StatusText(String),
    InstallSucceeded(InstalledState),
    InstallFailed(String),
}

pub fn launcher_base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

pub fn load_config(launcher_dir: &Path) -> LauncherConfig {
    let path = launcher_dir.join(LAUNCHER_CONFIG_FILE);
    match fs::read_to_string(&path) {
        Ok(text) => ron::from_str(&text).unwrap_or_default(),
        Err(_) => LauncherConfig::default(),
    }
}

pub fn save_config(launcher_dir: &Path, cfg: &LauncherConfig) -> Result<(), String> {
    let path = launcher_dir.join(LAUNCHER_CONFIG_FILE);
    let pretty = ron::ser::PrettyConfig::new().depth_limit(3);
    let text = ron::ser::to_string_pretty(cfg, pretty)
        .map_err(|e| format!("Konfiguration konnte nicht serialisiert werden: {e}"))?;
    fs::write(&path, text)
        .map_err(|e| format!("{} konnte nicht gespeichert werden: {e}", path.display()))
}

pub fn load_installed_state(launcher_dir: &Path) -> Option<InstalledState> {
    let game_dir = launcher_dir.join(GAME_DIR_NAME);
    if !game_dir.join(GAME_EXE_NAME).exists() {
        return None;
    }
    let path = game_dir.join(INSTALLED_STATE_FILE);
    let text = fs::read_to_string(path).ok()?;
    ron::from_str(&text).ok()
}

pub fn save_installed_state(game_dir: &Path, state: &InstalledState) -> Result<(), String> {
    let path = game_dir.join(INSTALLED_STATE_FILE);
    let pretty = ron::ser::PrettyConfig::new().depth_limit(2);
    let text = ron::ser::to_string_pretty(state, pretty)
        .map_err(|e| format!("Versionsstatus konnte nicht serialisiert werden: {e}"))?;
    fs::write(&path, text)
        .map_err(|e| format!("{} konnte nicht geschrieben werden: {e}", path.display()))
}

pub fn is_valid_repo(repo: &str) -> bool {
    let r = repo.trim();
    if r.is_empty() || r.chars().any(char::is_whitespace) {
        return false;
    }
    let mut parts = r.split('/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(owner), Some(name), None) => !owner.is_empty() && !name.is_empty(),
        _ => false,
    }
}

/// Parses a semantic version tag like `v1.2.3`, `1.2.3`, or `v0.4.0-beta.1`.
pub fn parse_semver(tag: &str) -> Option<(u64, u64, u64)> {
    let trimmed = tag.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut nums = core.split('.');
    let major = nums.next()?.parse::<u64>().ok()?;
    let minor = nums.next()?.parse::<u64>().ok()?;
    let patch = nums.next().unwrap_or("0").parse::<u64>().ok()?;
    if nums.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Returns `true` if `remote` is newer than `installed` (or if nothing is installed yet).
pub fn is_newer_version(installed: Option<&str>, remote: &str) -> bool {
    let Some(inst) = installed else {
        return true;
    };
    let inst_t = inst.trim();
    let rem_t = remote.trim();
    match (parse_semver(inst_t), parse_semver(rem_t)) {
        (Some(iv), Some(rv)) => rv > iv,
        _ => inst_t.trim_start_matches(['v', 'V']) != rem_t.trim_start_matches(['v', 'V']),
    }
}

/// Extracts the first 64-character lowercase hexadecimal SHA-256 digest from text.
pub fn parse_sha256_text(text: &str) -> Option<String> {
    let cleaned = text.trim();
    let without_prefix = cleaned
        .strip_prefix("sha256:")
        .or_else(|| cleaned.strip_prefix("SHA256:"))
        .unwrap_or(cleaned);
    for token in without_prefix.split_whitespace() {
        let tok = token.trim_matches(|c: char| !c.is_ascii_hexdigit());
        if tok.len() == 64 && tok.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(tok.to_ascii_lowercase());
        }
    }
    None
}

/// Parses GitHub `/releases/latest` JSON and picks the best Windows `.zip` asset + optional SHA-256.
pub fn parse_github_release_json(json_str: &str) -> Result<ReleaseInfo, String> {
    let v: serde_json::Value = serde_json::from_str(json_str)
        .map_err(|e| format!("Ungültige GitHub-Antwort: {e}"))?;
    let tag_name = v
        .get("tag_name")
        .and_then(|s| s.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Release enthält keinen tag_name.".to_string())?
        .to_string();
    let title = v
        .get("name")
        .and_then(|s| s.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&tag_name)
        .to_string();
    let body = v
        .get("body")
        .and_then(|s| s.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let published_at = v
        .get("published_at")
        .and_then(|s| s.as_str())
        .map(|s| s.split('T').next().unwrap_or(s).to_string())
        .unwrap_or_default();

    let assets = v
        .get("assets")
        .and_then(|a| a.as_array())
        .ok_or_else(|| "Release enthält keine Dateien (assets).".to_string())?;

    let mut chosen: Option<&serde_json::Value> = None;
    for asset in assets {
        let name = asset
            .get("name")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !name.ends_with(".zip") {
            continue;
        }
        if name.contains("win") {
            chosen = Some(asset);
            break;
        }
        if chosen.is_none() {
            chosen = Some(asset);
        }
    }
    let asset = chosen
        .ok_or_else(|| "Kein Windows-.zip-Paket im neuesten GitHub-Release gefunden.".to_string())?;

    let asset_name = asset
        .get("name")
        .and_then(|s| s.as_str())
        .ok_or_else(|| "Asset hat keinen Namen.".to_string())?
        .to_string();
    let download_url = asset
        .get("browser_download_url")
        .and_then(|s| s.as_str())
        .ok_or_else(|| "Asset hat keine Download-URL.".to_string())?
        .to_string();
    let asset_size = asset.get("size").and_then(|s| s.as_u64()).unwrap_or(0);

    let mut expected_sha256 = asset
        .get("digest")
        .and_then(|s| s.as_str())
        .and_then(parse_sha256_text);

    let sha_name_exact = format!("{}.sha256", asset_name.to_ascii_lowercase());
    let mut sha256_url: Option<String> = None;
    for candidate in assets {
        let cname = candidate
            .get("name")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if cname == sha_name_exact || (cname.ends_with(".sha256") && sha256_url.is_none()) {
            sha256_url = candidate
                .get("browser_download_url")
                .and_then(|s| s.as_str())
                .map(str::to_string);
            if cname == sha_name_exact {
                break;
            }
        }
    }

    // Also allow extracting SHA-256 directly if empty & digest missing (already handled above).
    if expected_sha256.is_none() && sha256_url.is_none() {
        expected_sha256 = None;
    }

    Ok(ReleaseInfo {
        tag_name,
        title,
        body,
        published_at,
        asset_name,
        download_url,
        asset_size,
        expected_sha256,
        sha256_url,
    })
}

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(20))
        .build()
}

pub fn fetch_latest_release(repo: &str) -> Result<ReleaseInfo, String> {
    let repo = repo.trim();
    if !is_valid_repo(repo) {
        return Err(
            "Bitte ein gültiges GitHub-Repository im Format 'owner/repo' eingeben.".to_string(),
        );
    }
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let agent = http_agent();
    let resp = agent
        .get(&url)
        .set("User-Agent", "WarSim-Launcher/0.1")
        .set("Accept", "application/vnd.github+json")
        .call();
    let body = match resp {
        Ok(r) => r
            .into_string()
            .map_err(|e| format!("Antwort konnte nicht gelesen werden: {e}"))?,
        Err(ureq::Error::Status(404, _)) => {
            return Err(format!(
                "Kein öffentliches Release unter '{repo}' gefunden (Repo privat oder noch kein Release erstellt)."
            ));
        }
        Err(ureq::Error::Status(403, _)) => {
            return Err(
                "GitHub API-Limit erreicht (HTTP 403). Bitte in ein paar Minuten erneut versuchen."
                    .to_string(),
            );
        }
        Err(ureq::Error::Status(code, _)) => {
            return Err(format!("GitHub-Fehler (HTTP {code})."));
        }
        Err(ureq::Error::Transport(t)) => {
            return Err(format!("Keine Verbindung zu GitHub (Offline?): {t}"));
        }
    };

    let mut info = parse_github_release_json(&body)?;
    if info.expected_sha256.is_none()
        && let Some(ref sha_url) = info.sha256_url
    {
        if let Ok(r) = agent
            .get(sha_url)
            .set("User-Agent", "WarSim-Launcher/0.1")
            .call()
            && let Ok(text) = r.into_string()
        {
            info.expected_sha256 = parse_sha256_text(&text);
        }
    }
    Ok(info)
}

pub fn compute_file_sha256(path: &Path) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|e| format!("{} kann nicht geöffnet werden: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Lesefehler bei {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

/// Checks whether a zip archive wraps everything inside a single top-level directory.
fn detect_single_root_wrapper(archive: &mut zip::ZipArchive<File>) -> Option<String> {
    let mut top: Option<String> = None;
    let mut has_exe_at_root = false;
    for i in 0..archive.len() {
        let Ok(file) = archive.by_index(i) else {
            return None;
        };
        let Some(enclosed) = file.enclosed_name() else {
            return None;
        };
        let comps: Vec<Component<'_>> = enclosed.components().collect();
        if comps.is_empty() {
            continue;
        }
        if comps.len() == 1 {
            if let Component::Normal(name) = comps[0]
                && name.to_string_lossy().eq_ignore_ascii_case(GAME_EXE_NAME)
            {
                has_exe_at_root = true;
            }
            if !file.is_dir() {
                return None;
            }
        }
        let first = match comps[0] {
            Component::Normal(s) => s.to_string_lossy().into_owned(),
            _ => return None,
        };
        match &top {
            None => top = Some(first),
            Some(existing) if existing != &first => return None,
            Some(_) => {}
        }
    }
    if has_exe_at_root { None } else { top }
}

/// Safely extracts a `.zip` into `dest_dir` with strict Zip-Slip protection.
/// Automatically strips a single outer wrapper folder when `warsim-app.exe` is nested one level down.
pub fn extract_zip_safely(zip_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let file = File::open(zip_path)
        .map_err(|e| format!("Update-Archiv kann nicht geöffnet werden: {e}"))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("Update-Archiv ist beschädigt: {e}"))?;

    let strip_prefix = detect_single_root_wrapper(&mut archive);
    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Zielordner kann nicht erstellt werden: {e}"))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Archiv-Eintrag #{i} fehlerhaft: {e}"))?;
        let Some(enclosed) = entry.enclosed_name() else {
            return Err(format!(
                "Unsicherer Pfad im Update-Archiv blockiert: {}",
                entry.name()
            ));
        };
        let rel_path = if let Some(ref prefix) = strip_prefix {
            match enclosed.strip_prefix(prefix) {
                Ok(p) => p.to_path_buf(),
                Err(_) => continue,
            }
        } else {
            enclosed
        };
        if rel_path.as_os_str().is_empty() {
            continue;
        }
        let out_path = dest_dir.join(rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|e| format!("Ordner {} fehlgeschlagen: {e}", out_path.display()))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Ordner {} fehlgeschlagen: {e}", parent.display()))?;
            }
            let mut outfile = File::create(&out_path)
                .map_err(|e| format!("Datei {} kann nicht erstellt werden: {e}", out_path.display()))?;
            io::copy(&mut entry, &mut outfile)
                .map_err(|e| format!("Entpacken von {} fehlgeschlagen: {e}", out_path.display()))?;
        }
    }
    Ok(())
}

fn ensure_game_exe_unlocked(game_dir: &Path) -> Result<(), String> {
    let exe = game_dir.join(GAME_EXE_NAME);
    if !exe.exists() {
        return Ok(());
    }
    match fs::OpenOptions::new().write(true).open(&exe) {
        Ok(_) => Ok(()),
        Err(_) => Err(
            "Bitte zuerst das laufende WarSim-Fenster schließen und dann erneut aktualisieren!"
                .to_string(),
        ),
    }
}

pub fn install_from_zip(
    zip_path: &Path,
    launcher_dir: &Path,
    release: &ReleaseInfo,
    progress_cb: impl Fn(&str),
) -> Result<InstalledState, String> {
    progress_cb("Prüfe SHA-256 Prüfsumme…");
    let actual_sha = compute_file_sha256(zip_path)?;
    if let Some(ref expected) = release.expected_sha256 {
        let exp_low = expected.trim().to_ascii_lowercase();
        if actual_sha != exp_low {
            return Err(format!(
                "SHA-256 Prüfsumme stimmt nicht überein!\nErwartet: {exp_low}\nErhalten: {actual_sha}"
            ));
        }
    }

    let game_dir = launcher_dir.join(GAME_DIR_NAME);
    ensure_game_exe_unlocked(&game_dir)?;

    let staging_dir = launcher_dir.join("game_staging");
    let backup_dir = launcher_dir.join("game_backup");
    if staging_dir.exists() {
        fs::remove_dir_all(&staging_dir)
            .map_err(|e| format!("Alter Staging-Ordner nicht löschbar: {e}"))?;
    }
    if backup_dir.exists() {
        fs::remove_dir_all(&backup_dir)
            .map_err(|e| format!("Alter Backup-Ordner nicht löschbar: {e}"))?;
    }

    progress_cb("Entpacke Update-Paket…");
    if let Err(e) = extract_zip_safely(zip_path, &staging_dir) {
        let _ = fs::remove_dir_all(&staging_dir);
        return Err(e);
    }

    if !staging_dir.join(GAME_EXE_NAME).exists() {
        let _ = fs::remove_dir_all(&staging_dir);
        return Err(format!(
            "Das Update-Archiv enthält keine '{GAME_EXE_NAME}'."
        ));
    }

    // Preserve user custom team presets across updates.
    let old_presets = game_dir.join(PRESETS_REL_PATH);
    if old_presets.exists() {
        let dst = staging_dir.join(PRESETS_REL_PATH);
        if let Some(parent) = dst.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::copy(&old_presets, &dst);
    }

    progress_cb("Installiere neue Version…");
    let had_old = game_dir.exists();
    if had_old {
        if let Err(e) = fs::rename(&game_dir, &backup_dir) {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(format!(
                "Alte Installation ist noch gesperrt (läuft WarSim noch?): {e}"
            ));
        }
    }

    if let Err(e) = fs::rename(&staging_dir, &game_dir) {
        if had_old && backup_dir.exists() {
            let _ = fs::rename(&backup_dir, &game_dir);
        }
        let _ = fs::remove_dir_all(&staging_dir);
        return Err(format!("Neue Installation konnte nicht aktiviert werden: {e}"));
    }

    let state = InstalledState {
        version: release.tag_name.clone(),
        sha256: Some(actual_sha),
    };
    if let Err(e) = save_installed_state(&game_dir, &state) {
        return Err(e);
    }

    if backup_dir.exists() {
        let _ = fs::remove_dir_all(&backup_dir);
    }
    Ok(state)
}

pub fn download_and_install(
    release: &ReleaseInfo,
    launcher_dir: &Path,
    tx: &Sender<WorkerEvent>,
) -> Result<InstalledState, String> {
    let part_path = launcher_dir.join("warsim_update.zip.part");
    let _ = fs::create_dir_all(launcher_dir);
    let _ = fs::remove_file(&part_path);

    let agent = http_agent();
    let resp = agent
        .get(&release.download_url)
        .set("User-Agent", "WarSim-Launcher/0.1")
        .call()
        .map_err(|e| format!("Download fehlgeschlagen: {e}"))?;

    let header_len = resp
        .header("Content-Length")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let total = if header_len > 0 {
        header_len
    } else {
        release.asset_size
    };

    let mut reader = resp.into_reader();
    let mut out = File::create(&part_path)
        .map_err(|e| format!("Temporäre Datei kann nicht erstellt werden: {e}"))?;

    let mut buf = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let started = Instant::now();
    let mut last_emit = Instant::now();
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Download unterbrochen: {e}"))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])
            .map_err(|e| format!("Schreibfehler beim Download: {e}"))?;
        downloaded += n as u64;
        if last_emit.elapsed() >= Duration::from_millis(90) {
            let secs = started.elapsed().as_secs_f64().max(0.05);
            let _ = tx.send(WorkerEvent::DownloadProgress {
                downloaded,
                total,
                speed_bps: downloaded as f64 / secs,
            });
            last_emit = Instant::now();
        }
    }
    let _ = out.flush();
    drop(out);

    let secs = started.elapsed().as_secs_f64().max(0.05);
    let _ = tx.send(WorkerEvent::DownloadProgress {
        downloaded,
        total: total.max(downloaded),
        speed_bps: downloaded as f64 / secs,
    });

    let res = install_from_zip(&part_path, launcher_dir, release, |msg| {
        let _ = tx.send(WorkerEvent::StatusText(msg.to_string()));
    });
    let _ = fs::remove_file(&part_path);
    res
}

pub fn launch_game(launcher_dir: &Path) -> Result<(), String> {
    let game_dir = launcher_dir.join(GAME_DIR_NAME);
    let exe = game_dir.join(GAME_EXE_NAME);
    if !exe.exists() {
        return Err(format!(
            "Spiel nicht gefunden ({}). Bitte zuerst installieren!",
            exe.display()
        ));
    }
    Command::new(&exe)
        .current_dir(&game_dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("WarSim konnte nicht gestartet werden: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("warsim_launcher_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn semver_parse_and_compare() {
        assert_eq!(parse_semver("v0.2.3"), Some((0, 2, 3)));
        assert_eq!(parse_semver("1.10.0-beta.1"), Some((1, 10, 0)));
        assert_eq!(parse_semver("2.5"), Some((2, 5, 0)));
        assert_eq!(parse_semver("invalid"), None);

        assert!(is_newer_version(None, "v0.1.0"));
        assert!(is_newer_version(Some("v0.1.0"), "v0.2.0"));
        assert!(is_newer_version(Some("0.2.0"), "v0.2.1"));
        assert!(is_newer_version(Some("v0.9.9"), "v1.0.0"));
        assert!(!is_newer_version(Some("v0.2.0"), "v0.2.0"));
        assert!(!is_newer_version(Some("v0.3.0"), "v0.2.9"));
    }

    #[test]
    fn parse_github_release_picks_windows_zip_and_sha256() {
        let sample = r#"{
            "tag_name": "v0.2.0",
            "name": "WarSim v0.2.0",
            "body": "- LAN-Update\n- Bugfixes",
            "published_at": "2026-12-26T12:00:00Z",
            "assets": [
                {
                    "name": "warsim-v0.2.0-linux.tar.gz",
                    "browser_download_url": "https://example.com/linux.tar.gz",
                    "size": 100
                },
                {
                    "name": "warsim-v0.2.0-win64.zip",
                    "browser_download_url": "https://example.com/warsim-win64.zip",
                    "size": 24500000,
                    "digest": "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                },
                {
                    "name": "warsim-v0.2.0-win64.zip.sha256",
                    "browser_download_url": "https://example.com/warsim-win64.zip.sha256",
                    "size": 90
                }
            ]
        }"#;
        let info = parse_github_release_json(sample).expect("parse ok");
        assert_eq!(info.tag_name, "v0.2.0");
        assert_eq!(info.published_at, "2026-12-26");
        assert_eq!(info.asset_name, "warsim-v0.2.0-win64.zip");
        assert_eq!(info.asset_size, 24500000);
        assert_eq!(
            info.expected_sha256.as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(
            info.sha256_url.as_deref(),
            Some("https://example.com/warsim-win64.zip.sha256")
        );
        assert_eq!(
            parse_sha256_text("ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef0123456789  warsim.zip"),
            Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789".to_string())
        );
    }

    #[test]
    fn install_from_zip_verifies_sha256_preserves_custom_presets_and_blocks_zip_slip() {
        let dir = make_temp_dir("install");
        let game_dir = dir.join(GAME_DIR_NAME);
        let old_presets = game_dir.join(PRESETS_REL_PATH);
        fs::create_dir_all(old_presets.parent().unwrap()).unwrap();
        fs::write(&old_presets, "CUSTOM_PRESET_KEEP").unwrap();
        fs::write(game_dir.join(GAME_EXE_NAME), b"old-exe").unwrap();

        // Build a valid nested-wrapper zip.
        let good_zip = dir.join("good.zip");
        {
            let f = File::create(&good_zip).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("warsim-pkg/warsim-app.exe", opts).unwrap();
            zw.write_all(b"new-exe-binary").unwrap();
            zw.start_file("warsim-pkg/data/nations/germany.ron", opts)
                .unwrap();
            zw.write_all(b"deu").unwrap();
            zw.finish().unwrap();
        }
        let good_sha = compute_file_sha256(&good_zip).unwrap();

        // Wrong SHA-256 must fail without touching existing install.
        let bad_rel = ReleaseInfo {
            tag_name: "v0.2.0".into(),
            title: "v0.2.0".into(),
            body: String::new(),
            published_at: String::new(),
            asset_name: "good.zip".into(),
            download_url: String::new(),
            asset_size: 0,
            expected_sha256: Some("0".repeat(64)),
            sha256_url: None,
        };
        assert!(install_from_zip(&good_zip, &dir, &bad_rel, |_| {}).is_err());
        assert_eq!(fs::read(game_dir.join(GAME_EXE_NAME)).unwrap(), b"old-exe");

        // Valid SHA-256 installs cleanly and preserves custom_teams.ron.
        let good_rel = ReleaseInfo {
            expected_sha256: Some(good_sha.clone()),
            ..bad_rel
        };
        let state = install_from_zip(&good_zip, &dir, &good_rel, |_| {}).expect("install ok");
        assert_eq!(state.version, "v0.2.0");
        assert_eq!(state.sha256.as_deref(), Some(good_sha.as_str()));
        assert_eq!(
            fs::read(game_dir.join(GAME_EXE_NAME)).unwrap(),
            b"new-exe-binary"
        );
        assert_eq!(
            fs::read_to_string(game_dir.join(PRESETS_REL_PATH)).unwrap(),
            "CUSTOM_PRESET_KEEP"
        );
        assert_eq!(
            fs::read_to_string(game_dir.join("data/nations/germany.ron")).unwrap(),
            "deu"
        );

        // Zip-Slip path must be rejected cleanly.
        let slip_zip = dir.join("slip.zip");
        {
            let f = File::create(&slip_zip).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("../evil.txt", opts).unwrap();
            zw.write_all(b"boom").unwrap();
            zw.finish().unwrap();
        }
        let slip_dest = dir.join("slip_out");
        assert!(extract_zip_safely(&slip_zip, &slip_dest).is_err());
        assert!(!dir.join("evil.txt").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn launcher_config_and_installed_state_roundtrip() {
        let dir = make_temp_dir("cfg");
        let cfg = LauncherConfig {
            github_repo: "fabian/warSim".to_string(),
            auto_check_on_start: false,
            auto_close_on_launch: true,
        };
        save_config(&dir, &cfg).unwrap();
        let loaded = load_config(&dir);
        assert_eq!(loaded.github_repo, "fabian/warSim");
        assert!(!loaded.auto_check_on_start);
        assert!(loaded.auto_close_on_launch);

        let game_dir = dir.join(GAME_DIR_NAME);
        fs::create_dir_all(&game_dir).unwrap();
        fs::write(game_dir.join(GAME_EXE_NAME), b"exe").unwrap();
        let state = InstalledState {
            version: "v0.3.1".into(),
            sha256: Some("abc".into()),
        };
        save_installed_state(&game_dir, &state).unwrap();
        assert_eq!(load_installed_state(&dir), Some(state));

        let _ = fs::remove_dir_all(&dir);
    }
}
