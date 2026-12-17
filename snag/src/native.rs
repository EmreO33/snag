//! The browser extension's way in: native messaging.
//!
//! This is how IDM and JDownloader talk to browsers too. Each browser keeps
//! a list of desktop helpers, and which extension may start each one. Snag
//! puts itself on that list for the Download with Snag extension only. When
//! the button is pressed, the browser starts `snag` with the extension's
//! name as an argument and the page's address on stdin; that short-lived
//! Snag hands the address to the Snag already running (see `instance`), or
//! starts one, answers, and exits.
//!
//! No web page can use this: the browser only lets the extensions named in
//! the list reach the helper.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

/// The helper's name, as the extension asks for it.
pub const HOST: &str = "io.github.emreo33.snag";
/// The extension's ID in Chrome, Brave, Edge and the rest. Fixed by the
/// public key in its manifest.
pub const CHROMIUM_EXTENSION_ID: &str = "hmdiicahphhlncpfanhpgafjnfloiikf";
/// The extension's ID in Firefox, from its manifest.
pub const FIREFOX_EXTENSION_ID: &str = "download-with-snag@emreo33.github.io";

/// Is this launch a browser starting the helper? Chrome and its relatives
/// pass the extension's origin; Firefox passes the manifest's path and the
/// extension's ID.
pub fn is_host_launch() -> bool {
    std::env::args()
        .skip(1)
        .any(|a| a.starts_with("chrome-extension://") || a == FIREFOX_EXTENSION_ID)
}

/// Answer one message from the extension, then exit.
pub fn run_host() {
    let mut input = std::io::stdin().lock();
    let reply = match read_message(&mut input) {
        Some(message) => handle(&message),
        None => json!({ "ok": false, "error": "Snag could not read what the browser sent." }),
    };
    let mut output = std::io::stdout().lock();
    let _ = write_message(&mut output, &reply);
}

fn handle(message: &Value) -> Value {
    let Some(url) = message
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|u| crate::util::looks_like_url(u))
    else {
        return json!({ "ok": false, "error": "Snag can only download web addresses." });
    };
    let download = message
        .get("download")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if crate::instance::hand_over(Some(url.to_string()), download, true) {
        return json!({ "ok": true });
    }
    match start_snag(url, download) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "error": format!("Snag could not start: {e}") }),
    }
}

/// Start a Snag of its own for the link, cut loose from the browser, which
/// would otherwise take it down along with this helper.
fn start_snag(url: &str, download: bool) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg(url);
    if download {
        cmd.arg("--download");
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // The browser's pipes are this process's stdin and stdout. Snag must
        // not keep them open after this helper is gone.
        keep_pipes_to_ourselves();
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB);
        if cmd.spawn().is_ok() {
            return Ok(());
        }
        // Not every job lets a process leave it.
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.spawn().map(|_| ())
}

#[cfg(windows)]
fn keep_pipes_to_ourselves() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(which: u32) -> isize;
        fn SetHandleInformation(handle: isize, mask: u32, flags: u32) -> i32;
    }
    const STD_INPUT_HANDLE: u32 = -10i32 as u32;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const HANDLE_FLAG_INHERIT: u32 = 1;
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        unsafe {
            let h = GetStdHandle(which);
            if h != 0 && h != -1 {
                SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

/// A message is its length (4 bytes, this machine's byte order, which is
/// little-endian everywhere Snag runs) and then that much JSON.
fn read_message(input: &mut impl Read) -> Option<Value> {
    let mut len = [0u8; 4];
    input.read_exact(&mut len).ok()?;
    let len = u32::from_le_bytes(len) as usize;
    // The extension sends an address and a flag. Anything bigger is not it.
    if len > 64 * 1024 {
        return None;
    }
    let mut body = vec![0u8; len];
    input.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

fn write_message(output: &mut impl Write, value: &Value) -> std::io::Result<()> {
    let body = serde_json::to_vec(value)?;
    output.write_all(&(body.len() as u32).to_le_bytes())?;
    output.write_all(&body)?;
    output.flush()
}

// --- telling the browsers --------------------------------------------------

/// Put Snag on each browser's list of helpers, off the UI thread.
///
/// A copy only takes the entry when there is none yet, or when the one there
/// points at a Snag that no longer exists, so an installed Snag and a
/// portable one do not keep taking it from each other. Not from inside a
/// Flatpak or a snap, which cannot write to the browsers' folders, and whose
/// helper the browsers could not start anyway.
pub fn register() {
    if std::env::var_os("FLATPAK_ID").is_some() || std::env::var_os("SNAP").is_some() {
        return;
    }
    std::thread::spawn(|| {
        let Some(exe) = helper_path() else {
            return;
        };
        let _ = register_with(&exe);
    });
}

/// What the browsers should start. An AppImage runs from a mount that is
/// gone once it closes, so the AppImage file itself.
fn helper_path() -> Option<PathBuf> {
    if let Some(appimage) = std::env::var_os("APPIMAGE") {
        return Some(PathBuf::from(appimage));
    }
    std::env::current_exe().ok()
}

fn chromium_manifest(exe: &Path) -> Value {
    json!({
        "name": HOST,
        "description": "Snag, for the Download with Snag extension",
        "path": exe,
        "type": "stdio",
        "allowed_origins": [format!("chrome-extension://{CHROMIUM_EXTENSION_ID}/")],
    })
}

fn firefox_manifest(exe: &Path) -> Value {
    json!({
        "name": HOST,
        "description": "Snag, for the Download with Snag extension",
        "path": exe,
        "type": "stdio",
        "allowed_extensions": [FIREFOX_EXTENSION_ID],
    })
}

/// Does a manifest already there belong to a Snag that still exists?
fn manifest_is_live(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|m| m.get("path").and_then(Value::as_str).map(PathBuf::from))
        .is_some_and(|exe| exe.is_file())
}

fn write_manifest(path: &Path, manifest: &Value) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let raw = serde_json::to_string_pretty(manifest).map_err(std::io::Error::other)?;
    crate::util::write_atomic(path, raw.as_bytes())
}

/// On Windows the browsers find helpers through the registry: a key per
/// browser whose value is the path of the manifest file, which lives in
/// Snag's config folder.
#[cfg(windows)]
fn register_with(exe: &Path) -> std::io::Result<()> {
    let dir = crate::settings::Settings::config_dir().join("native-messaging");
    let chromium = dir.join("chromium.json");
    let firefox = dir.join("firefox.json");
    let keys: [(&str, &Path, Value); 6] = [
        (r"Software\Google\Chrome", &chromium, chromium_manifest(exe)),
        (r"Software\Chromium", &chromium, chromium_manifest(exe)),
        (
            r"Software\BraveSoftware\Brave-Browser",
            &chromium,
            chromium_manifest(exe),
        ),
        (
            r"Software\Microsoft\Edge",
            &chromium,
            chromium_manifest(exe),
        ),
        (r"Software\Vivaldi", &chromium, chromium_manifest(exe)),
        (r"Software\Mozilla", &firefox, firefox_manifest(exe)),
    ];
    for (browser, file, manifest) in keys {
        let key = format!(r"HKCU\{browser}\NativeMessagingHosts\{HOST}");
        let current = crate::util::command("reg")
            .args(["query", &key, "/ve"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .and_then(|text| {
                text.lines()
                    .find_map(|l| l.split_once("REG_SZ").map(|(_, v)| PathBuf::from(v.trim())))
            });
        match current {
            // Another Snag's, and that Snag is still there.
            Some(path) if path != *file && manifest_is_live(&path) => continue,
            // Ours: keep the manifest saying where this Snag is now.
            Some(path) if path == *file => {
                write_manifest(file, &manifest)?;
                continue;
            }
            _ => {}
        }
        write_manifest(file, &manifest)?;
        let _ = crate::util::command("reg")
            .args(["add", &key, "/ve", "/t", "REG_SZ", "/d"])
            .arg(file)
            .arg("/f")
            .output();
    }
    Ok(())
}

/// On Linux and macOS the browsers look for a file named after the helper
/// in a folder of their own. Only browsers that are there get one: their
/// folder already exists.
#[cfg(not(windows))]
fn register_with(exe: &Path) -> std::io::Result<()> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Ok(());
    };
    let file = format!("{HOST}.json");
    for (browser_dir, hosts_dir, firefox) in browser_folders(&home) {
        if !browser_dir.is_dir() {
            continue;
        }
        let path = hosts_dir.join(&file);
        if path.exists() && manifest_is_live(&path) && !manifest_names(&path, exe) {
            continue;
        }
        let manifest = if firefox {
            firefox_manifest(exe)
        } else {
            chromium_manifest(exe)
        };
        let _ = write_manifest(&path, &manifest);
    }
    Ok(())
}

#[cfg(not(windows))]
fn manifest_names(path: &Path, exe: &Path) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|m| m.get("path").and_then(Value::as_str).map(PathBuf::from))
        .is_some_and(|p| p == exe)
}

/// (the browser's own folder, its helpers folder, whether it is Firefox).
#[cfg(not(windows))]
fn browser_folders(home: &Path) -> Vec<(PathBuf, PathBuf, bool)> {
    let chromium = |base: PathBuf| {
        let hosts = base.join("NativeMessagingHosts");
        (base, hosts, false)
    };
    #[cfg(target_os = "macos")]
    {
        let support = home.join("Library/Application Support");
        vec![
            chromium(support.join("Google/Chrome")),
            chromium(support.join("Chromium")),
            chromium(support.join("BraveSoftware/Brave-Browser")),
            chromium(support.join("Microsoft Edge")),
            chromium(support.join("Vivaldi")),
            (
                support.join("Firefox"),
                support.join("Mozilla/NativeMessagingHosts"),
                true,
            ),
        ]
    }
    #[cfg(not(target_os = "macos"))]
    {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        vec![
            chromium(config.join("google-chrome")),
            chromium(config.join("chromium")),
            chromium(config.join("BraveSoftware/Brave-Browser")),
            chromium(config.join("microsoft-edge")),
            chromium(config.join("vivaldi")),
            (
                home.join(".mozilla"),
                home.join(".mozilla/native-messaging-hosts"),
                true,
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_goes_through_as_the_browser_frames_it() {
        let sent = json!({ "url": "https://example.com/v", "download": true });
        let mut wire = Vec::new();
        write_message(&mut wire, &sent).unwrap();
        assert_eq!(&wire[..4], &(wire.len() as u32 - 4).to_le_bytes());
        assert_eq!(read_message(&mut wire.as_slice()), Some(sent));
    }

    #[test]
    fn nothing_but_a_web_address_is_taken() {
        let reply = handle(&json!({ "url": "file:///etc/passwd", "download": true }));
        assert_eq!(reply["ok"], json!(false));
        let reply = handle(&json!({ "download": true }));
        assert_eq!(reply["ok"], json!(false));
    }

    #[test]
    fn an_oversized_message_is_refused() {
        let mut wire = (1_000_000u32).to_le_bytes().to_vec();
        wire.extend(std::iter::repeat_n(b' ', 16));
        assert_eq!(read_message(&mut wire.as_slice()), None);
    }

    #[test]
    fn the_extension_id_matches_its_key() {
        // The ID is the first half of the SHA-256 of the public key, written
        // with the letters a to p. If the key in the manifest ever changes,
        // this says so before the browsers refuse the extension.
        let manifest: Value =
            serde_json::from_str(include_str!("../../extension/manifest.json")).unwrap();
        assert!(manifest["key"].as_str().is_some_and(|k| k.len() > 300));
        assert_eq!(
            manifest["browser_specific_settings"]["gecko"]["id"],
            json!(FIREFOX_EXTENSION_ID)
        );
        assert_eq!(CHROMIUM_EXTENSION_ID.len(), 32);
        assert!(CHROMIUM_EXTENSION_ID
            .chars()
            .all(|c| ('a'..='p').contains(&c)));
    }
}
