use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Declares a small closed-set enum with display labels and an ordered list,
/// which is what every pill row and dropdown in the settings UI is built from.
macro_rules! choice_enum {
    (
        $(#[$meta:meta])*
        $name:ident { $($variant:ident => $label:expr),+ $(,)? }
        default: $default:ident
    ) => {
        $(#[$meta])*
        #[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            pub fn label(&self) -> &'static str {
                match self { $($name::$variant => $label),+ }
            }
        }

        impl Default for $name {
            fn default() -> Self { $name::$default }
        }
    };
}

choice_enum! {
    /// What Snag pulls out of a link: everything, audio only, or video with no sound.
    Mode {
        Auto => "auto",
        Audio => "audio",
        Mute => "mute",
    }
    default: Auto
}

impl Mode {
    pub fn hint(&self) -> &'static str {
        match self {
            Mode::Auto => "video + audio, merged into one file",
            Mode::Audio => "audio track only",
            Mode::Mute => "video only, audio track dropped",
        }
    }
}

choice_enum! {
    VideoQuality {
        Max => "8k+",
        Q2160 => "4k",
        Q1440 => "1440p",
        Q1080 => "1080p",
        Q720 => "720p",
        Q480 => "480p",
        Q360 => "360p",
        Q240 => "240p",
        Q144 => "144p",
    }
    default: Q1080
}

impl VideoQuality {
    /// Pixel height cap, or None for "take the best there is".
    pub fn height(&self) -> Option<u32> {
        match self {
            VideoQuality::Max => None,
            VideoQuality::Q2160 => Some(2160),
            VideoQuality::Q1440 => Some(1440),
            VideoQuality::Q1080 => Some(1080),
            VideoQuality::Q720 => Some(720),
            VideoQuality::Q480 => Some(480),
            VideoQuality::Q360 => Some(360),
            VideoQuality::Q240 => Some(240),
            VideoQuality::Q144 => Some(144),
        }
    }
}

choice_enum! {
    VideoCodec {
        H264 => "h264 + aac",
        Av1 => "av1 + opus",
        Vp9 => "vp9 + opus",
    }
    default: H264
}

impl VideoCodec {
    /// yt-dlp `--format-sort` codec token.
    pub fn sort_token(&self) -> &'static str {
        match self {
            VideoCodec::H264 => "vcodec:h264",
            VideoCodec::Av1 => "vcodec:av01",
            VideoCodec::Vp9 => "vcodec:vp9",
        }
    }
    pub fn audio_sort_token(&self) -> &'static str {
        match self {
            VideoCodec::H264 => "acodec:aac",
            _ => "acodec:opus",
        }
    }
    pub fn natural_container(&self) -> &'static str {
        match self {
            VideoCodec::H264 => "mp4",
            _ => "webm",
        }
    }
    pub fn note(&self) -> &'static str {
        match self {
            VideoCodec::H264 => "best compatibility, average quality. max quality is 1080p.",
            VideoCodec::Av1 => "best quality and efficiency. supports 8k & HDR.",
            VideoCodec::Vp9 => "same quality as av1, but file is ~2x bigger. supports 4k & HDR.",
        }
    }
}

choice_enum! {
    Container {
        Auto => "auto",
        Mp4 => "mp4",
        Webm => "webm",
        Mkv => "mkv",
        Mov => "mov",
    }
    default: Auto
}

impl Container {
    /// Resolve `auto` against the codec the user picked.
    pub fn resolve(&self, codec: VideoCodec) -> &'static str {
        match self {
            Container::Auto => codec.natural_container(),
            Container::Mp4 => "mp4",
            Container::Webm => "webm",
            Container::Mkv => "mkv",
            Container::Mov => "mov",
        }
    }

    /// Whether this container can hold what the codec setting downloads.
    /// Remuxing into one that cannot is an ffmpeg failure at the very end of
    /// a download, after all the waiting.
    pub fn holds(&self, codec: VideoCodec) -> bool {
        match self {
            Container::Auto | Container::Mkv | Container::Mp4 => true,
            // webm is vp8/vp9/av1 with opus/vorbis and nothing else.
            Container::Webm => codec != VideoCodec::H264,
            // mov takes vp9 and av1 badly and opus not at all.
            Container::Mov => codec == VideoCodec::H264,
        }
    }

    /// The codec to download instead when this container cannot hold the
    /// one the settings ask for.
    pub fn fitting_codec(&self, codec: VideoCodec) -> VideoCodec {
        if self.holds(codec) {
            codec
        } else if *self == Container::Webm {
            VideoCodec::Vp9
        } else {
            VideoCodec::H264
        }
    }
}

choice_enum! {
    AudioFormat {
        Best => "best",
        Mp3 => "mp3",
        M4a => "m4a",
        Ogg => "ogg",
        Opus => "opus",
        Flac => "flac",
        Wav => "wav",
    }
    default: Mp3
}

impl AudioFormat {
    /// The value passed to `--audio-format`.
    pub fn ytdlp_value(&self) -> &'static str {
        match self {
            AudioFormat::Best => "best",
            AudioFormat::Mp3 => "mp3",
            AudioFormat::M4a => "m4a",
            AudioFormat::Ogg => "vorbis",
            AudioFormat::Flac => "flac",
            AudioFormat::Wav => "wav",
            AudioFormat::Opus => "opus",
        }
    }
    /// True when the format is re-encoded, so bitrate actually applies.
    pub fn is_lossy(&self) -> bool {
        matches!(
            self,
            AudioFormat::Mp3 | AudioFormat::M4a | AudioFormat::Ogg | AudioFormat::Opus
        )
    }
}

choice_enum! {
    AudioBitrate {
        K320 => "320kb/s",
        K256 => "256kb/s",
        K128 => "128kb/s",
        K96 => "96kb/s",
        K64 => "64kb/s",
        K8 => "8kb/s",
    }
    default: K128
}

impl AudioBitrate {
    pub fn kbps(&self) -> u32 {
        match self {
            AudioBitrate::K320 => 320,
            AudioBitrate::K256 => 256,
            AudioBitrate::K128 => 128,
            AudioBitrate::K96 => 96,
            AudioBitrate::K64 => 64,
            AudioBitrate::K8 => 8,
        }
    }
}

choice_enum! {
    UpdateCheck {
        Never => "never",
        OnLaunch => "on launch",
        Daily => "daily",
        Weekly => "weekly",
    }
    default: OnLaunch
}

impl UpdateCheck {
    /// Seconds that must pass before another check is due, or None to never check.
    pub fn interval_secs(&self) -> Option<u64> {
        match self {
            UpdateCheck::Never => None,
            UpdateCheck::OnLaunch => Some(0),
            UpdateCheck::Daily => Some(60 * 60 * 24),
            UpdateCheck::Weekly => Some(60 * 60 * 24 * 7),
        }
    }
}

choice_enum! {
    Accent {
        Mono => "mono",
        Blue => "blue",
        Purple => "purple",
        Green => "green",
        Orange => "orange",
        Pink => "pink",
    }
    default: Mono
}

choice_enum! {
    ThemeMode {
        Dark => "dark",
        Dim => "dim",
        Light => "light",
    }
    default: Dark
}

choice_enum! {
    /// What encodes video when a clip has to be re-encoded.
    ///
    /// Only the exact cut re-encodes; everything else snag does with ffmpeg
    /// copies streams, and a gif is palette work no gpu helps with.
    VideoEncoder {
        Software => "software",
        Nvidia => "nvidia",
        Intel => "intel",
        Amd => "amd",
    }
    default: Software
}

impl VideoEncoder {
    /// The ffmpeg encoder this stands for, or None for the cpu.
    pub fn ffmpeg_name(&self) -> Option<&'static str> {
        match self {
            VideoEncoder::Software => None,
            VideoEncoder::Nvidia => Some("h264_nvenc"),
            VideoEncoder::Intel => Some("h264_qsv"),
            VideoEncoder::Amd => Some("h264_amf"),
        }
    }

    pub fn hint(&self) -> &'static str {
        match self {
            VideoEncoder::Software => "the cpu, with x264. the smallest file for the quality, and the only one that works everywhere.",
            VideoEncoder::Nvidia => "nvenc, on a geforce or quadro. much faster on most machines; the file comes out two to three times larger.",
            VideoEncoder::Intel => "quick sync, on the intel graphics most laptops have. faster than a slow cpu, slower than a fast one.",
            VideoEncoder::Amd => "amf, on a radeon. faster on most machines, larger files.",
        }
    }
}

choice_enum! {
    CookieBrowser {
        None => "none",
        Chrome => "chrome",
        Edge => "edge",
        Firefox => "firefox",
        Brave => "brave",
        Opera => "opera",
        Vivaldi => "vivaldi",
    }
    default: None
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Appearance {
    pub theme: ThemeMode,
    pub accent: Accent,
    pub ui_scale: f32,
    pub compact_queue: bool,
    /// Hovers that fade, selections that slide, screens that arrive. On by
    /// default; off is a flat instant interface, which is what some people
    /// want and what some machines need.
    pub animations: bool,
    /// Snow and a hat on the logo around the new year. See `festive`.
    pub holiday_snow: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            accent: Accent::Mono,
            ui_scale: 1.0,
            compact_queue: false,
            animations: true,
            holiday_snow: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct VideoSettings {
    pub quality: VideoQuality,
    pub codec: VideoCodec,
    pub container: Container,
    pub allow_h265: bool,
    pub prefer_free_formats: bool,
    pub max_fps: u32,
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            quality: VideoQuality::Q1080,
            codec: VideoCodec::H264,
            container: Container::Auto,
            allow_h265: false,
            prefer_free_formats: false,
            max_fps: 0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct AudioSettings {
    pub format: AudioFormat,
    pub bitrate: AudioBitrate,
    pub prefer_better_quality: bool,
    pub dub_language: String,
    pub normalize_loudness: bool,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            format: AudioFormat::Mp3,
            bitrate: AudioBitrate::K128,
            prefer_better_quality: false,
            dub_language: "original".into(),
            normalize_loudness: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct MetadataSettings {
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    pub embed_chapters: bool,
    pub embed_subtitles: bool,
    /// Save subtitles next to the media file as well.
    pub write_subtitle_files: bool,
    /// Let a site's machine transcript count as a subtitle. Most videos have
    /// nothing else, so without this both of the above usually find nothing.
    pub include_auto_subs: bool,
    pub subtitle_languages: String,
    pub write_thumbnail_file: bool,
    /// Write one file per chapter alongside the whole thing.
    pub split_chapters: bool,
    pub sponsorblock_remove: bool,
    pub keep_original_date: bool,
}

impl Default for MetadataSettings {
    fn default() -> Self {
        Self {
            embed_metadata: true,
            embed_thumbnail: true,
            embed_chapters: false,
            embed_subtitles: false,
            write_subtitle_files: false,
            include_auto_subs: true,
            subtitle_languages: "en".into(),
            write_thumbnail_file: false,
            split_chapters: false,
            sponsorblock_remove: false,
            keep_original_date: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct ProcessingSettings {
    pub download_dir: PathBuf,
    pub output_template: String,
    pub restrict_filenames: bool,
    pub overwrite_existing: bool,
    /// Keep a list of every video Snag downloads, and skip the ones already
    /// on it. Off by default: it changes what pasting a link does, so it has
    /// to be asked for.
    pub skip_downloaded: bool,
    pub keep_source_after_remux: bool,
    pub max_concurrent_jobs: usize,
    pub concurrent_fragments: u32,
    /// What encodes an exact cut. Software unless someone chooses otherwise,
    /// because it is the one that cannot fail for want of hardware.
    pub video_encoder: VideoEncoder,
}

impl Default for ProcessingSettings {
    fn default() -> Self {
        Self {
            download_dir: crate::util::default_download_dir(),
            output_template: "%(title)s.%(ext)s".into(),
            restrict_filenames: false,
            overwrite_existing: false,
            skip_downloaded: false,
            keep_source_after_remux: true,
            max_concurrent_jobs: 2,
            concurrent_fragments: 4,
            video_encoder: VideoEncoder::Software,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct NetworkSettings {
    pub proxy: String,
    pub rate_limit: String,
    pub retries: u32,
    pub socket_timeout: u32,
    pub cookies_from_browser: CookieBrowser,
    pub cookie_file: String,
    /// Only hand the cookies to YouTube links. On by default: signing in is a
    /// YouTube feature here, and a session should not be offered to sites
    /// that were never part of the bargain.
    pub cookies_youtube_only: bool,
    pub user_agent: String,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            proxy: String::new(),
            rate_limit: String::new(),
            retries: 10,
            socket_timeout: 20,
            cookies_from_browser: CookieBrowser::None,
            cookie_file: String::new(),
            cookies_youtube_only: true,
            user_agent: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct BackgroundSettings {
    /// Closing the window hides Snag to the tray instead of quitting it.
    pub run_in_background: bool,
    /// Watch the clipboard and offer links as they are copied.
    pub watch_clipboard: bool,
    /// Bring the window back when a link is copied. Off by default: hiding
    /// Snag is a request to be left alone.
    pub show_on_copied_link: bool,
    /// Download a copied link straight away rather than offering it. The
    /// fastest way to use Snag and the one that takes a decision away, so
    /// off unless asked for.
    pub auto_download_copied: bool,
    /// Start with the computer, in the tray.
    pub start_with_windows: bool,
    /// Go straight to the tray at launch instead of opening a window.
    pub start_in_tray: bool,
    /// Desktop notifications: a download finishing or failing while Snag is
    /// not the window in front, and a copied link while it is hidden. On by
    /// default, since a download is exactly the kind of thing you walk away
    /// from.
    pub notifications: bool,
}

impl Default for BackgroundSettings {
    fn default() -> Self {
        Self {
            run_in_background: false,
            watch_clipboard: false,
            show_on_copied_link: false,
            auto_download_copied: false,
            start_with_windows: false,
            start_in_tray: false,
            notifications: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct UpdaterSettings {
    pub check: UpdateCheck,
    pub auto_install: bool,
    pub last_check_unix: u64,
    /// Whether the same schedule also looks for a newer Snag.
    pub check_app: bool,
}

impl Default for UpdaterSettings {
    fn default() -> Self {
        Self {
            check: UpdateCheck::OnLaunch,
            auto_install: false,
            last_check_unix: 0,
            check_app: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct AdvancedSettings {
    pub ytdlp_path: String,
    pub ffmpeg_path: String,
    pub extra_args: String,
    pub verbose_log: bool,
    pub ignore_playlists: bool,
}

impl Default for AdvancedSettings {
    fn default() -> Self {
        Self {
            ytdlp_path: String::new(),
            ffmpeg_path: String::new(),
            extra_args: String::new(),
            verbose_log: false,
            ignore_playlists: true,
        }
    }
}

/// A named set of the choices that decide what a download *is*: which
/// format, at what quality, with which extras, and where it lands. Not the
/// machinery around it, so a preset never carries your proxy or the path to
/// yt-dlp: those are the same whatever you are downloading, and a queued job
/// picking up a stale copy of them would be a bug rather than a feature.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Preset {
    pub name: String,
    pub mode: Mode,
    pub video: VideoSettings,
    pub audio: AudioSettings,
    pub metadata: MetadataSettings,
    /// Where these downloads go. Empty means wherever the main setting says,
    /// which is what most presets want.
    pub download_dir: String,
}

impl Preset {
    /// Take the shape of what is set right now.
    pub fn capture(name: impl Into<String>, mode: Mode, s: &Settings) -> Self {
        Self {
            name: name.into(),
            mode,
            video: s.video.clone(),
            audio: s.audio.clone(),
            metadata: s.metadata.clone(),
            download_dir: String::new(),
        }
    }

    /// Whether this is the shape currently set, which is what makes one of
    /// the preset buttons light up rather than none of them.
    pub fn matches(&self, mode: Mode, s: &Settings) -> bool {
        self.mode == mode
            && self.video == s.video
            && self.audio == s.audio
            && self.metadata == s.metadata
            && (self.download_dir.is_empty()
                || Path::new(&self.download_dir) == s.processing.download_dir)
    }

    /// A name that can be told apart from the others, and from nothing.
    pub fn tidy_name(&self) -> String {
        let name = self.name.trim();
        if name.is_empty() {
            "unnamed".to_string()
        } else {
            name.chars().take(24).collect()
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Settings {
    /// False until the first-run setup has been completed once.
    pub setup_done: bool,
    pub appearance: Appearance,
    pub video: VideoSettings,
    pub audio: AudioSettings,
    pub metadata: MetadataSettings,
    pub processing: ProcessingSettings,
    pub background: BackgroundSettings,
    pub network: NetworkSettings,
    pub updater: UpdaterSettings,
    pub advanced: AdvancedSettings,
    /// Saved shapes, in the order they are shown.
    pub presets: Vec<Preset>,
}

impl Settings {
    /// Set everything a preset covers, leaving everything else alone.
    /// Returns the mode it asks for, which lives outside the settings.
    pub fn apply_preset(&mut self, preset: &Preset) -> Mode {
        self.video = preset.video.clone();
        self.audio = preset.audio.clone();
        self.metadata = preset.metadata.clone();
        if !preset.download_dir.trim().is_empty() {
            self.processing.download_dir = PathBuf::from(preset.download_dir.trim());
        }
        preset.mode
    }

    pub fn config_dir() -> PathBuf {
        crate::bootstrap::config_dir()
    }

    /// yt-dlp's list of what has been downloaded, one "site id" per line.
    pub fn download_archive() -> PathBuf {
        Self::config_dir().join("downloaded.txt")
    }

    pub fn config_path() -> PathBuf {
        Self::config_dir().join("settings.json")
    }

    /// Load the settings, along with a warning if the file was unreadable.
    ///
    /// A corrupt file is never silently discarded: it is kept alongside so it
    /// can be salvaged, and the caller is told, rather than the user quietly
    /// losing every setting and being dropped back into first-run setup.
    pub fn load() -> (Self, Option<String>) {
        let path = Self::config_path();
        let raw = match std::fs::read_to_string(&path) {
            Ok(raw) => raw,
            // No file yet simply means this is a first run.
            Err(_) => return (Self::default(), None),
        };

        match serde_json::from_str(&raw) {
            Ok(settings) => (settings, None),
            Err(e) => {
                // Copied aside rather than moved: a later read (the window
                // after `--print-command`, say) must still find it broken and
                // say so. The first save of the defaults replaces it.
                let kept = path.with_extension("json.invalid");
                let note = match std::fs::copy(&path, &kept) {
                    Ok(_) => format!(
                        "settings could not be read ({e}), so defaults are in use. the old file was kept as {}",
                        kept.display()
                    ),
                    Err(_) => format!("settings could not be read ({e}), so defaults are in use"),
                };
                (Self::default(), Some(note))
            }
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let raw = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::util::write_atomic(&Self::config_path(), raw.as_bytes()).map_err(|e| e.to_string())
    }

    /// Path to the yt-dlp binary: the override if set, otherwise whatever is on PATH.
    pub fn ytdlp_bin(&self) -> String {
        let p = self.advanced.ytdlp_path.trim();
        if !p.is_empty() {
            return p.to_string();
        }
        // No path was pinned, but Snag installed one of its own: use it.
        // Setup only pins the path when the install and the "start using
        // snag" click happen in the same run, so installing, closing Snag
        // and coming back left a copy that setup showed as found and every
        // download then failed to run, looking for yt-dlp on PATH instead.
        let managed = crate::bootstrap::managed_bin_dir().join(crate::installer::local_name());
        if managed.is_file() {
            return managed.display().to_string();
        }
        "yt-dlp".into()
    }

    /// What to run for ffmpeg: whatever was set by hand, else wherever it
    /// was found, else the bare name and hope PATH has it.
    pub fn ffmpeg_bin(&self) -> String {
        let p = self.advanced.ffmpeg_path.trim();
        if !p.is_empty() {
            return p.to_string();
        }
        crate::installer::found_ffmpeg().unwrap_or_else(|| "ffmpeg".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audio_preset() -> Preset {
        let mut s = Settings::default();
        s.audio.format = AudioFormat::Mp3;
        s.audio.bitrate = AudioBitrate::K320;
        Preset::capture("music", Mode::Audio, &s)
    }

    #[test]
    fn a_preset_is_what_was_set_when_it_was_saved() {
        let mut now = Settings::default();
        now.video.quality = VideoQuality::Q360;
        let preset = Preset::capture("small", Mode::Auto, &now);

        // Moving on does not change what the preset holds...
        now.video.quality = VideoQuality::Q1080;
        assert_eq!(preset.video.quality, VideoQuality::Q360);
        assert!(!preset.matches(Mode::Auto, &now));

        // ...and going back to it puts everything where it was.
        let mode = now.apply_preset(&preset);
        assert_eq!(mode, Mode::Auto);
        assert_eq!(now.video.quality, VideoQuality::Q360);
        assert!(preset.matches(mode, &now));
    }

    #[test]
    fn a_preset_leaves_the_machinery_alone() {
        let mut now = Settings::default();
        now.advanced.ytdlp_path = "C:/tools/yt-dlp.exe".into();
        now.network.proxy = "http://127.0.0.1:8080".into();
        now.processing.max_concurrent_jobs = 5;

        now.apply_preset(&audio_preset());

        // Where yt-dlp is and how to reach the network are facts about this
        // machine, not about what you are downloading.
        assert_eq!(now.advanced.ytdlp_path, "C:/tools/yt-dlp.exe");
        assert_eq!(now.network.proxy, "http://127.0.0.1:8080");
        assert_eq!(now.processing.max_concurrent_jobs, 5);
        assert_eq!(now.audio.format, AudioFormat::Mp3);
    }

    /// The reason a job carries its own shape: queue something as audio,
    /// switch to video, and the job that has not started yet is still audio.
    #[test]
    fn a_queued_shape_survives_the_settings_changing_under_it() {
        let shape = audio_preset();

        let mut later = Settings::default();
        later.video.quality = VideoQuality::Q1080;
        later.audio.format = AudioFormat::Opus;

        let mut for_this_job = later.clone();
        let mode = for_this_job.apply_preset(&shape);

        let args = crate::ytdlp::build_args(
            "https://example.test/v",
            mode,
            crate::jobs::JobOverrides::default(),
            &for_this_job,
        );
        assert!(
            args.windows(2)
                .any(|w| w[0] == "--audio-format" && w[1] == "mp3"),
            "the job kept the format it was queued with: {args:?}"
        );
        // And the settings themselves were not dragged back in time.
        assert_eq!(later.audio.format, AudioFormat::Opus);
    }
}
