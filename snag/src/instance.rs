//! One Snag at a time.
//!
//! The first Snag opens a door: a port on 127.0.0.1 that only answers to a
//! random key, written with the port into the config folder. A second launch
//! reads that file, hands over what it was started with (a link, whether to
//! download it) and exits, and the running Snag comes forward with the link
//! in the box. That is what makes a `snag://` link from the browser land in
//! the Snag already open rather than in a second window.
//!
//! The key is what keeps web pages out. A page can make a browser connect to
//! a local port, but it cannot read the key out of the config folder, and
//! what a browser sends first is an HTTP request line, which is not a knock.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Set while Snag is closing, so a launch at that moment starts a Snag of
/// its own instead of handing its link to one that is about to be gone.
static CLOSING: AtomicBool = AtomicBool::new(false);

#[derive(Serialize, Deserialize)]
struct Door {
    port: u16,
    key: String,
}

#[derive(Serialize, Deserialize)]
struct Knock {
    key: String,
    url: Option<String>,
    download: bool,
    /// False for a launch that only wanted to know (the one at login, which
    /// belongs in the tray): the running Snag stays where it is.
    show: bool,
}

/// What a later launch asked the running Snag to do.
#[derive(Debug, Clone, PartialEq)]
pub struct Arrival {
    pub url: Option<String>,
    pub download: bool,
    pub show: bool,
}

fn door_path() -> PathBuf {
    crate::settings::Settings::config_dir().join("instance.json")
}

/// Hand this launch to a Snag that is already running. True when one took
/// it, and this process has nothing left to do.
pub fn hand_over(url: Option<String>, download: bool, show: bool) -> bool {
    let Ok(raw) = std::fs::read_to_string(door_path()) else {
        return false;
    };
    let Ok(door) = serde_json::from_str::<Door>(&raw) else {
        return false;
    };
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, door.port));
    // Nothing listening (the usual case after Snag closed) is refused at
    // once; the timeouts are for a port some other program took since.
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(400)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    // The running Snag is a background process to Windows, which refuses to
    // let those take the foreground. This launch was started by the user, so
    // it may pass that right on.
    allow_foreground();
    let knock = Knock {
        key: door.key,
        url,
        download,
        show,
    };
    let Ok(line) = serde_json::to_string(&knock) else {
        return false;
    };
    if writeln!(stream, "{line}").is_err() {
        return false;
    }
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).is_ok() && reply.trim() == "ok"
}

/// Open the door, once this Snag's window has come up. Each arrival is
/// passed to `on_arrival`, from the listening thread.
pub fn listen(on_arrival: impl Fn(Arrival) + Send + 'static) {
    let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) else {
        return;
    };
    let Ok(port) = listener.local_addr().map(|a| a.port()) else {
        return;
    };
    let key = new_key();
    let door = Door {
        port,
        key: key.clone(),
    };
    let Ok(raw) = serde_json::to_string(&door) else {
        return;
    };
    if crate::util::write_atomic(&door_path(), raw.as_bytes()).is_err() {
        return;
    }
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            if let Some(arrival) = answer(stream, &key) {
                on_arrival(arrival);
            }
        }
    });
}

/// Read one knock and say whether it was taken.
fn answer(mut stream: TcpStream, key: &str) -> Option<Arrival> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let mut line = String::new();
    // A knock is one short line. Anything longer is not one.
    BufReader::new(&stream)
        .take(64 * 1024)
        .read_line(&mut line)
        .ok()?;
    let arrival = read_knock(&line, key)?;
    if CLOSING.load(Ordering::Relaxed) {
        let _ = writeln!(stream, "closing");
        return None;
    }
    let _ = writeln!(stream, "ok");
    Some(arrival)
}

fn read_knock(line: &str, key: &str) -> Option<Arrival> {
    let knock: Knock = serde_json::from_str(line.trim()).ok()?;
    if knock.key != key {
        return None;
    }
    Some(Arrival {
        url: knock
            .url
            .filter(|u| crate::util::looks_like_url(u))
            .map(|u| u.trim().to_string()),
        download: knock.download,
        show: knock.show,
    })
}

/// Snag is closing: later launches should start their own.
pub fn closing() {
    CLOSING.store(true, Ordering::Relaxed);
}

/// 128 bits nobody outside this user's account can know. `RandomState` is
/// seeded from the system's random source, so no crate is needed for it.
fn new_key() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    for salt in 0..2u64 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(salt);
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default(),
        );
        h.write_u32(std::process::id());
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

fn allow_foreground() {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn AllowSetForegroundWindow(process: u32) -> i32;
        }
        const ASFW_ANY: u32 = u32::MAX;
        unsafe {
            AllowSetForegroundWindow(ASFW_ANY);
        }
    }
}

/// Make `snag://` links open Snag, for a copy the installer did not set up
/// (portable, Scoop). The installer registers the links itself, so this only
/// fills a gap: nothing registered yet, or registered to a Snag that has
/// since been deleted. A copy never takes the links from another one that
/// still exists. Off the UI thread, since it runs `reg`.
pub fn claim_snag_links() {
    #[cfg(windows)]
    std::thread::spawn(|| {
        const KEY: &str = r"HKCU\Software\Classes\snag";
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let query = crate::util::command("reg")
            .args(["query", &format!(r"{KEY}\shell\open\command"), "/ve"])
            .output();
        if let Ok(out) = query {
            let text = String::from_utf8_lossy(&out.stdout);
            // The value is `"C:\path\snag.exe" "%1"`: the first quoted part.
            let registered = text
                .split('"')
                .nth(1)
                .map(PathBuf::from)
                .filter(|p| p.is_file());
            if registered.is_some() {
                return;
            }
        }
        let exe = exe.display().to_string();
        let open = format!("\"{exe}\" \"%1\"");
        let icon = format!("\"{exe}\",0");
        let adds: [(String, &str, &str); 4] = [
            (KEY.to_string(), "/ve", "URL:Snag"),
            (KEY.to_string(), "/v", ""),
            (format!(r"{KEY}\DefaultIcon"), "/ve", &icon),
            (format!(r"{KEY}\shell\open\command"), "/ve", &open),
        ];
        for (key, how, data) in adds {
            let mut cmd = crate::util::command("reg");
            cmd.arg("add").arg(&key);
            if how == "/v" {
                cmd.args(["/v", "URL Protocol"]);
            } else {
                cmd.arg("/ve");
            }
            let _ = cmd.args(["/d", data, "/f"]).output();
        }
    });
}

/// The link inside a `snag://` address, as the browser extension makes them:
/// `snag://download?url=<the page, percent-encoded>`. Browsers differ in
/// whether they add a slash before the `?`, so only the `url` value counts.
pub fn link_from_snag_url(arg: &str) -> Option<String> {
    let rest = arg.trim().strip_prefix("snag:")?;
    let query = rest.split_once('?').map(|(_, q)| q)?;
    let value = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("url="))?;
    let url = percent_decode(value)?;
    crate::util::looks_like_url(&url).then(|| url.trim().to_string())
}

fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = s.get(i + 1..i + 3)?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snag_address_gives_back_the_page() {
        let page = "https://www.youtube.com/watch?v=jNQXAC9IVRw&t=10";
        let enc = "https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DjNQXAC9IVRw%26t%3D10";
        assert_eq!(
            link_from_snag_url(&format!("snag://download?url={enc}")).as_deref(),
            Some(page)
        );
        // Some browsers put a slash before the query.
        assert_eq!(
            link_from_snag_url(&format!("snag://download/?url={enc}")).as_deref(),
            Some(page)
        );
        // Only web links: nothing else is a download.
        assert_eq!(
            link_from_snag_url("snag://download?url=file%3A%2F%2F%2Fc%3A%2F"),
            None
        );
        assert_eq!(link_from_snag_url("snag://download"), None);
        assert_eq!(link_from_snag_url("https://example.com"), None);
    }

    #[test]
    fn only_a_knock_with_the_key_is_taken() {
        let knock = r#"{"key":"k1","url":"https://example.com/v","download":true,"show":true}"#;
        assert_eq!(
            read_knock(knock, "k1"),
            Some(Arrival {
                url: Some("https://example.com/v".into()),
                download: true,
                show: true,
            })
        );
        assert_eq!(read_knock(knock, "k2"), None);
        // What a web page could make a browser send.
        assert_eq!(read_knock("POST / HTTP/1.1", "k1"), None);
        // A link that is not a web link is dropped, the knock still taken.
        let odd = r#"{"key":"k1","url":"file:///etc/passwd","download":true,"show":true}"#;
        assert_eq!(read_knock(odd, "k1").and_then(|a| a.url), None);
    }

    #[test]
    fn the_running_snag_takes_a_link_over_the_door() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            answer(stream, "secret")
        });
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        writeln!(
            s,
            r#"{{"key":"secret","url":"https://example.com/v","download":false,"show":true}}"#
        )
        .unwrap();
        let mut reply = String::new();
        BufReader::new(s).read_line(&mut reply).unwrap();
        assert_eq!(reply.trim(), "ok");
        assert_eq!(
            server.join().unwrap().and_then(|a| a.url).as_deref(),
            Some("https://example.com/v")
        );
    }
}
