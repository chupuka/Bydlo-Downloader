use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    BestMp4,
    FullHd60,
    AudioOnly,
    Original,
}

impl Preset {
    pub fn all() -> [Preset; 4] {
        [
            Preset::BestMp4,
            Preset::FullHd60,
            Preset::AudioOnly,
            Preset::Original,
        ]
    }

    pub fn name(self) -> &'static str {
        match self {
            Preset::BestMp4 => "best_mp4",
            Preset::FullHd60 => "full_hd_60",
            Preset::AudioOnly => "audio_only",
            Preset::Original => "original",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "best_mp4" => Some(Preset::BestMp4),
            "full_hd_60" => Some(Preset::FullHd60),
            "audio_only" => Some(Preset::AudioOnly),
            "original" => Some(Preset::Original),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Preset::BestMp4 => "Лучшее видео MP4",
            Preset::FullHd60 => "1080p60",
            Preset::AudioOnly => "Только аудио (макс. качество)",
            Preset::Original => "Без перекодировки",
        }
    }

    pub fn args(self) -> Vec<String> {
        match self {
            Preset::BestMp4 => vec![
                "-f".to_string(),
                "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/b".to_string(),
                "--merge-output-format".to_string(),
                "mp4".to_string(),
            ],
            Preset::FullHd60 => vec![
                "-f".to_string(),
                "bv*[height<=1080][fps<=60][ext=mp4]+ba[ext=m4a]/b[ext=mp4]/b".to_string(),
                "--merge-output-format".to_string(),
                "mp4".to_string(),
            ],
            Preset::AudioOnly => vec!["-x".to_string(), "--audio-quality".to_string(), "0".to_string()],
            Preset::Original => vec![
                "-f".to_string(),
                "bv*+ba/b".to_string(),
            ],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CookiesSource {
    None,
    Chrome,
    Edge,
    File(PathBuf),
}

impl CookiesSource {
    pub fn label(&self) -> &'static str {
        match self {
            CookiesSource::None => "Без кук",
            CookiesSource::Chrome => "Chrome",
            CookiesSource::Edge => "Edge",
            CookiesSource::File(_) => "Файл cookies.txt",
        }
    }

    pub fn mode(&self) -> &'static str {
        match self {
            CookiesSource::None => "none",
            CookiesSource::Chrome => "chrome",
            CookiesSource::Edge => "edge",
            CookiesSource::File(_) => "file",
        }
    }

    pub fn path(&self) -> Option<PathBuf> {
        match self {
            CookiesSource::File(path) => Some(path.clone()),
            _ => None,
        }
    }

    pub fn from_mode(mode: &str, path: Option<PathBuf>) -> Self {
        match mode {
            "chrome" => CookiesSource::Chrome,
            "edge" => CookiesSource::Edge,
            "file" => match path {
                Some(path) => CookiesSource::File(path),
                None => CookiesSource::None,
            },
            _ => CookiesSource::None,
        }
    }

    pub fn args(&self) -> Vec<String> {
        match self {
            CookiesSource::None => Vec::new(),
            CookiesSource::Chrome => vec!["--cookies-from-browser".to_string(), "chrome".to_string()],
            CookiesSource::Edge => vec!["--cookies-from-browser".to_string(), "edge".to_string()],
            CookiesSource::File(path) => vec!["--cookies".to_string(), path.to_string_lossy().into_owned()],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaInfo {
    pub title: String,
    pub channel: String,
    pub duration_secs: Option<u64>,
    pub thumbnail_url: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskStatus {
    Running,
    Merging,
    Done,
    Failed,
    Cancelled,
}

impl TaskStatus {
    pub fn is_terminal(self) -> bool {
        matches!(self, TaskStatus::Done | TaskStatus::Failed | TaskStatus::Cancelled)
    }
}

#[derive(Clone)]
pub struct DownloadTask {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub preset_label: &'static str,
    pub preset: Preset,
    pub proxy: Option<String>,
    pub cookies: CookiesSource,
    pub dest_dir: PathBuf,
    pub status: TaskStatus,
    pub stage: String,
    pub percent: f32,
    pub speed: String,
    pub size_text: String,
    pub eta: String,
    pub output_file: Option<PathBuf>,
    pub deleted_to_trash: bool,
    pub copied_at: Option<std::time::Instant>,
    pub error: String,
    pub channel: String,
    pub duration_secs: Option<u64>,
    pub texture: Option<egui::TextureHandle>,
    pub accent: egui::Color32,
    pub secondary_accent: egui::Color32,
}

impl DownloadTask {
    pub fn from_spec(spec: &DownloadSpec) -> Self {
        Self {
            id: spec.id,
            url: spec.url.clone(),
            title: spec.url.clone(),
            preset_label: spec.preset.label(),
            preset: spec.preset,
            proxy: spec.proxy.clone(),
            cookies: spec.cookies.clone(),
            dest_dir: spec.dest_dir.clone(),
            status: TaskStatus::Running,
            stage: "Скачивание".to_string(),
            percent: 0.0,
            speed: String::new(),
            size_text: String::new(),
            eta: String::new(),
            output_file: None,
            deleted_to_trash: false,
            copied_at: None,
            error: String::new(),
            channel: String::new(),
            duration_secs: None,
            texture: None,
            accent: crate::theme::ACCENT,
            secondary_accent: crate::theme::SECONDARY_ACCENT,
        }
    }
}

#[derive(Clone, Debug)]
pub struct DownloadSpec {
    pub id: u64,
    pub url: String,
    pub preset: Preset,
    pub proxy: Option<String>,
    pub cookies: CookiesSource,
    pub dest_dir: PathBuf,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct AppConfig {
    pub dest_dir: String,
    pub preset: String,
    pub proxy_enabled: bool,
    pub proxy: String,
    pub cookies_mode: String,
    pub cookies_path: Option<String>,
    pub effects_enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    YtDlp,
    Ffmpeg,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolUpdateInfo {
    pub lag_days: Option<i64>,
    pub latest: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ToolUpdateState {
    #[default]
    Unknown,
    UpToDate,
    Outdated(ToolUpdateInfo),
}

#[derive(Clone, Debug)]
pub enum WorkerEvent {
    YtVersion(Option<String>),
    FfmpegVersion(Option<String>),
    YtUpdateState(ToolUpdateState),
    FfmpegUpdateState(ToolUpdateState),
    ToolProgress {
        tool: ToolKind,
        percent: Option<f32>,
        unpacking: bool,
    },
    YtUpdating(bool),
    FfmpegUpdating(bool),
    Log(String),
    TaskProgress {
        id: u64,
        percent: f32,
        speed: String,
        downloaded: String,
        total: String,
        eta: String,
    },
    TaskStage {
        id: u64,
        stage: String,
    },
    TaskDestination {
        id: u64,
        path: PathBuf,
    },
    TaskFinished {
        id: u64,
        success: bool,
        message: String,
    },
    MediaInfo {
        url: String,
        info: MediaInfo,
    },
    ThumbnailBytes {
        url: String,
        bytes: Vec<u8>,
    },
    MediaInfoFailed {
        url: String,
        message: String,
    },
}
