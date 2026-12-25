//! Updating Snag itself.
//!
//! How an update should be applied depends entirely on how Snag was installed.
//! A copy managed by Scoop must be left alone and updated through Scoop, or the
//! two fight over the same files. An installed copy is best handed back to its
//! own installer. A Linux package belongs to the package manager that put it
//! there: a .deb, .rpm or Flatpak update is downloaded and handed over with
//! the one command that installs it, and the AUR and the Snap Store update
//! their own copies. Only a portable or loose binary is ours to replace
//! directly.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

const REPO: &str = "EmreO33/snag";
const LATEST_RELEASE_API: &str = "https://api.github.com/repos/EmreO33/snag/releases/latest";

/// How this copy of Snag got onto the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
// The Linux package kinds are only ever detected on Linux.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub enum InstallKind {
    /// Managed by Scoop: hands off, tell the user the command.
    Scoop,
    /// Put here by the Inno installer, which is what should upgrade it.
    Installed,
    /// Running from an AppImage. The executable we see lives inside a
    /// read-only mount, so the file to replace is the .AppImage itself.
    AppImage,
    /// Installed from the .deb: dpkg owns the file, and root is needed to
    /// replace it, so an update is downloaded and handed to apt.
    Deb,
    /// Installed from the .rpm, likewise, handed to dnf or zypper.
    Rpm,
    /// Installed from the AUR: pacman owns it, and the AUR helper updates it.
    Aur,
    /// A Flatpak, from the bundle on the releases page: an update is the
    /// next bundle, downloaded and handed to flatpak.
    Flatpak,
    /// Installed from the Snap Store, which updates it.
    Snap,
    /// A portable copy or a loose binary: safe to replace in place.
    Portable,
}

impl InstallKind {
    pub fn label(&self) -> &'static str {
        match self {
            InstallKind::Scoop => "installed through scoop",
            InstallKind::Installed => "installed with the windows installer",
            InstallKind::AppImage => "running as an appimage",
            InstallKind::Deb => "installed from the .deb package",
            InstallKind::Rpm => "installed from the .rpm package",
            InstallKind::Aur => "installed from the aur",
            InstallKind::Flatpak => "installed as a flatpak",
            InstallKind::Snap => "installed from the snap store",
            InstallKind::Portable => "portable or standalone binary",
        }
    }

    /// How an update will be applied for this kind of install.
    pub fn update_note(&self) -> &'static str {
        match self {
            InstallKind::Scoop => "this copy is managed by scoop, so it updates with 'scoop update snag' rather than replacing itself.",
            InstallKind::Installed => "this copy was installed with the windows installer. an update installs itself quietly and snag restarts: no wizard, nothing to click through.",
            InstallKind::AppImage => "this appimage replaces itself in place. the previous one is kept alongside until the next launch.",
            InstallKind::Deb => "the package manager owns this copy, so snag does not replace it. an update downloads the new .deb to your downloads folder and gives you the one command that installs it.",
            InstallKind::Rpm => "the package manager owns this copy, so snag does not replace it. an update downloads the new .rpm to your downloads folder and gives you the one command that installs it.",
            InstallKind::Aur => "pacman owns this copy, so it updates with the rest of the system, through your aur helper.",
            InstallKind::Flatpak => "flatpak owns this copy, so snag does not replace it. an update downloads the new bundle to your downloads folder and gives you the one command that installs it.",
            InstallKind::Snap => "snaps update themselves in the background. to get it right away, refresh it by hand.",
            InstallKind::Portable => "this copy replaces its own binary in place. the previous one is kept alongside until the next launch.",
        }
    }
}

impl InstallKind {
    /// The command that updates a copy something else is in charge of, for
    /// the updates screen to hand over. None when Snag applies the update.
    pub fn managed_command(&self) -> Option<&'static str> {
        match self {
            InstallKind::Scoop => Some("scoop update snag"),
            InstallKind::Aur => Some("yay -Syu"),
            InstallKind::Snap => Some("sudo snap refresh snag"),
            _ => None,
        }
    }
}

pub fn detect_install_kind() -> InstallKind {
    // An AppImage runs from a read-only mount and exports the path of the
    // actual .AppImage file, which is the thing an update has to replace.
    if appimage_path().is_some() {
        return InstallKind::AppImage;
    }

    let exe = std::env::current_exe().unwrap_or_default();
    let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();

    // Scoop lays apps out as <root>\apps\<name>\<version>\, so match on that
    // rather than on the user's chosen scoop root.
    let lowered = exe.to_string_lossy().to_lowercase().replace('/', "\\");
    if lowered.contains("\\scoop\\apps\\") {
        return InstallKind::Scoop;
    }

    // The Inno installer leaves its uninstaller beside the executable.
    if dir.join("unins000.exe").is_file() {
        return InstallKind::Installed;
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(kind) = linux_package_kind(&exe) {
        return kind;
    }

    InstallKind::Portable
}

/// Which Linux package, if any, this copy came out of.
#[cfg(all(unix, not(target_os = "macos")))]
fn linux_package_kind(exe: &Path) -> Option<InstallKind> {
    // Both sandboxes say so in the environment they start the app in.
    if std::env::var_os("FLATPAK_ID").is_some() || Path::new("/.flatpak-info").exists() {
        return Some(InstallKind::Flatpak);
    }
    if std::env::var_os("SNAP").is_some() {
        return Some(InstallKind::Snap);
    }
    // Packages install under /usr. A copy anywhere else was put there by
    // hand, and is the user's to replace.
    if !exe.starts_with("/usr") && !exe.starts_with("/opt") {
        return None;
    }
    // Whichever package manager owns the file, since that is the one that
    // would object to it changing under it. This runs before the window
    // opens, so dpkg's and pacman's own file lists are read directly rather
    // than starting their tools; rpm's database can only be asked through
    // rpm, so it is, but only where there is one.
    let path = exe.display().to_string();
    let lists = |file: &Path| {
        std::fs::read_to_string(file).is_ok_and(|text| {
            text.lines()
                .any(|l| l.trim_end_matches('/') == path || format!("/{l}") == path)
        })
    };
    let dpkg = Path::new("/var/lib/dpkg/info");
    if ["snag.list", "snag:amd64.list", "snag:arm64.list"]
        .iter()
        .any(|name| lists(&dpkg.join(name)))
    {
        return Some(InstallKind::Deb);
    }
    // pacman keeps one folder per installed package, its files listed
    // without the leading slash.
    let aur = std::fs::read_dir("/var/lib/pacman/local")
        .ok()
        .and_then(|dir| {
            dir.flatten()
                .find(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with("snag-downloader-bin-")
                })
                .map(|e| e.path().join("files"))
        });
    if aur.is_some_and(|files| lists(&files)) {
        return Some(InstallKind::Aur);
    }
    let rpm_db = ["/var/lib/rpm", "/usr/lib/sysimage/rpm"]
        .iter()
        .any(|d| Path::new(d).is_dir());
    if rpm_db && crate::util::run_capture("rpm", &["-qf", &path]).is_ok() {
        return Some(InstallKind::Rpm);
    }
    None
}

/// The command that installs a downloaded package file, for the package
/// manager on this machine.
fn package_install_command(kind: InstallKind, file: &Path) -> String {
    let file = file.display();
    match kind {
        InstallKind::Deb => format!("sudo apt install \"{file}\""),
        InstallKind::Flatpak => format!("flatpak install --user \"{file}\""),
        _ if crate::util::run_capture("dnf", &["--version"]).is_ok() => {
            format!("sudo dnf install \"{file}\"")
        }
        _ if crate::util::run_capture("zypper", &["--version"]).is_ok() => {
            format!("sudo zypper install \"{file}\"")
        }
        _ => format!("sudo rpm -U \"{file}\""),
    }
}

/// The .AppImage this process was launched from, if it was.
pub fn appimage_path() -> Option<PathBuf> {
    let raw = std::env::var_os("APPIMAGE")?;
    let path = PathBuf::from(raw);
    path.is_file().then_some(path)
}

/// The release asset that matches this platform's bare binary.
pub fn binary_asset_name() -> &'static str {
    if cfg!(windows) {
        "snag-windows-x86_64.exe"
    } else if cfg!(target_os = "macos") {
        "snag-macos-aarch64"
    } else {
        "snag-linux-x86_64"
    }
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn releases_url() -> String {
    format!("https://github.com/{REPO}/releases/latest")
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum SelfUpdateState {
    #[default]
    Unknown,
    Checking,
    UpToDate,
    Available {
        latest: String,
    },
    Downloading {
        got: u64,
        total: u64,
    },
    /// The new binary is in place; Snag has to be restarted to run it.
    RestartRequired,
    /// The installer is waiting for Snag to close so it can replace it, and
    /// will start Snag again afterwards.
    HandedOff,
    /// A .deb or .rpm is downloaded and checked, and this is the command
    /// that installs it. Root is needed for that, which Snag does not ask for.
    PackageReady {
        path: PathBuf,
        command: String,
    },
    Error(String),
}

impl SelfUpdateState {
    pub fn busy(&self) -> bool {
        matches!(
            self,
            SelfUpdateState::Checking | SelfUpdateState::Downloading { .. }
        )
    }
    /// Take the update on offer: which version to fetch, with the state
    /// already counting as downloading. The download's own thread first
    /// reports when data arrives, which takes seconds on a slow connection.
    /// Until then the button stayed live, and a second press started a second
    /// download, the two of them pulling the progress bar back and forth.
    pub fn begin_download(&mut self) -> Option<String> {
        let SelfUpdateState::Available { latest } = self else {
            return None;
        };
        let latest = std::mem::take(latest);
        *self = SelfUpdateState::Downloading { got: 0, total: 0 };
        Some(latest)
    }

    pub fn fraction(&self) -> Option<f32> {
        match self {
            SelfUpdateState::Downloading { got, total } if *total > 0 => {
                Some((*got as f32 / *total as f32).clamp(0.0, 1.0))
            }
            _ => None,
        }
    }
}

#[derive(Debug)]
pub enum SelfUpdateEvent {
    State(SelfUpdateState),
    Log(String),
}

/// Ask GitHub for the newest release tag.
fn latest_version() -> Result<String, String> {
    let resp =
        crate::net::get(LATEST_RELEASE_API).map_err(|e| format!("could not reach github: {e}"))?;

    let json: serde_json::Value = resp
        .into_json()
        .map_err(|e| format!("unexpected response from github: {e}"))?;

    json.get("tag_name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim_start_matches('v').to_string())
        .ok_or_else(|| "github response had no release tag".to_string())
}

fn asset_url(version: &str, asset: &str) -> String {
    format!("https://github.com/{REPO}/releases/download/v{version}/{asset}")
}

/// The published SHA-256 of `asset`, from the release's checksum file.
fn published_hash(version: &str, asset: &str) -> Option<String> {
    let resp = crate::net::get(&asset_url(version, "SHA256SUMS.txt")).ok()?;
    let body = resp.into_string().ok()?;
    crate::installer::sha256_for(&body, asset)
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    // A small, self-contained SHA-256 so updating does not pull in a crypto
    // dependency for one hash.
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let mut msg = bytes.to_vec();
    let bit_len = (bytes.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(v);
        }
    }

    h.iter().map(|w| format!("{w:08x}")).collect()
}

/// Download a release asset into memory, reporting progress as it goes.
fn download(url: &str, tx: &Sender<SelfUpdateEvent>) -> Result<Vec<u8>, String> {
    let resp =
        crate::net::download(url).map_err(|e| format!("could not download the update: {e}"))?;
    let total = crate::net::declared_length(&resp);

    let mut reader = resp.into_reader();
    let mut out: Vec<u8> = Vec::with_capacity(total.min(crate::net::MAX_RESERVE) as usize);
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("download interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        let _ = tx.send(SelfUpdateEvent::State(SelfUpdateState::Downloading {
            got: out.len() as u64,
            total,
        }));
    }

    if out.is_empty() {
        return Err("github returned an empty file".into());
    }
    Ok(out)
}

/// The path a replaced binary is parked at until the next launch.
pub fn stale_binary_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(PathBuf::from(format!("{}.old", exe.display())))
}

/// Remove the previous binary left behind by an earlier self-update.
pub fn clean_stale_binary() {
    if let Some(old) = stale_binary_path() {
        if old.exists() {
            let _ = std::fs::remove_file(old);
        }
    }
}

/// Swap the running executable for `bytes`, keeping the old one until restart.
fn replace_self(bytes: &[u8]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot locate snag: {e}"))?;
    replace_binary(&exe, bytes)
}

/// The file dance behind a self-update, split out from `replace_self` so it can
/// be exercised against an ordinary file rather than the running process.
fn replace_binary(exe: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = exe
        .parent()
        .ok_or_else(|| "snag is not in a directory".to_string())?;

    // Stage in the same directory so the final move is a rename, not a copy
    // across volumes.
    let staged = dir.join("snag-update.part");
    {
        let mut f = std::fs::File::create(&staged)
            .map_err(|e| format!("could not write next to snag: {e}"))?;
        f.write_all(bytes)
            .map_err(|e| format!("could not write the update: {e}"))?;
        f.flush().map_err(|e| e.to_string())?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755));
    }

    // A running executable cannot be deleted on Windows, but it can be renamed,
    // which is what makes replacing ourselves possible at all.
    let old = PathBuf::from(format!("{}.old", exe.display()));
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old)
        .map_err(|e| format!("could not move the running snag aside: {e}"))?;

    if let Err(e) = std::fs::rename(&staged, exe) {
        // Put the working binary back rather than leaving nothing behind.
        let _ = std::fs::rename(&old, exe);
        let _ = std::fs::remove_file(&staged);
        return Err(format!("could not put the new snag in place: {e}"));
    }

    Ok(())
}

/// Check GitHub for a newer Snag.
pub fn check(tx: Sender<SelfUpdateEvent>, repaint: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let _ = tx.send(SelfUpdateEvent::State(SelfUpdateState::Checking));
        repaint();

        let state = match latest_version() {
            Ok(latest) => {
                if crate::util::version_is_newer(&latest, current_version()) {
                    SelfUpdateState::Available { latest }
                } else {
                    SelfUpdateState::UpToDate
                }
            }
            Err(e) => SelfUpdateState::Error(e),
        };
        let _ = tx.send(SelfUpdateEvent::State(state));
        repaint();
    });
}

/// Download and apply an update, in whichever way suits how Snag was installed.
pub fn install(
    version: String,
    kind: InstallKind,
    tx: Sender<SelfUpdateEvent>,
    repaint: impl Fn() + Send + 'static,
) {
    std::thread::spawn(move || {
        let asset = match kind {
            InstallKind::Installed => format!("Snag-{version}-windows-setup.exe"),
            InstallKind::AppImage => format!("Snag-{version}-x86_64.AppImage"),
            InstallKind::Deb => format!("snag_{version}_amd64.deb"),
            InstallKind::Rpm => format!("snag-{version}-1.x86_64.rpm"),
            InstallKind::Flatpak => format!("Snag-{version}-x86_64.flatpak"),
            _ => binary_asset_name().to_string(),
        };
        let url = asset_url(&version, &asset);
        let _ = tx.send(SelfUpdateEvent::Log(format!("downloading {asset}")));

        let bytes = match download(&url, &tx) {
            Ok(b) => b,
            Err(e) => {
                let _ = tx.send(SelfUpdateEvent::State(SelfUpdateState::Error(e)));
                repaint();
                return;
            }
        };

        // Verify against the release's own checksum file.
        match published_hash(&version, &asset) {
            Some(expected) => {
                let actual = sha256_hex(&bytes);
                if actual != expected {
                    let _ = tx.send(SelfUpdateEvent::State(SelfUpdateState::Error(
                        "the download did not match the published checksum, so it was discarded"
                            .into(),
                    )));
                    repaint();
                    return;
                }
                let _ = tx.send(SelfUpdateEvent::Log("checksum verified".into()));
            }
            None => {
                // Every release publishes SHA256SUMS.txt, so not getting it
                // means something is wrong between here and GitHub. An
                // update that cannot be checked is not installed.
                let _ = tx.send(SelfUpdateEvent::State(SelfUpdateState::Error(
                    "could not fetch the release's checksums to check the download, so it was not installed. try again later"
                        .into(),
                )));
                repaint();
                return;
            }
        }

        let state = match kind {
            InstallKind::Installed => {
                // Hand the update to the installer, quietly, and step aside.
                let tmp = std::env::temp_dir().join(&asset);
                match std::fs::write(&tmp, &bytes) {
                    Ok(()) => match run_installer_quietly(&tmp) {
                        Ok(()) => SelfUpdateState::HandedOff,
                        Err(e) => SelfUpdateState::Error(e),
                    },
                    Err(e) => SelfUpdateState::Error(format!("could not save the installer: {e}")),
                }
            }
            InstallKind::AppImage => match appimage_path() {
                // Replace the .AppImage on disk, not the binary inside its
                // read-only mount.
                Some(path) => match replace_binary(&path, &bytes) {
                    Ok(()) => SelfUpdateState::RestartRequired,
                    Err(e) => SelfUpdateState::Error(e),
                },
                None => SelfUpdateState::Error("could not find this appimage on disk".into()),
            },
            InstallKind::Deb | InstallKind::Rpm | InstallKind::Flatpak => {
                // Somewhere the user will find it again, rather than a temp
                // folder that is gone after a reboot.
                let dir = crate::util::default_download_dir();
                let path = dir.join(&asset);
                match std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, &bytes)) {
                    Ok(()) => SelfUpdateState::PackageReady {
                        command: package_install_command(kind, &path),
                        path,
                    },
                    Err(e) => SelfUpdateState::Error(format!("could not save the package: {e}")),
                }
            }
            // Updated by whatever installed them; the button is not offered.
            InstallKind::Scoop | InstallKind::Aur | InstallKind::Snap => {
                SelfUpdateState::Error("this copy is updated by the package manager".into())
            }
            _ => match replace_self(&bytes) {
                Ok(()) => SelfUpdateState::RestartRequired,
                Err(e) => SelfUpdateState::Error(e),
            },
        };

        let _ = tx.send(SelfUpdateEvent::State(state));
        repaint();
    });
}

/// Run the downloaded installer without a wizard, then start Snag again.
///
/// The installer cannot replace a running Snag, and Snag cannot wait for the
/// installer and then start itself, because by then it will have been
/// replaced. So a small script does the waiting: it watches for this process
/// to go, installs, and launches what it installed.
///
/// If the quiet install refuses (a per-machine install needs administrator,
/// and this copy may not be running as one), the script falls back to showing
/// the installer the old way rather than leaving the user with a closed Snag
/// and no explanation.
#[cfg(windows)]
fn run_installer_quietly(installer: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("could not find this snag: {e}"))?;
    let dir = exe
        .parent()
        .ok_or_else(|| "this snag has no folder".to_string())?;
    // The waiting is done by asking whether snag.exe can be written to yet,
    // rather than by watching for a process id: Windows hands ids out again,
    // and waiting on one that something else has taken waits forever.
    // `timeout` needs a console and this script has none, so ping does the
    // sleeping. The count is a ceiling, not a schedule: if snag somehow
    // never lets go, the install is attempted anyway and says so.
    let quiet = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-";
    let script = format!(
        r#"@echo off
set /a tries=0
:wait
set /a tries+=1
if %tries% gtr 120 goto install
2>nul (>>"{exe}" (call )) || (ping -n 2 127.0.0.1 >nul & goto wait)

:install
"{installer}" {quiet} /DIR="{dir}"
if not errorlevel 1 goto done

rem Refused. That means permission, so ask for it once, quietly.
powershell -NoProfile -WindowStyle Hidden -Command "$p = Start-Process -FilePath '{installer}' -ArgumentList '{quiet}','/DIR=\"{dir}\"' -Verb RunAs -Wait -PassThru; exit $p.ExitCode"
if not errorlevel 1 goto done

rem Still no. Show the installer rather than leave the user with a closed
rem snag and no idea why.
"{installer}"

:done
start "" "{exe}"
rem Leaving no script behind. Written this way because a batch file that
rem simply deletes itself makes cmd complain that it has gone missing.
(goto) 2>nul & del "%~f0"
"#,
        quiet = quiet,
        installer = installer.display(),
        dir = dir.display(),
        exe = exe.display(),
    )
    // Batch files are happier with the line endings the shell expects.
    .replace('\n', "\r\n");

    let script_path = std::env::temp_dir().join("snag-update.cmd");
    std::fs::write(&script_path, script)
        .map_err(|e| format!("could not write the update script: {e}"))?;

    // A per-user install (the default) can be replaced by this process as
    // it stands. A machine-wide one cannot, and asking the shell to elevate
    // is the difference between one permission prompt and a whole wizard.
    if !needs_admin(dir) {
        crate::util::command("cmd")
            .arg("/c")
            .arg(&script_path)
            .spawn()
            .map_err(|e| format!("could not start the update: {e}"))?;
    } else {
        run_elevated("cmd", &format!("/c \"{}\"", script_path.display()))?;
    }
    Ok(())
}

/// The uninstall entry the Windows installer writes, whose location says
/// whether this copy was installed for everyone or just for this user.
#[cfg(windows)]
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{CF8CC397-F68D-4940-8897-10A39126914A}_is1";

/// Does updating this copy need administrator?
///
/// Two things can say yes, and they are not the same thing. The obvious one
/// is a folder this process cannot write to. The subtler one, and the one
/// that actually bites, is a machine-wide install: the installer refuses to
/// replace one of those without administrator even when the folder itself
/// happens to be writable, and answers by returning an error rather than by
/// asking for anything.
#[cfg(windows)]
fn needs_admin(dir: &Path) -> bool {
    // Registered for all users, at this folder: an administrator's install.
    if let Ok(out) = crate::util::run_capture(
        "reg",
        &[
            "query",
            &format!(r"HKLM\{UNINSTALL_KEY}"),
            "/v",
            "InstallLocation",
        ],
    ) {
        let here = dir.to_string_lossy().to_lowercase().replace('/', "\\");
        let listed = out.to_lowercase().replace('/', "\\");
        let here = here.trim_end_matches('\\').to_string();
        if listed.contains(&here) {
            return true;
        }
    }

    // Or simply somewhere this process may not write.
    let probe = dir.join(format!("snag-write-test-{}", std::process::id()));
    match std::fs::write(&probe, b"") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            false
        }
        Err(_) => true,
    }
}

/// Start something with a request to elevate, which is one prompt the user
/// either accepts or does not.
#[cfg(windows)]
fn run_elevated(program: &str, args: &str) -> Result<(), String> {
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            window: isize,
            verb: *const u16,
            file: *const u16,
            params: *const u16,
            dir: *const u16,
            show: i32,
        ) -> isize;
    }

    const SW_HIDE: i32 = 0;
    // ShellExecuteW returns a fake HINSTANCE; anything over 32 is success,
    // and the one failure worth naming is the user saying no.
    const SE_ERR_CANCELLED: isize = 1223;

    let result = unsafe {
        ShellExecuteW(
            0,
            wide("runas").as_ptr(),
            wide(program).as_ptr(),
            wide(args).as_ptr(),
            std::ptr::null(),
            SW_HIDE,
        )
    };
    match result {
        r if r > 32 => Ok(()),
        SE_ERR_CANCELLED => Err(
            "the update needs permission to write to this folder, and that was declined"
                .to_string(),
        ),
        r => Err(format!("could not start the update as administrator ({r})")),
    }
}

#[cfg(not(windows))]
fn run_installer_quietly(_installer: &Path) -> Result<(), String> {
    Err("there is no windows installer to run here".to_string())
}

#[cfg(test)]
mod tests {
    use super::{replace_binary, sha256_hex, SelfUpdateState};

    /// Pressing "update snag" twice must not start two downloads.
    #[test]
    fn an_update_is_only_begun_once() {
        let mut state = SelfUpdateState::Available {
            latest: "9.9.9".into(),
        };
        assert_eq!(state.begin_download().as_deref(), Some("9.9.9"));
        assert!(state.busy(), "busy before the first byte arrives");
        assert_eq!(state.begin_download(), None);
    }

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // Long enough to span multiple blocks and exercise the padding.
        assert_eq!(
            sha256_hex(&vec![b'a'; 1000]),
            "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
        );
    }

    /// A temporary directory that cleans up after itself.
    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("snag-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn replacing_a_binary_keeps_the_old_one_alongside() {
        let dir = temp_dir("replace");
        let target = dir.join("snag.exe");
        std::fs::write(&target, b"the old binary").unwrap();

        replace_binary(&target, b"the new binary").unwrap();

        assert_eq!(std::fs::read(&target).unwrap(), b"the new binary");
        let old = std::path::PathBuf::from(format!("{}.old", target.display()));
        assert_eq!(
            std::fs::read(&old).unwrap(),
            b"the old binary",
            "the previous binary should be parked alongside, not discarded"
        );
        // No half-written staging file should survive a successful swap.
        assert!(!dir.join("snag-update.part").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replacing_twice_does_not_trip_over_the_previous_backup() {
        let dir = temp_dir("replace-twice");
        let target = dir.join("snag.exe");
        std::fs::write(&target, b"v1").unwrap();

        replace_binary(&target, b"v2").unwrap();
        replace_binary(&target, b"v3").unwrap();

        assert_eq!(std::fs::read(&target).unwrap(), b"v3");
        let old = std::path::PathBuf::from(format!("{}.old", target.display()));
        assert_eq!(std::fs::read(&old).unwrap(), b"v2");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
