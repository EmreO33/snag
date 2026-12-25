//! Asking yt-dlp what a link actually is, before committing to downloading it.
//!
//! One `--dump-single-json` call tells us the title, how long it is, whether it
//! is a playlist, and which qualities exist. That turns the link box from
//! "paste and hope" into something that can show you what you are about to get.

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use crate::settings::Settings;
use crate::util;

/// One item of a playlist, as the flat listing describes it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    /// Position in the playlist, counted from one, as yt-dlp counts.
    pub index: usize,
    pub title: String,
    pub duration: Option<f64>,
    /// The item's own link, when the site gives one. Without it the item can
    /// still be had by asking for the playlist's nth entry.
    pub url: Option<String>,
}

impl Entry {
    pub fn duration_label(&self) -> Option<String> {
        self.duration.filter(|d| *d > 0.0).map(util::human_eta)
    }
}

/// What a link turned out to be.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Probe {
    pub url: String,
    pub title: String,
    pub uploader: Option<String>,
    pub duration: Option<f64>,
    /// Item count when the link is a playlist.
    pub playlist_items: Option<usize>,
    /// The items themselves, when the link is a playlist, so they can be
    /// picked from rather than taken all or one.
    pub entries: Vec<Entry>,
    /// Distinct video heights the site offers, tallest first.
    pub heights: Vec<u32>,
    pub live: bool,
    /// Where the preview image lives, if the site offers one.
    pub thumbnail: Option<String>,
}

impl Probe {
    pub fn is_playlist(&self) -> bool {
        self.playlist_items.is_some_and(|n| n > 1)
    }

    /// "12:34" or "1:02:03", or None for things with no duration.
    pub fn duration_label(&self) -> Option<String> {
        self.duration.filter(|d| *d > 0.0).map(util::human_eta)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum ProbeState {
    #[default]
    Idle,
    Working,
    Done(Box<Probe>),
    Failed(String),
}

#[derive(Debug)]
pub struct ProbeResult {
    /// The URL this was for, so a stale reply for an old link can be dropped.
    pub url: String,
    pub state: ProbeState,
}

fn as_u32(v: &serde_json::Value) -> Option<u32> {
    v.as_u64().and_then(|n| u32::try_from(n).ok())
}

/// Pull the interesting parts out of yt-dlp's JSON.
fn parse(url: &str, json: &serde_json::Value) -> Probe {
    let is_playlist = json.get("_type").and_then(|t| t.as_str()) == Some("playlist");

    let playlist_items = if is_playlist {
        json.get("playlist_count")
            .and_then(|c| c.as_u64())
            .map(|c| c as usize)
            .or_else(|| json.get("entries").and_then(|e| e.as_array()).map(Vec::len))
    } else {
        None
    };

    // A flat listing gives each item's title, length and link, and nothing
    // more. The position is its own count: yt-dlp leaves playlist_index
    // empty in a flat listing, and --playlist-items counts from one.
    let entries: Vec<Entry> = if is_playlist {
        json.get("entries")
            .and_then(|e| e.as_array())
            .map(|list| {
                list.iter()
                    .enumerate()
                    .map(|(i, e)| Entry {
                        index: i + 1,
                        title: e
                            .get("title")
                            .and_then(|t| t.as_str())
                            .unwrap_or("")
                            .to_string(),
                        duration: e.get("duration").and_then(|d| d.as_f64()),
                        url: e
                            .get("url")
                            .and_then(|u| u.as_str())
                            .filter(|u| u.starts_with("http"))
                            .map(str::to_string),
                    })
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    // Heights are only meaningful for a single video: a flat playlist listing
    // carries no format information.
    let mut heights: Vec<u32> = json
        .get("formats")
        .and_then(|f| f.as_array())
        .map(|formats| {
            formats
                .iter()
                .filter_map(|f| f.get("height").and_then(as_u32))
                .filter(|h| *h > 0)
                .collect()
        })
        .unwrap_or_default();
    heights.sort_unstable_by(|a, b| b.cmp(a));
    heights.dedup();

    Probe {
        url: url.to_string(),
        title: json
            .get("title")
            .and_then(|t| t.as_str())
            .unwrap_or("")
            .to_string(),
        uploader: json
            .get("uploader")
            .or_else(|| json.get("channel"))
            .and_then(|u| u.as_str())
            .map(str::to_string),
        duration: json.get("duration").and_then(|d| d.as_f64()),
        playlist_items,
        entries,
        heights,
        live: json
            .get("is_live")
            .and_then(|l| l.as_bool())
            .unwrap_or(false),
        thumbnail: json
            .get("thumbnail")
            .and_then(|t| t.as_str())
            .filter(|t| t.starts_with("http"))
            .map(str::to_string)
            .or_else(|| {
                // Playlists carry a list rather than a single one; the last is
                // usually the largest.
                json.get("thumbnails")?
                    .as_array()?
                    .iter()
                    .filter_map(|t| t.get("url")?.as_str())
                    .rfind(|u| u.starts_with("http"))
                    .map(str::to_string)
            }),
    }
}

/// Ask yt-dlp about `url` in the background.
pub fn spawn(
    url: String,
    settings: Settings,
    tx: Sender<ProbeResult>,
    repaint: impl Fn() + Send + 'static,
) {
    let cancel = Arc::new(AtomicBool::new(false));
    replace_current(Some(cancel.clone()));
    std::thread::spawn(move || {
        let _ = tx.send(ProbeResult {
            url: url.clone(),
            state: ProbeState::Working,
        });
        repaint();

        let mut args = crate::ytdlp::js_runtime_args();
        args.extend([
            "--dump-single-json".to_string(),
            // Without this a 200-item playlist would be resolved item by item,
            // which takes far too long for something that runs as you type.
            "--flat-playlist".to_string(),
            "--no-warnings".to_string(),
            "--no-colors".to_string(),
            "-R".to_string(),
            "2".to_string(),
            "--socket-timeout".to_string(),
            "15".to_string(),
        ]);
        if !settings.network.proxy.trim().is_empty() {
            args.push("--proxy".to_string());
            args.push(settings.network.proxy.trim().to_string());
        }
        // The preview has to be signed in for exactly the links the download
        // would need it for, or a members-only video would fail to preview and
        // then download perfectly well.
        args.extend(crate::youtube::cookie_args(&settings, &url));
        args.push("--".to_string());
        args.push(url.clone());

        let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
        let Some(reply) = run_unless_cancelled(&settings.ytdlp_bin(), &borrowed, &cancel) else {
            // A newer link took over: nobody is waiting for this answer.
            return;
        };
        let state = match reply {
            Ok(out) => match serde_json::from_str::<serde_json::Value>(&out) {
                Ok(json) => ProbeState::Done(Box::new(parse(&url, &json))),
                Err(e) => ProbeState::Failed(format!("could not read yt-dlp's reply: {e}")),
            },
            Err(e) => ProbeState::Failed(crate::ytdlp::explain_error(&e)),
        };

        let _ = tx.send(ProbeResult { url, state });
        repaint();
    });
}

/// The look-up running now, told to stop when another one starts.
static CURRENT: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

/// Stop the look-up running now, if there is one, and make `next` (if any)
/// the one to stop next time.
///
/// Its answer would be thrown away anyway, since only the link in the box is
/// shown; stopping it also stops a yt-dlp that would otherwise keep using the
/// network and a CPU core for up to half a minute, once per link pasted.
fn replace_current(next: Option<Arc<AtomicBool>>) {
    if let Ok(mut current) = CURRENT.lock() {
        if let Some(old) = std::mem::replace(&mut *current, next) {
            old.store(true, Ordering::Relaxed);
        }
    }
}

/// Stop the look-up running now: the box was cleared, or holds a batch of
/// links, which are not previewed.
pub fn cancel_current() {
    replace_current(None);
}

/// Run `program` like [`util::run_capture`], unless `cancel` is raised first,
/// in which case it and everything it started are stopped and the answer is
/// None.
fn run_unless_cancelled(
    program: &str,
    args: &[&str],
    cancel: &AtomicBool,
) -> Option<Result<String, String>> {
    use std::process::Stdio;
    let mut cmd = util::command(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    util::own_group(&mut cmd);
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => return Some(Err(format!("could not run {program}: {e}"))),
    };
    // Read both pipes as they fill, or a chatty yt-dlp blocks on a full one.
    let drain = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut bytes);
            }
            String::from_utf8_lossy(&bytes).trim().to_string()
        })
    };
    let stdout = drain(child.stdout.take().map(|p| Box::new(p) as _));
    let stderr = drain(child.stderr.take().map(|p| Box::new(p) as _));

    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            util::kill_tree(&mut child);
            let _ = child.wait();
            return None;
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
            Err(e) => return Some(Err(format!("could not run {program}: {e}"))),
        }
    };
    let stdout = stdout.join().unwrap_or_default();
    let stderr = stderr.join().unwrap_or_default();
    Some(if status.success() {
        Ok(stdout)
    } else if stderr.is_empty() {
        Err(stdout)
    } else {
        Err(stderr)
    })
}

/// How wide a fetched thumbnail is kept. The card shows it far smaller than
/// the source image, and there is no sense holding a 1280px texture for it.
pub const THUMBNAIL_WIDTH: u32 = 320;

/// The same for a queue card, where it is smaller still and there may be
/// hundreds of them.
pub const QUEUE_THUMBNAIL_WIDTH: u32 = 192;

/// Fetch and decode a thumbnail, `width` across at most. Returns None for anything that does not
/// arrive as a usable image, which is not worth troubling the user about.
pub fn fetch_thumbnail(url: &str, width: u32) -> Option<egui::ColorImage> {
    let resp = crate::net::get(url).ok()?;

    let mut bytes = Vec::new();
    // Cap it: a preview image has no business being larger than this, and an
    // unbounded read from a remote server is not something to invite.
    std::io::Read::take(resp.into_reader(), 8 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .ok()?;

    let decoded = image::load_from_memory(&bytes).ok()?;
    let scaled = decoded.thumbnail(width, width);
    let rgba = scaled.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        rgba.as_raw(),
    ))
}

#[cfg(test)]
mod tests {
    use super::parse;

    /// A look-up that is cancelled stops its process at once, rather than
    /// running to the end and answering nobody.
    #[test]
    fn a_cancelled_look_up_stops_its_process() {
        use super::run_unless_cancelled;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        use std::time::{Duration, Instant};

        // Something that would run for 30 seconds if left alone.
        let (program, args): (&str, &[&str]) = if cfg!(windows) {
            ("ping", &["-n", "31", "127.0.0.1"])
        } else {
            ("sleep", &["30"])
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            flag.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        assert!(run_unless_cancelled(program, args, &cancel).is_none());
        assert!(started.elapsed() < Duration::from_secs(10));

        // And one that is not cancelled answers as usual.
        let quiet = AtomicBool::new(false);
        let (program, args): (&str, &[&str]) = if cfg!(windows) {
            ("cmd", &["/C", "echo hello"])
        } else {
            ("echo", &["hello"])
        };
        assert_eq!(
            run_unless_cancelled(program, args, &quiet),
            Some(Ok("hello".to_string()))
        );
    }

    #[test]
    fn reads_a_single_video() {
        let json = serde_json::json!({
            "title": "Big Buck Bunny",
            "channel": "Blender",
            "duration": 635.0,
            "formats": [
                {"height": 1080}, {"height": 720}, {"height": 1080}, {"height": null}
            ]
        });
        let p = parse("https://example.test/v", &json);
        assert_eq!(p.title, "Big Buck Bunny");
        assert_eq!(p.uploader.as_deref(), Some("Blender"));
        assert_eq!(p.duration_label().as_deref(), Some("10:35"));
        assert!(!p.is_playlist());
        // Tallest first, no duplicates, nothing without a height.
        assert_eq!(p.heights, vec![1080, 720]);
    }

    #[test]
    fn reads_a_playlist() {
        let json = serde_json::json!({
            "_type": "playlist",
            "title": "My mix",
            "playlist_count": 40
        });
        let p = parse("https://example.test/list", &json);
        assert!(p.is_playlist());
        assert_eq!(p.playlist_items, Some(40));
    }

    #[test]
    fn keeps_the_items_of_a_playlist_in_order() {
        let json = serde_json::json!({
            "_type": "playlist",
            "entries": [
                {"title": "one", "url": "https://example.test/1", "duration": 60},
                {"title": "two", "url": "https://example.test/2"},
                {"title": "three"}
            ]
        });
        let p = parse("https://example.test/list", &json);
        assert_eq!(p.entries.len(), 3);
        assert_eq!(p.entries[0].index, 1);
        assert_eq!(p.entries[0].duration_label().as_deref(), Some("1:00"));
        assert_eq!(p.entries[1].url.as_deref(), Some("https://example.test/2"));
        assert_eq!(p.entries[2].index, 3);
        assert!(p.entries[2].url.is_none(), "no link is not a fake link");
    }

    #[test]
    fn a_playlist_of_one_is_not_treated_as_a_playlist() {
        let json = serde_json::json!({ "_type": "playlist", "playlist_count": 1 });
        let p = parse("https://example.test/list", &json);
        assert!(
            !p.is_playlist(),
            "offering to download all of one item is noise"
        );
    }
}
