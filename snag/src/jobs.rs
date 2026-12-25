//! The download queue: one OS thread per running job, talking back to the UI
//! over a channel. Jobs are killable and never block the render loop.

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use crate::settings::{AudioFormat, Container, Mode, Preset, Settings};
use crate::util;
use crate::ytdlp;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

#[derive(Debug, Clone, PartialEq)]
pub enum JobState {
    Queued,
    Starting,
    Downloading,
    PostProcessing,
    Done,
    Failed(String),
    Cancelled,
    /// Was still going when Snag last closed. Nothing is lost: yt-dlp picks a
    /// part-finished download back up where it stopped.
    Interrupted,
}

impl JobState {
    /// Nothing more will happen to this job unless you ask.
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            JobState::Done | JobState::Failed(_) | JobState::Cancelled | JobState::Interrupted
        )
    }

    /// Stopped, but through no decision of the user's, so it is work waiting
    /// rather than work finished with.
    pub fn is_resumable(&self) -> bool {
        matches!(self, JobState::Interrupted)
    }
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            JobState::Starting | JobState::Downloading | JobState::PostProcessing
        )
    }
    pub fn label(&self) -> &'static str {
        match self {
            JobState::Queued => "queued",
            JobState::Starting => "starting",
            JobState::Downloading => "downloading",
            JobState::PostProcessing => "processing",
            JobState::Done => "done",
            JobState::Failed(_) => "failed",
            JobState::Cancelled => "cancelled",
            JobState::Interrupted => "interrupted",
        }
    }
}

/// A message from a worker thread to the UI.
#[derive(Debug)]
pub enum JobEvent {
    Title(u64, String),
    Progress {
        id: u64,
        downloaded: Option<f64>,
        total: Option<f64>,
        speed: Option<f64>,
        eta: Option<f64>,
    },
    State(u64, JobState),
    Log(u64, String),
    File(u64, PathBuf),
    /// The link of the picture for the video now downloading.
    Thumbnail(u64, String),
}

/// A queue entry, owned by the UI thread.
pub struct Job {
    pub id: u64,
    pub url: String,
    pub mode: Mode,
    /// Overrides for this download only, leaving the global settings alone.
    pub overrides: JobOverrides,
    /// What this download is meant to be, taken when it was queued. Without
    /// it, changing a setting or picking another preset would quietly change
    /// every job still waiting its turn.
    pub shape: Preset,
    pub title: String,
    pub state: JobState,
    pub downloaded: f64,
    pub total: f64,
    pub speed: f64,
    pub eta: f64,
    pub file: Option<PathBuf>,
    /// How many files this run saved. A playlist saves several.
    pub saved_files: usize,
    /// This run checked the list of downloaded videos, so a run that saved
    /// nothing means everything was already there.
    pub used_archive: bool,
    /// The video's picture, for the queue card, and the link it came from.
    pub thumbnail_url: Option<String>,
    pub thumbnail: Option<eframe::egui::TextureHandle>,
    pub log: Vec<String>,
    pub show_log: bool,
    /// Shared with the worker so cancel can kill the child process.
    pub child: Arc<Mutex<Option<Child>>>,
    pub cancel_flag: Arc<AtomicBool>,
}

/// Choices that apply to one download rather than to every download.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct JobOverrides {
    /// Take the whole playlist rather than just the linked item.
    pub whole_playlist: bool,
    /// Take only these items of the playlist, in yt-dlp's own notation
    /// ("1,3,5-7"). Used for items the listing gave no link of their own.
    pub playlist_items: Option<String>,
    /// Cap this download at a specific height, whatever the settings say.
    pub height: Option<u32>,
    /// Save this download in this container, whatever the settings say.
    pub container: Option<Container>,
    /// Convert this download's audio to this, whatever the settings say.
    pub audio_format: Option<AudioFormat>,
    /// Download it even if the list of downloaded videos says it was had.
    pub download_again: bool,
}

impl JobOverrides {
    /// The format this download was told to take, when it differs from the
    /// settings, for the queue to show.
    pub fn format_label(&self, mode: Mode) -> Option<&'static str> {
        match mode {
            Mode::Audio => self.audio_format.map(|f| f.label()),
            _ => self.container.map(|c| c.label()),
        }
    }
}

/// Write picked positions the way `--playlist-items` reads them, with runs
/// collapsed: 1, 2, 3, 5, 7, 8 becomes "1-3,5,7-8".
pub fn playlist_items_spec(sorted: &[usize]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < sorted.len() {
        let start = sorted[i];
        let mut end = start;
        while i + 1 < sorted.len() && sorted[i + 1] == end + 1 {
            i += 1;
            end = sorted[i];
        }
        parts.push(if start == end {
            start.to_string()
        } else {
            format!("{start}-{end}")
        });
        i += 1;
    }
    parts.join(",")
}

impl Job {
    pub fn new(url: String, mode: Mode, overrides: JobOverrides, shape: Preset) -> Self {
        Self {
            id: next_id(),
            url,
            mode,
            overrides,
            shape,
            title: String::new(),
            state: JobState::Queued,
            downloaded: 0.0,
            total: 0.0,
            speed: 0.0,
            eta: -1.0,
            file: None,
            saved_files: 0,
            used_archive: false,
            thumbnail_url: None,
            thumbnail: None,
            log: Vec::new(),
            show_log: false,
            child: Arc::new(Mutex::new(None)),
            cancel_flag: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Put a stopped job back in the queue, as if it had just been added.
    pub fn restart(&mut self) {
        self.cancel_flag = Arc::new(AtomicBool::new(false));
        self.state = JobState::Queued;
        self.downloaded = 0.0;
        self.total = 0.0;
        self.speed = 0.0;
        self.eta = -1.0;
        self.file = None;
        self.saved_files = 0;
        self.used_archive = false;
        self.log.clear();
    }

    /// Finished without saving anything because it had all been downloaded
    /// before. yt-dlp says nothing when it skips one, so this is read from
    /// the outcome: a success with no file.
    pub fn already_had(&self) -> bool {
        self.state == JobState::Done && self.used_archive && self.saved_files == 0
    }

    pub fn fraction(&self) -> f32 {
        if self.total > 0.0 {
            (self.downloaded / self.total).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    }

    pub fn display_name(&self) -> String {
        if self.title.is_empty() {
            self.url.clone()
        } else {
            self.title.clone()
        }
    }

    /// Ask the worker to stop and kill the yt-dlp process behind it.
    pub fn cancel(&mut self) {
        self.cancel_flag.store(true, Ordering::Relaxed);
        if let Ok(mut guard) = self.child.lock() {
            if let Some(child) = guard.as_mut() {
                util::kill_tree(child);
            }
        }
    }
}

/// Spawn the worker thread for a job. Returns immediately.
#[allow(clippy::too_many_arguments)]
pub fn spawn(
    id: u64,
    url: String,
    mode: Mode,
    overrides: JobOverrides,
    settings: Settings,
    child_slot: Arc<Mutex<Option<Child>>>,
    cancel_flag: Arc<AtomicBool>,
    tx: Sender<JobEvent>,
    repaint: impl Fn() + Send + 'static,
) {
    std::thread::spawn(move || {
        let _ = tx.send(JobEvent::State(id, JobState::Starting));
        repaint();

        let bin = settings.ytdlp_bin();
        let args = ytdlp::build_args(&url, mode, overrides, &settings);

        let mut cmd = util::command(&bin);
        let spawned = util::own_group(&mut cmd)
            .args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null())
            .spawn();

        let mut child = match spawned {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(JobEvent::State(
                    id,
                    JobState::Failed(format!(
                        "could not start {bin}: {e}. set the yt-dlp path in settings > advanced."
                    )),
                ));
                repaint();
                return;
            }
        };

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        if let Ok(mut slot) = child_slot.lock() {
            *slot = Some(child);
        }

        // stderr is drained on its own thread so a full pipe can never deadlock us.
        let err_tx = tx.clone();
        let err_handle = stderr.map(|se| {
            std::thread::spawn(move || {
                let mut collected = Vec::new();
                for line in BufReader::new(se).lines().map_while(Result::ok) {
                    let trimmed = line.trim().to_string();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if trimmed.starts_with("ERROR") || collected.len() < 40 {
                        collected.push(trimmed.clone());
                    }
                    let _ = err_tx.send(JobEvent::Log(id, trimmed));
                }
                collected
            })
        });

        let mut announced_title = false;
        let mut last_state = JobState::Starting;

        if let Some(so) = stdout {
            for line in BufReader::new(so).lines().map_while(Result::ok) {
                if cancel_flag.load(Ordering::Relaxed) {
                    break;
                }
                match ytdlp::parse_line(&line) {
                    ytdlp::Line::Progress(p) => {
                        if !announced_title {
                            if let Some(t) = &p.title {
                                let _ = tx.send(JobEvent::Title(id, t.clone()));
                                announced_title = true;
                            }
                        }
                        // A redraw for the change of state only. Progress
                        // lines come many times a second per download, and
                        // the window already redraws five times a second
                        // while anything is downloading, so waking it for
                        // each one only burned CPU (and on Windows posted a
                        // fake mouse move every time).
                        if last_state != JobState::Downloading {
                            last_state = JobState::Downloading;
                            let _ = tx.send(JobEvent::State(id, JobState::Downloading));
                            repaint();
                        }
                        // yt-dlp reports `finished` once per stream, so pin the
                        // bar to full rather than leaving it a hair short.
                        let finished = p.status == "finished";
                        let _ = tx.send(JobEvent::Progress {
                            id,
                            downloaded: if finished {
                                p.total.or(p.downloaded)
                            } else {
                                p.downloaded
                            },
                            total: p.total,
                            speed: if finished { Some(0.0) } else { p.speed },
                            eta: if finished { Some(-1.0) } else { p.eta },
                        });
                    }
                    ytdlp::Line::PostProcess { status } => {
                        if last_state != JobState::PostProcessing {
                            last_state = JobState::PostProcessing;
                            let _ = tx.send(JobEvent::State(id, JobState::PostProcessing));
                            repaint();
                        }
                        let _ = tx.send(JobEvent::Log(id, format!("postprocess: {status}")));
                    }
                    ytdlp::Line::Thumbnail(url) => {
                        let _ = tx.send(JobEvent::Thumbnail(id, url));
                        repaint();
                    }
                    ytdlp::Line::File(path) => {
                        if !path.is_empty() && path != "NA" {
                            let _ = tx.send(JobEvent::File(id, PathBuf::from(path)));
                        }
                    }
                    ytdlp::Line::Other(text) => {
                        let t = text.trim();
                        if !t.is_empty() {
                            let _ = tx.send(JobEvent::Log(id, t.to_string()));
                        }
                    }
                }
            }
        }

        let status = {
            let mut guard = child_slot.lock().ok();
            match guard.as_mut().and_then(|g| g.as_mut()) {
                Some(c) => c.wait().ok(),
                None => None,
            }
        };
        if let Ok(mut slot) = child_slot.lock() {
            *slot = None;
        }

        let stderr_tail = err_handle.and_then(|h| h.join().ok()).unwrap_or_default();

        let final_state = if cancel_flag.load(Ordering::Relaxed) {
            JobState::Cancelled
        } else if status.map(|s| s.success()).unwrap_or(false) {
            JobState::Done
        } else {
            let reason = stderr_tail
                .iter()
                .rev()
                .find(|l| l.starts_with("ERROR"))
                .cloned()
                .or_else(|| stderr_tail.last().cloned())
                .unwrap_or_else(|| "yt-dlp exited with an error".to_string());
            JobState::Failed(ytdlp::explain_error(&reason))
        };

        let _ = tx.send(JobEvent::State(id, final_state));
        repaint();
    });
}

/// A queue entry as it survives a restart.
///
/// Only what is needed to start the download again: progress is not worth
/// keeping, since yt-dlp works out for itself how much of a part-finished file
/// is already on disk.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Saved {
    pub url: String,
    pub mode: Mode,
    #[serde(default)]
    pub overrides: JobOverrides,
    #[serde(default)]
    pub title: String,
    /// Missing in queues written before presets existed, in which case the
    /// settings as they are now are used, which is what used to happen.
    #[serde(default)]
    pub shape: Option<Preset>,
}

fn queue_path() -> PathBuf {
    Settings::config_dir().join("queue.json")
}

fn worth_saving(job: &Job) -> bool {
    !job.state.is_terminal() || job.state.is_resumable()
}

/// What changes whenever the saved queue would: which jobs are in it, and
/// their titles, which arrive after a job starts. Their links, modes and
/// shapes are fixed when they are queued. Cheap enough for every frame,
/// where building the queue itself meant copying every job's settings.
pub fn save_fingerprint(jobs: &[Job]) -> Vec<(u64, usize)> {
    jobs.iter()
        .filter(|j| worth_saving(j))
        .map(|j| (j.id, j.title.len()))
        .collect()
}

/// The jobs worth writing down: the ones that had not finished.
///
/// A download that is done is in history, and one that failed or was cancelled
/// was answered already. What survives a restart is work still outstanding.
pub fn to_save(jobs: &[Job]) -> Vec<Saved> {
    jobs.iter()
        .filter(|j| worth_saving(j))
        .map(|j| Saved {
            url: j.url.clone(),
            mode: j.mode,
            overrides: j.overrides.clone(),
            title: j.title.clone(),
            shape: Some(j.shape.clone()),
        })
        .collect()
}

/// Read back what was outstanding. An unreadable file is treated as an empty
/// queue: it is not worth refusing to start over.
pub fn load_queue() -> Vec<Saved> {
    std::fs::read_to_string(queue_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_queue(saved: &[Saved]) -> Result<(), String> {
    let path = queue_path();
    if saved.is_empty() {
        // Nothing outstanding means no file, rather than a file saying so.
        if path.exists() {
            let _ = std::fs::remove_file(&path);
        }
        return Ok(());
    }
    let raw = serde_json::to_string_pretty(saved).map_err(|e| e.to_string())?;
    util::write_atomic(&path, raw.as_bytes()).map_err(|e| e.to_string())
}

impl Job {
    /// Rebuild a job that outlived the run that made it.
    pub fn restored(saved: Saved, settings: &Settings) -> Self {
        let shape = saved
            .shape
            .unwrap_or_else(|| Preset::capture("", saved.mode, settings));
        let mut job = Job::new(saved.url, saved.mode, saved.overrides, shape);
        job.title = saved.title;
        job.state = JobState::Interrupted;
        job
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn playlist_items_collapse_into_ranges() {
        use super::playlist_items_spec as spec;
        assert_eq!(spec(&[1, 2, 3, 5, 7, 8]), "1-3,5,7-8");
        assert_eq!(spec(&[4]), "4");
        assert_eq!(spec(&[2, 3]), "2-3");
        assert_eq!(spec(&[]), "");
    }

    use super::*;

    #[test]
    fn only_unfinished_work_is_written_down() {
        let shape = |mode| Preset::capture("", mode, &Settings::default());
        let mut jobs = vec![
            Job::new(
                "a".into(),
                Mode::Auto,
                JobOverrides::default(),
                shape(Mode::Auto),
            ),
            Job::new(
                "b".into(),
                Mode::Audio,
                JobOverrides::default(),
                shape(Mode::Audio),
            ),
            Job::new(
                "c".into(),
                Mode::Auto,
                JobOverrides::default(),
                shape(Mode::Auto),
            ),
            Job::new(
                "d".into(),
                Mode::Auto,
                JobOverrides::default(),
                shape(Mode::Auto),
            ),
        ];
        jobs[0].state = JobState::Downloading;
        jobs[1].state = JobState::Done;
        jobs[2].state = JobState::Failed("nope".into());
        jobs[3].state = JobState::Interrupted;

        let saved = to_save(&jobs);
        let urls: Vec<&str> = saved.iter().map(|s| s.url.as_str()).collect();
        assert_eq!(urls, ["a", "d"], "done and failed are not outstanding work");
        assert_eq!(saved[1].mode, Mode::Auto);
    }

    #[test]
    fn a_restored_job_waits_to_be_asked() {
        let job = Job::restored(
            Saved {
                url: "https://example.com/v".into(),
                mode: Mode::Audio,
                overrides: JobOverrides {
                    whole_playlist: true,
                    height: Some(720),
                    ..Default::default()
                },
                title: "something".into(),
                // A queue written before presets existed.
                shape: None,
            },
            &Settings::default(),
        );
        assert_eq!(job.state, JobState::Interrupted);
        assert!(job.state.is_resumable());
        // Terminal keeps it out of the running count and gives it a resume
        // button, but it is not finished work.
        assert!(job.state.is_terminal());
        assert_eq!(job.mode, Mode::Audio);
        assert_eq!(job.overrides.height, Some(720));
        assert_eq!(job.title, "something");
    }
}
