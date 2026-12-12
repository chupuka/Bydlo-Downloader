use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{
    CentralPanel, Color32, ComboBox, CornerRadius, CursorIcon, Frame, Id, Key,
    Margin, Panel, PointerButton, Pos2, Rect, ResizeDirection, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, TextEdit, TextureHandle, Ui, ViewportCommand, pos2, vec2,
};
use tokio::runtime::Runtime;
use tokio::sync::mpsc::{Receiver, Sender, channel};

use crate::models::{
    AppConfig, CookiesSource, DownloadSpec, DownloadTask, MediaInfo, Preset, TaskStatus, ToolKind,
    ToolUpdateState, WorkerEvent,
};
use crate::theme::{
    ACCENT, BG, BORDER, DANGER, DOT_BAD, DOT_OK, PANEL, SECONDARY_ACCENT, SUCCESS, WARNING,
    WEAK_TEXT, lerp_color,
};
use crate::widgets::{
    ProgressBar, animated_accent, animated_button, animated_button_width, animated_button_with_rect, app_logo,
    LiquidBackground, animated_color, card, card_with_status, cover_image, paint_cover_backdrop,
    tool_update_button,
    pill, placeholder_line, progress_bar, proxy_checkbox, segmented_control, shimmer_placeholder,
    short_path, short_text, speed_wave, static_placeholder, status_dot,
};
use crate::{theme, tools, worker};

#[derive(Clone, Copy, PartialEq, Eq)]
enum WindowKind {
    Minimize,
    Maximize,
    Restore,
    Close,
}

enum TaskAction {
    Cancel(u64),
    Remove(u64),
    Retry(u64),
    OpenFolder(PathBuf),
    CopyToClipboard(u64),
    Recycle(u64),
}

pub struct BydloApp {
    runtime: std::sync::Arc<Runtime>,
    tx: Sender<WorkerEvent>,
    rx: Receiver<WorkerEvent>,
    yt_version: String,
    ffmpeg_version: String,
    update_yt_busy: bool,
    update_ffmpeg_busy: bool,
    yt_update_state: ToolUpdateState,
    ffmpeg_update_state: ToolUpdateState,
    yt_progress: Option<f32>,
    ffmpeg_progress: Option<f32>,
    yt_unpacking: bool,
    ffmpeg_unpacking: bool,
    yt_success_at: Option<Instant>,
    ffmpeg_success_at: Option<Instant>,
    yt_was_missing: bool,
    ffmpeg_was_missing: bool,
    config_key: String,
    was_focused: bool,
    last_clipboard_url: String,
    url: String,
    preset: Preset,
    proxy_enabled: bool,
    proxy: String,
    dest_dir: PathBuf,
    tasks: Vec<DownloadTask>,
    handles: HashMap<u64, tokio::task::AbortHandle>,
    next_id: u64,
    logs: Vec<String>,
    logs_open: bool,
    status_line: String,
    maximized: bool,
    last_bar_click: Option<(f64, Pos2)>,
    yt_found: Option<bool>,
    ffmpeg_found: Option<bool>,
    cookies: CookiesSource,
    content_width: f32,
    media_url: String,
    media_info: Option<MediaInfo>,
    media_texture: Option<TextureHandle>,
    media_blur_texture: Option<TextureHandle>,
    media_fetching: bool,
    media_handle: Option<tokio::task::AbortHandle>,
    url_seen: String,
    url_changed_at: Instant,
    target_accent: Color32,
    media_accent: Color32,
    target_secondary_accent: Color32,
    media_secondary_accent: Color32,
    liquid_bg: LiquidBackground,
    media_thumbnail_pending: bool,
    media_thumbnail_since: Option<Instant>,
    task_entrance_seen: HashSet<u64>,
    effects_enabled: bool,
    cjk_font_loaded: bool,
}

fn config_path() -> PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("Bydlo").join("config.json");
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        return PathBuf::from(profile)
            .join("AppData")
            .join("Roaming")
            .join("Bydlo")
            .join("config.json");
    }
    PathBuf::from("config.json")
}

fn load_config() -> Option<AppConfig> {
    let text = std::fs::read_to_string(config_path()).ok()?;
    serde_json::from_str(&text).ok()
}

fn default_download_dir() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        return PathBuf::from(profile).join("Downloads");
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn clipboard_url() -> Option<String> {
    let mut clipboard = arboard::Clipboard::new().ok()?;
    let text = clipboard.get_text().ok()?;
    let trimmed = text.trim().to_string();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        Some(trimmed)
    } else {
        None
    }
}

fn status_color(task: &DownloadTask) -> Color32 {
    match task.status {
        TaskStatus::Running => lerp_color(ACCENT, task.accent, 0.45),
        TaskStatus::Merging => WARNING,
        TaskStatus::Done => SUCCESS,
        TaskStatus::Failed => DANGER,
        TaskStatus::Cancelled => WEAK_TEXT,
    }
}

fn status_text(task: &DownloadTask) -> String {
    match task.status {
        TaskStatus::Running => {
            if task.stage.is_empty() {
                "Скачивание".to_string()
            } else {
                task.stage.clone()
            }
        }
        TaskStatus::Merging => "Склейка FFmpeg".to_string(),
        TaskStatus::Done => "Готово".to_string(),
        TaskStatus::Failed => "Ошибка".to_string(),
        TaskStatus::Cancelled => "Отменено".to_string(),
    }
}

fn is_valid_url(text: &str) -> bool {
    let trimmed = text.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return false;
    }
    if trimmed.contains(char::is_whitespace) {
        return false;
    }
    let after_scheme = trimmed.split("://").nth(1).unwrap_or("");
    let host = after_scheme.split('/').next().unwrap_or("");
    host.len() >= 4 && host.contains('.')
}

fn format_duration(secs: u64) -> String {
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

fn media_meta(info: &MediaInfo) -> String {
    let mut meta: Vec<String> = Vec::new();
    if !info.channel.is_empty() {
        meta.push(info.channel.clone());
    }
    if let Some(secs) = info.duration_secs {
        meta.push(format_duration(secs));
    }
    meta.join(" • ")
}

fn blurred_cover(img: &image::DynamicImage) -> egui::ColorImage {
    let small = img
        .resize_exact(48, 48, image::imageops::FilterType::Triangle)
        .to_rgb8();
    let n = 48usize;
    let mut px: Vec<[f32; 3]> = small
        .pixels()
        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
        .collect();
    for _ in 0..3 {
        let mut horiz = vec![[0.0f32; 3]; n * n];
        for y in 0..n {
            for x in 0..n {
                let mut acc = [0.0f32; 3];
                for d in -2i32..=2 {
                    let sx = (x as i32 + d).clamp(0, 47) as usize;
                    let p = px[y * n + sx];
                    acc[0] += p[0];
                    acc[1] += p[1];
                    acc[2] += p[2];
                }
                horiz[y * n + x] = [acc[0] / 5.0, acc[1] / 5.0, acc[2] / 5.0];
            }
        }
        let mut out = vec![[0.0f32; 3]; n * n];
        for y in 0..n {
            for x in 0..n {
                let mut acc = [0.0f32; 3];
                for d in -2i32..=2 {
                    let sy = (y as i32 + d).clamp(0, 47) as usize;
                    let p = horiz[sy * n + x];
                    acc[0] += p[0];
                    acc[1] += p[1];
                    acc[2] += p[2];
                }
                out[y * n + x] = [acc[0] / 5.0, acc[1] / 5.0, acc[2] / 5.0];
            }
        }
        px = out;
    }
    let pixels = px
        .iter()
        .map(|p| Color32::from_rgb(p[0] as u8, p[1] as u8, p[2] as u8))
        .collect();
    egui::ColorImage::new([48, 48], pixels)
}

fn decode_thumbnail(bytes: &[u8], ctx: &egui::Context, url: &str) -> Option<(TextureHandle, Color32, Color32, TextureHandle)> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = img.resize(256, 144, image::imageops::FilterType::Triangle);
    let rgba = img.to_rgba8();
    let (accent, secondary_accent) = theme::accent_pair(rgba.as_raw());
    let size = [rgba.width() as usize, rgba.height() as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    let blur_image = blurred_cover(&img);
    Some((
        ctx.load_texture(format!("thumb-{url}"), image, egui::TextureOptions::default()),
        accent,
        secondary_accent,
        ctx.load_texture(format!("thumb-blur-{url}"), blur_image, egui::TextureOptions::default()),
    ))
}

fn edge_resize_at(viewport: Rect, pos: Pos2) -> Option<(ResizeDirection, CursorIcon)> {
    let edge = 6.0;
    let left = pos.x - viewport.left() < edge;
    let right = viewport.right() - pos.x < edge;
    let top = pos.y - viewport.top() < edge;
    let bottom = viewport.bottom() - pos.y < edge;
    match (top, bottom, left, right) {
        (true, _, true, _) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNorthWest)),
        (true, _, _, true) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNorthEast)),
        (_, true, true, _) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeSouthWest)),
        (_, true, _, true) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeSouthEast)),
        (true, _, _, _) => Some((ResizeDirection::North, CursorIcon::ResizeNorth)),
        (_, true, _, _) => Some((ResizeDirection::South, CursorIcon::ResizeSouth)),
        (_, _, true, _) => Some((ResizeDirection::West, CursorIcon::ResizeWest)),
        (_, _, _, true) => Some((ResizeDirection::East, CursorIcon::ResizeEast)),
        _ => None,
    }
}

fn running_details(task: &DownloadTask) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !task.size_text.is_empty() {
        parts.push(task.size_text.clone());
    }
    if !task.speed.is_empty() {
        parts.push(task.speed.clone());
    }
    if !task.eta.is_empty() {
        parts.push(format!("осталось {}", task.eta));
    }
    parts.join(" • ")
}

impl BydloApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let runtime = std::sync::Arc::new(
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("Не удалось создать tokio runtime"),
        );
        {
            let driver = runtime.clone();
            std::thread::spawn(move || {
                driver.block_on(async {
                    std::future::pending::<()>().await;
                });
            });
        }
        let (tx, rx) = channel(512);
        let url = clipboard_url().unwrap_or_default();
        let mut app = Self {
            runtime,
            tx: tx.clone(),
            rx,
            yt_version: "проверка…".to_string(),
            ffmpeg_version: "ffmpeg проверка…".to_string(),
            update_yt_busy: false,
            update_ffmpeg_busy: false,
            yt_update_state: ToolUpdateState::Unknown,
            ffmpeg_update_state: ToolUpdateState::Unknown,
            yt_progress: None,
            ffmpeg_progress: None,
            yt_unpacking: false,
            ffmpeg_unpacking: false,
            yt_success_at: None,
            ffmpeg_success_at: None,
            yt_was_missing: false,
            ffmpeg_was_missing: false,
            config_key: String::new(),
            was_focused: false,
            last_clipboard_url: String::new(),
            url,
            preset: Preset::BestMp4,
            proxy_enabled: false,
            proxy: String::new(),
            dest_dir: default_download_dir(),
            tasks: Vec::new(),
            handles: HashMap::new(),
            next_id: 1,
            logs: Vec::new(),
            logs_open: false,
            status_line: String::new(),
            maximized: false,
            last_bar_click: None,
            yt_found: None,
            ffmpeg_found: None,
            cookies: CookiesSource::None,
            content_width: 900.0,
            media_url: String::new(),
            media_info: None,
            media_texture: None,
            media_blur_texture: None,
            media_fetching: false,
            media_handle: None,
            url_seen: String::new(),
            url_changed_at: Instant::now(),
            target_accent: ACCENT,
            media_accent: ACCENT,
            target_secondary_accent: SECONDARY_ACCENT,
            media_secondary_accent: SECONDARY_ACCENT,
            liquid_bg: LiquidBackground::new(),
            media_thumbnail_pending: false,
            media_thumbnail_since: None,
            task_entrance_seen: HashSet::new(),
            effects_enabled: true,
            cjk_font_loaded: false,
        };
        app.last_clipboard_url = app.url.clone();
        if let Some(config) = load_config() {
            if !config.dest_dir.trim().is_empty() {
                app.dest_dir = PathBuf::from(config.dest_dir);
            }
            if let Some(preset) = Preset::from_name(&config.preset) {
                app.preset = preset;
            }
            app.proxy_enabled = config.proxy_enabled;
            app.proxy = config.proxy;
            app.effects_enabled = config.effects_enabled;
            app.cookies = CookiesSource::from_mode(
                &config.cookies_mode,
                config.cookies_path.map(PathBuf::from),
            );
        }
        app.config_key = app.config_key_value();
        if !app.url.is_empty() {
            app.push_log("Ссылка из буфера обмена автоматически подставлена в поле URL.".to_string());
        }
        worker::spawn_version_checks(&app.runtime, tx, cc.egui_ctx.clone());
        tools::spawn_latest_version_checks(&app.runtime, app.tx.clone(), cc.egui_ctx.clone());
        app
    }

    fn config_key_value(&self) -> String {
        let cookies_path = self
            .cookies
            .path()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        format!(
            "{}|{}|{}|{}|{}|{}|{}",
            self.dest_dir.display(),
            self.preset.name(),
            self.proxy_enabled,
            self.proxy,
            self.cookies.mode(),
            cookies_path,
            self.effects_enabled
        )
    }

    fn save_config(&self) {
        let config = AppConfig {
            dest_dir: self.dest_dir.display().to_string(),
            preset: self.preset.name().to_string(),
            proxy_enabled: self.proxy_enabled,
            proxy: self.proxy.clone(),
            cookies_mode: self.cookies.mode().to_string(),
            cookies_path: self.cookies.path().map(|path| path.display().to_string()),
            effects_enabled: self.effects_enabled,
        };
        let path = config_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(&config) {
            let _ = std::fs::write(&path, text);
        }
    }

    fn check_focus_clipboard(&mut self, focused: bool) {
        if !focused {
            self.was_focused = false;
            return;
        }
        if self.was_focused {
            return;
        }
        self.was_focused = true;
        let Some(text) = clipboard_url() else {
            return;
        };
        let trimmed = text.trim();
        if !is_valid_url(trimmed) {
            return;
        }
        if trimmed == self.last_clipboard_url || trimmed == self.url.trim() {
            return;
        }
        self.last_clipboard_url = trimmed.to_string();
        self.url = trimmed.to_string();
    }

    fn check_cjk_font(&mut self, ctx: &egui::Context) {
        if self.cjk_font_loaded {
            return;
        }
        let has_cjk_title = |title: &str| title.chars().any(|ch| ch as u32 > 0x2E00);
        let needs = self
            .media_info
            .as_ref()
            .map(|info| has_cjk_title(&info.title))
            .unwrap_or(false)
            || self.tasks.iter().any(|task| has_cjk_title(&task.title));
        if needs && theme::apply_cjk_font(ctx) {
            self.cjk_font_loaded = true;
        }
    }

    fn push_log(&mut self, line: String) {
        if line.trim().is_empty() {
            return;
        }
        self.logs.push(line);
        if self.logs.len() > 900 {
            self.logs.drain(0..300);
        }
    }

    fn task_mut(&mut self, id: u64) -> Option<&mut DownloadTask> {
        self.tasks.iter_mut().find(|t| t.id == id)
    }

    fn reset_media_accent(&mut self) {
        self.target_accent = ACCENT;
        self.media_accent = ACCENT;
        self.target_secondary_accent = SECONDARY_ACCENT;
        self.media_secondary_accent = SECONDARY_ACCENT;
    }

    fn clear_media_textures(&mut self) {
        self.media_texture = None;
        self.media_blur_texture = None;
    }

    fn fill_tasks_from_preview(&mut self, url: &str, info: Option<MediaInfo>, accent: Option<(Color32, Color32)>) -> Vec<u64> {
        let texture = self.media_texture.clone();
        let mut changed: Vec<u64> = Vec::new();
        for task in self.tasks.iter_mut() {
            if task.url != url || task.status.is_terminal() {
                continue;
            }
            if let Some(info) = &info {
                if !info.title.is_empty() {
                    task.title = info.title.clone();
                }
                if !info.channel.is_empty() {
                    task.channel = info.channel.clone();
                }
                if info.duration_secs.is_some() {
                    task.duration_secs = info.duration_secs;
                }
            }
            if let Some(texture) = &texture {
                let new_id = texture.id();
                let old_id = task.texture.as_ref().map(|current| current.id());
                if old_id != Some(new_id) {
                    changed.push(task.id);
                }
                task.texture = Some(texture.clone());
            }
            if let Some((accent, secondary_accent)) = accent {
                task.accent = accent;
                task.secondary_accent = secondary_accent;
            }
        }
        changed
    }

    fn seed_task_cover_fades(&mut self, ctx: &egui::Context, changed: &[u64]) {
        for id in changed {
            let texture_id = self
                .task_mut(*id)
                .and_then(|task| task.texture.as_ref().map(|texture| texture.id()));
            if let Some(texture_id) = texture_id {
                ctx.animate_value_with_time(
                    Id::unique(("task-cover-fade", *id, texture_id)),
                    0.0,
                    0.0,
                );
            }
        }
    }

    fn poll_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                WorkerEvent::YtVersion(version) => {
                    self.yt_found = Some(version.is_some());
                    self.yt_version = version.unwrap_or_else(|| "нет в PATH".to_string());
                }
                WorkerEvent::FfmpegVersion(version) => {
                    self.ffmpeg_found = Some(version.is_some());
                    self.ffmpeg_version = version.unwrap_or_else(|| "ffmpeg нет в PATH".to_string());
                }
                WorkerEvent::YtUpdateState(state) => {
                    self.yt_update_state = state;
                }
                WorkerEvent::FfmpegUpdateState(state) => {
                    self.ffmpeg_update_state = state;
                }
                WorkerEvent::ToolProgress {
                    tool,
                    percent,
                    unpacking,
                } => match tool {
                    ToolKind::YtDlp => {
                        self.yt_progress = percent;
                        self.yt_unpacking = unpacking;
                    }
                    ToolKind::Ffmpeg => {
                        self.ffmpeg_progress = percent;
                        self.ffmpeg_unpacking = unpacking;
                    }
                },
                WorkerEvent::YtUpdating(busy) => {
                    let finished = self.update_yt_busy && !busy;
                    self.update_yt_busy = busy;
                    if finished {
                        if self.yt_found == Some(true) {
                            self.yt_success_at = Some(Instant::now());
                            if self.yt_update_state == ToolUpdateState::Unknown {
                                self.yt_update_state = ToolUpdateState::UpToDate;
                            }
                        }
                        self.yt_progress = None;
                        self.yt_unpacking = false;
                        tools::spawn_latest_version_checks(&self.runtime, self.tx.clone(), ctx.clone());
                    }
                }
                WorkerEvent::FfmpegUpdating(busy) => {
                    let finished = self.update_ffmpeg_busy && !busy;
                    self.update_ffmpeg_busy = busy;
                    if finished {
                        if self.ffmpeg_found == Some(true) {
                            self.ffmpeg_success_at = Some(Instant::now());
                            if self.ffmpeg_update_state == ToolUpdateState::Unknown {
                                self.ffmpeg_update_state = ToolUpdateState::UpToDate;
                            }
                        }
                        self.ffmpeg_progress = None;
                        self.ffmpeg_unpacking = false;
                        tools::spawn_latest_version_checks(&self.runtime, self.tx.clone(), ctx.clone());
                    }
                }
                WorkerEvent::Log(line) => {
                    self.push_log(line);
                }
                WorkerEvent::TaskProgress {
                    id,
                    percent,
                    speed,
                    downloaded,
                    total,
                    eta,
                } => {
                    if let Some(task) = self.task_mut(id) {
                        if !task.status.is_terminal() {
                            task.percent = percent;
                            task.speed = speed;
                            task.eta = eta;
                            task.size_text = if downloaded.is_empty() && total.is_empty() {
                                String::new()
                            } else if total.is_empty() {
                                downloaded
                            } else {
                                format!("{downloaded} из {total}")
                            };
                            if task.status != TaskStatus::Merging {
                                task.stage = "Скачивание".to_string();
                                task.status = TaskStatus::Running;
                            }
                        }
                    }
                }
                WorkerEvent::TaskStage { id, stage } => {
                    if let Some(task) = self.task_mut(id) {
                        if !task.status.is_terminal() {
                            let merging = stage.contains("FFmpeg");
                            task.stage = stage;
                            task.status = if merging { TaskStatus::Merging } else { TaskStatus::Running };
                            if merging {
                                task.speed.clear();
                                task.eta.clear();
                            }
                        }
                    }
                }
                WorkerEvent::TaskDestination { id, path } => {
                    if let Some(task) = self.task_mut(id) {
                        task.title = path
                            .file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.display().to_string());
                        task.output_file = Some(path);
                    }
                }
                WorkerEvent::TaskFinished {
                    id,
                    success,
                    message,
                } => {
                    self.handles.remove(&id);
                    self.push_log(message.clone());
                    if let Some(task) = self.task_mut(id) {
                        if task.status != TaskStatus::Cancelled {
                            if success {
                                task.status = TaskStatus::Done;
                                task.percent = 100.0;
                                task.stage = "Завершено".to_string();
                                task.speed.clear();
                                task.eta.clear();
                                task.error.clear();
                                if task.output_file.is_none() {
                                    task.output_file = Some(task.dest_dir.clone());
                                }
                            } else {
                                task.status = TaskStatus::Failed;
                                task.stage = "Ошибка".to_string();
                                task.error = message;
                            }
                        }
                    }
                }
                WorkerEvent::MediaInfo { url, info } => {
                    if url == self.media_url {
                        self.media_fetching = false;
                        if self.media_texture.is_some() || info.thumbnail_url.trim().is_empty() {
                            self.media_thumbnail_pending = false;
                            self.media_thumbnail_since = None;
                        } else {
                            self.media_thumbnail_pending = true;
                            self.media_thumbnail_since = Some(Instant::now());
                        }
                        let changed = self.fill_tasks_from_preview(
                            &url,
                            Some(info.clone()),
                            if self.media_texture.is_some() {
                                Some((self.media_accent, self.media_secondary_accent))
                            } else {
                                None
                            },
                        );
                        self.seed_task_cover_fades(ctx, &changed);
                        if url == self.url.trim() {
                            self.media_info = Some(info);
                        }
                    }
                }
                WorkerEvent::ThumbnailBytes { url, bytes } => {
                    if url == self.media_url {
                        match decode_thumbnail(&bytes, ctx, &url) {
                            Some((texture, accent, secondary_accent, blur)) => {
                                self.media_texture = Some(texture);
                                self.media_blur_texture = Some(blur);
                                self.media_accent = accent;
                                self.target_accent = accent;
                                self.media_secondary_accent = secondary_accent;
                                self.target_secondary_accent = secondary_accent;
                                self.media_thumbnail_pending = false;
                                self.media_thumbnail_since = None;
                                ctx.animate_value_with_time(
                                    Id::unique(("preview-fade", url.as_str())),
                                    0.0,
                                    0.0,
                                );
                                let changed = self.fill_tasks_from_preview(
                                    &url,
                                    self.media_info.clone(),
                                    Some((accent, secondary_accent)),
                                );
                                self.seed_task_cover_fades(ctx, &changed);
                            }
                            None => {
                                self.media_thumbnail_pending = false;
                                self.media_thumbnail_since = None;
                                self.push_log(
                                    "Не удалось декодировать миниатюру видео.".to_string(),
                                );
                            }
                        }
                    }
                }
                WorkerEvent::MediaInfoFailed { url, message } => {
                    if url == self.media_url {
                        self.media_fetching = false;
                        self.media_thumbnail_pending = false;
                        self.media_thumbnail_since = None;
                        self.media_info = None;
                        self.clear_media_textures();
                        self.reset_media_accent();
                        self.push_log(format!("Не удалось получить информацию о видео: {message}"));
                    }
                }
            }
        }
    }

    fn paste_from_clipboard(&mut self) {
        match arboard::Clipboard::new() {
            Ok(mut clipboard) => match clipboard.get_text() {
                Ok(text) => {
                    let trimmed = text.trim().to_string();
                    if trimmed.is_empty() {
                        self.status_line = "Буфер обмена пустой.".to_string();
                    } else {
                        self.url = trimmed;
                        self.status_line.clear();
                        self.push_log("Ссылка вставлена из буфера обмена.".to_string());
                    }
                }
                Err(e) => {
                    self.status_line = format!("Не удалось прочитать буфер обмена: {e}");
                }
            },
            Err(e) => {
                self.status_line = format!("Буфер обмена недоступен: {e}");
            }
        }
    }

    fn choose_folder(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Выбор папки сохранения")
            .set_directory(self.dest_dir.clone())
            .pick_folder()
        {
            self.dest_dir = path;
        }
    }

    fn choose_cookies_file(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Файл cookies.txt")
            .add_filter("cookies", &["txt"])
            .pick_file()
        {
            self.push_log(format!("Выбран файл cookies: {}", path.display()));
            self.cookies = CookiesSource::File(path);
        }
    }

    fn check_url_for_preview(&mut self, ctx: &egui::Context) {
        if self.url != self.url_seen {
            self.url_seen = self.url.clone();
            self.url_changed_at = Instant::now();
        }
        if !is_valid_url(&self.url) {
            if !self.media_url.is_empty()
                || self.media_info.is_some()
                || self.media_fetching
                || self.media_thumbnail_pending
            {
                if let Some(handle) = self.media_handle.take() {
                    handle.abort();
                }
                self.media_url.clear();
                self.media_info = None;
                self.clear_media_textures();
                self.media_fetching = false;
                self.media_thumbnail_pending = false;
                self.media_thumbnail_since = None;
                self.reset_media_accent();
            }
            return;
        }
        if self.media_fetching || self.url.trim() == self.media_url {
            return;
        }
        let elapsed = self.url_changed_at.elapsed();
        if elapsed < Duration::from_millis(700) {
            ctx.request_repaint_after(Duration::from_millis(700) - elapsed);
            return;
        }
        if let Some(handle) = self.media_handle.take() {
            handle.abort();
        }
        let url = self.url.trim().to_string();
        self.media_url = url.clone();
        self.media_info = None;
        self.clear_media_textures();
        self.media_fetching = true;
        self.media_thumbnail_pending = true;
        self.media_thumbnail_since = Some(Instant::now());
        self.reset_media_accent();
        let proxy = if self.proxy_enabled {
            Some(self.proxy.trim().to_string())
        } else {
            None
        };
        let handle =
            worker::spawn_metadata_fetch(&self.runtime, self.tx.clone(), ctx.clone(), url, proxy, self.cookies.clone());
        self.media_handle = Some(handle);
    }

    fn handle_edge_resize(&self, ui: &Ui) {
        let viewport = ui.ctx().input(|i| i.viewport_rect());
        let Some(pos) = ui.ctx().input(|i| i.pointer.interact_pos()) else {
            return;
        };
        if !viewport.contains(pos) {
            return;
        }
        if let Some((direction, cursor)) = edge_resize_at(viewport, pos) {
            ui.ctx().set_cursor_icon(cursor);
            if ui.ctx().input(|i| i.pointer.button_pressed(PointerButton::Primary)) {
                ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(direction));
            }
        }
    }

    fn start_download(&mut self, ctx: &egui::Context) {
        let url = self.url.trim().to_string();
        if url.is_empty() {
            self.status_line = "Вставьте ссылку на медиа.".to_string();
            return;
        }
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            self.status_line = "Ссылка должна начинаться с http:// или https://.".to_string();
            return;
        }
        if self.proxy_enabled && self.proxy.trim().is_empty() {
            self.status_line = "Прокси включён, но адрес пуст.".to_string();
            return;
        }
        if let Err(e) = std::fs::create_dir_all(&self.dest_dir) {
            self.status_line = format!("Не удалось создать папку сохранения: {e}");
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        let proxy = if self.proxy_enabled {
            Some(self.proxy.trim().to_string())
        } else {
            None
        };
        let spec = DownloadSpec {
            id,
            url: url.clone(),
            preset: self.preset,
            proxy,
            cookies: self.cookies.clone(),
            dest_dir: self.dest_dir.clone(),
        };
        let mut task = DownloadTask::from_spec(&spec);
        if self.media_url == url {
            if let Some(info) = &self.media_info {
                if !info.title.is_empty() {
                    task.title = info.title.clone();
                }
                task.channel = info.channel.clone();
                task.duration_secs = info.duration_secs;
            }
            task.texture = self.media_texture.clone();
            task.accent = self.media_accent;
            task.secondary_accent = self.media_secondary_accent;
        }
        self.tasks.push(task);
        let handle = worker::spawn_download(&self.runtime, self.tx.clone(), ctx.clone(), spec);
        self.handles.insert(id, handle);
        self.url.clear();
        self.status_line.clear();
        self.push_log(format!("Добавлено в очередь: {url}"));
    }

    fn cancel_task(&mut self, id: u64) {
        if let Some(handle) = self.handles.remove(&id) {
            handle.abort();
        }
        if let Some(task) = self.task_mut(id) {
            task.status = TaskStatus::Cancelled;
            task.stage = "Отменено".to_string();
            task.speed.clear();
            task.eta.clear();
        }
        self.push_log(format!("Загрузка #{id} отменена."));
    }

    fn remove_task(&mut self, id: u64) {
        self.handles.remove(&id);
        self.tasks.retain(|t| t.id != id);
    }

    fn retry_task(&mut self, id: u64, ctx: &egui::Context) {
        let Some(old) = self.tasks.iter().find(|t| t.id == id) else {
            return;
        };
        let url = old.url.clone();
        let preset = old.preset;
        let proxy = old.proxy.clone();
        let cookies = old.cookies.clone();
        let dest_dir = old.dest_dir.clone();
        let channel = old.channel.clone();
        let duration_secs = old.duration_secs;
        let texture = old.texture.clone();
        let accent = old.accent;
        let secondary_accent = old.secondary_accent;
        if let Err(e) = std::fs::create_dir_all(&dest_dir) {
            self.status_line = format!("Не удалось создать папку сохранения: {e}");
            return;
        }
        let new_id = self.next_id;
        self.next_id += 1;
        let spec = DownloadSpec {
            id: new_id,
            url: url.clone(),
            preset,
            proxy: proxy.clone(),
            cookies: cookies.clone(),
            dest_dir: dest_dir.clone(),
        };
        let mut task = DownloadTask::from_spec(&spec);
        task.channel = channel;
        task.duration_secs = duration_secs;
        task.texture = texture;
        task.accent = accent;
        task.secondary_accent = secondary_accent;
        self.tasks.push(task);
        let handle = worker::spawn_retry_download(&self.runtime, self.tx.clone(), ctx.clone(), spec);
        self.handles.insert(new_id, handle);
        self.push_log(format!("Повторная загрузка #{new_id} (из #{id}): {url}"));
    }

    fn window_button(ui: &mut Ui, kind: WindowKind) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(vec2(34.0, 30.0), Sense::click());
        let painter = ui.painter();
        let t = ui.ctx().animate_bool(response.id, response.hovered());
        let bg = if kind == WindowKind::Close {
            lerp_color(Color32::TRANSPARENT, DANGER, t)
        } else {
            lerp_color(Color32::TRANSPARENT, Color32::from_rgb(0x2E, 0x2E, 0x2E), t)
        };
        if t > 0.01 {
            painter.rect_filled(rect, CornerRadius::same(6), bg);
        }
        let stroke = Stroke::new(1.2, Color32::WHITE);
        let c = rect.center();
        match kind {
            WindowKind::Minimize => {
                painter.line_segment([pos2(c.x - 5.0, c.y), pos2(c.x + 5.0, c.y)], stroke);
            }
            WindowKind::Maximize => {
                painter.rect_stroke(
                    Rect::from_center_size(c, vec2(11.0, 10.0)),
                    CornerRadius::same(1),
                    stroke,
                    StrokeKind::Inside,
                );
            }
            WindowKind::Restore => {
                painter.rect_stroke(
                    Rect::from_center_size(pos2(c.x + 2.5, c.y - 2.5), vec2(10.0, 9.0)),
                    CornerRadius::same(1),
                    stroke,
                    StrokeKind::Inside,
                );
                painter.rect_stroke(
                    Rect::from_center_size(pos2(c.x - 2.5, c.y + 2.5), vec2(10.0, 9.0)),
                    CornerRadius::same(1),
                    stroke,
                    StrokeKind::Inside,
                );
            }
            WindowKind::Close => {
                painter.line_segment([pos2(c.x - 5.0, c.y - 5.0), pos2(c.x + 5.0, c.y + 5.0)], stroke);
                painter.line_segment([pos2(c.x - 5.0, c.y + 5.0), pos2(c.x + 5.0, c.y - 5.0)], stroke);
            }
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    fn handle_titlebar_drag(&mut self, ui: &Ui, bar_rect: Rect, buttons: &[Rect]) {
        let (pos, pressed, time) = ui.ctx().input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.button_pressed(PointerButton::Primary),
                i.time,
            )
        });
        if !pressed {
            return;
        }
        let Some(pos) = pos else {
            return;
        };
        if !bar_rect.contains(pos) || buttons.iter().any(|r| r.contains(pos)) {
            return;
        }
        if pos.y - bar_rect.top() < 6.0 || pos.x - bar_rect.left() < 6.0 || bar_rect.right() - pos.x < 6.0 {
            return;
        }
        let double = match self.last_bar_click {
            Some((last_time, last_pos)) => time - last_time < 0.35 && last_pos.distance(pos) < 10.0,
            None => false,
        };
        if double {
            self.maximized = !self.maximized;
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Maximized(self.maximized));
            self.last_bar_click = None;
        } else {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            self.last_bar_click = Some((time, pos));
        }
    }

    fn ui_titlebar(&mut self, ui: &mut Ui) {
        let yt_busy = self.update_yt_busy;
        let ff_busy = self.update_ffmpeg_busy;
        let yt_label = self.yt_version.clone();
        let ff_label = self.ffmpeg_version.clone();
        let mut button_rects: Vec<Rect> = Vec::new();
        let mut want_yt_update = false;
        let mut want_ffmpeg_update = false;
        let mut want_minimize = false;
        let mut want_maximize = false;
        let mut want_close = false;
        let mut want_effects_toggle = false;
        let effects_on = self.effects_enabled;
        let maximized = self.maximized;
        let panel_inner = Panel::top("titlebar")
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0, BORDER))
                    .inner_margin(Margin::symmetric(20, 10)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    app_logo(ui, vec2(28.0, 28.0));
                    ui.label(RichText::new("Bydlo").strong().size(15.0));
                    let buttons_w = 34.0 * 3.0 + 20.0;
                    let viewport_w = ui.ctx().input(|i| i.viewport_rect()).width();
                    let content_w = (viewport_w - 40.0).max(0.0);
                    let used_w = ui.min_rect().width();
                    let spacer = (content_w - used_w - buttons_w).max(0.0);
                    ui.add_space(spacer);
                    let minimize = Self::window_button(ui, WindowKind::Minimize);
                    button_rects.push(minimize.rect);
                    if minimize.clicked() {
                        want_minimize = true;
                    }
                    let kind = if maximized {
                        WindowKind::Restore
                    } else {
                        WindowKind::Maximize
                    };
                    let maximize = Self::window_button(ui, kind);
                    button_rects.push(maximize.rect);
                    if maximize.clicked() {
                        want_maximize = true;
                    }
                    let close = Self::window_button(ui, WindowKind::Close);
                    button_rects.push(close.rect);
                    if close.clicked() {
                        want_close = true;
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let yt_dot = match self.yt_found {
                        Some(true) => DOT_OK,
                        Some(false) => DOT_BAD,
                        None => WARNING,
                    };
                    let ff_dot = match self.ffmpeg_found {
                        Some(true) => DOT_OK,
                        Some(false) => DOT_BAD,
                        None => WARNING,
                    };
                    pill(ui, &format!("yt-dlp {yt_label}"), Some(yt_dot));
                    pill(ui, &ff_label, Some(ff_dot));
                    let yt_success = self
                        .yt_success_at
                        .map(|at| at.elapsed() < Duration::from_secs(5))
                        .unwrap_or(false);
                    let yt_text = if yt_success {
                        if self.yt_was_missing {
                            "✓ Установлено".to_string()
                        } else {
                            format!("✓ Обновлено ({})", yt_label)
                        }
                    } else if yt_busy {
                        "Обновление…".to_string()
                    } else if self.yt_found == Some(false) {
                        "Скачать yt-dlp".to_string()
                    } else if let ToolUpdateState::Outdated(info) = &self.yt_update_state {
                        match info.lag_days {
                            Some(days) if days > 0 => format!("Обновить yt-dlp (+{days} дн.)"),
                            _ => "Обновить yt-dlp".to_string(),
                        }
                    } else if self.yt_update_state == ToolUpdateState::UpToDate {
                        "yt-dlp актуален".to_string()
                    } else {
                        "Обновить yt-dlp".to_string()
                    };
                    let yt_tooltip = match &self.yt_update_state {
                        ToolUpdateState::Outdated(info) => {
                            Some(format!("Последняя версия yt-dlp: {}", info.latest))
                        }
                        _ => None,
                    };
                    let yt_enabled = !yt_busy
                        && !yt_success
                        && self.yt_update_state != ToolUpdateState::UpToDate;
                    let (clicked, rect, _response) = tool_update_button(
                        ui,
                        &yt_text,
                        yt_tooltip.as_deref(),
                        self.yt_progress,
                        self.yt_unpacking,
                        yt_enabled,
                        yt_success,
                    );
                    button_rects.push(rect);
                    if clicked {
                        want_yt_update = true;
                    }
                    let ff_success = self
                        .ffmpeg_success_at
                        .map(|at| at.elapsed() < Duration::from_secs(5))
                        .unwrap_or(false);
                    let ff_text = if ff_success {
                        if self.ffmpeg_was_missing {
                            "✓ Установлено".to_string()
                        } else {
                            format!("✓ Обновлено ({})", ff_label)
                        }
                    } else if ff_busy {
                        "Обновление…".to_string()
                    } else if self.ffmpeg_found == Some(false) {
                        "Скачать FFmpeg".to_string()
                    } else if let ToolUpdateState::Outdated(info) = &self.ffmpeg_update_state {
                        match info.lag_days {
                            Some(days) if days > 0 => format!("Обновить FFmpeg (+{days} дн.)"),
                            _ => "Обновить FFmpeg".to_string(),
                        }
                    } else if self.ffmpeg_update_state == ToolUpdateState::UpToDate {
                        "FFmpeg актуальна".to_string()
                    } else {
                        "Обновить FFmpeg".to_string()
                    };
                    let ff_tooltip = match &self.ffmpeg_update_state {
                        ToolUpdateState::Outdated(info) => {
                            Some(format!("Последняя версия FFmpeg: {}", info.latest))
                        }
                        _ => None,
                    };
                    let ff_enabled = !ff_busy
                        && !ff_success
                        && self.ffmpeg_update_state != ToolUpdateState::UpToDate;
                    let (clicked, rect, _response) = tool_update_button(
                        ui,
                        &ff_text,
                        ff_tooltip.as_deref(),
                        self.ffmpeg_progress,
                        self.ffmpeg_unpacking,
                        ff_enabled,
                        ff_success,
                    );
                    button_rects.push(rect);
                    if clicked {
                        want_ffmpeg_update = true;
                    }
                    let (clicked, rect) =
                        animated_button_with_rect(ui, "Эффекты", effects_on, true);
                    button_rects.push(rect);
                    if clicked {
                        want_effects_toggle = true;
                    }
                });
            });
        self.handle_titlebar_drag(ui, panel_inner.response.rect, &button_rects);
        if want_effects_toggle {
            self.effects_enabled = !self.effects_enabled;
        }
        if want_yt_update {
            self.yt_was_missing = self.yt_found == Some(false);
            if self.yt_was_missing {
                tools::spawn_ytdlp_install(&self.runtime, self.tx.clone(), ui.ctx().clone());
            } else {
                worker::spawn_ytdlp_update(&self.runtime, self.tx.clone(), ui.ctx().clone());
            }
        }
        if want_ffmpeg_update {
            self.ffmpeg_was_missing = self.ffmpeg_found == Some(false);
            tools::spawn_ffmpeg_update(&self.runtime, self.tx.clone(), ui.ctx().clone());
        }
        if want_minimize {
            ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
        }
        if want_maximize {
            self.maximized = !self.maximized;
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Maximized(self.maximized));
        }
        if want_close {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn ui_new_download(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        card(theme::current_accent(&ctx), self.effects_enabled).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Новая загрузка").strong().size(15.0));
                let status = self.status_line.clone();
                if !status.is_empty() {
                    ui.add_space(12.0);
                    ui.label(RichText::new(status).size(12.0).color(DANGER));
                }
            });
            ui.add_space(6.0);
            let mut submit = false;
            let mut want_cookies_file = false;
            ui.horizontal(|ui| {
                let paste_w = animated_button_width(ui, "Вставить из буфера");
                let dl_w = animated_button_width(ui, "Скачать");
                let field_w = (self.content_width - 32.0 - paste_w - dl_w - 20.0).max(160.0);
                let edit = ui.add(
                    TextEdit::singleline(&mut self.url)
                        .hint_text("https://www.youtube.com/watch?v=...")
                        .desired_width(field_w),
                );
                if edit.has_focus() && ui.ctx().input(|i| i.key_pressed(Key::Enter)) {
                    submit = true;
                }
                if edit.lost_focus() && ui.ctx().input(|i| i.key_pressed(Key::Enter)) {
                    submit = true;
                }
                if animated_button(ui, "Вставить из буфера", false, true) {
                    self.paste_from_clipboard();
                }
                if animated_button(ui, "Скачать", true, true) {
                    submit = true;
                }
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label("Пресет:");
                let labels: Vec<&str> = Preset::all().iter().map(|preset| preset.label()).collect();
                let selected = Preset::all()
                    .iter()
                    .position(|preset| *preset == self.preset)
                    .unwrap_or(0);
                if let Some(index) = segmented_control(ui, Id::unique("preset-segment"), &labels, selected) {
                    self.preset = Preset::all()[index];
                }
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label("Папка:");
                ui.label(
                    RichText::new(short_path(&self.dest_dir.display().to_string(), 44))
                        .color(WEAK_TEXT),
                );
                ui.add_space(10.0);
                if animated_button(ui, "Выбрать…", false, true) {
                    self.choose_folder();
                }
            });
            ui.horizontal(|ui| {
                proxy_checkbox(ui, &mut self.proxy_enabled);
                ui.label("Прокси");
                let edit = TextEdit::singleline(&mut self.proxy)
                    .hint_text("socks5://127.0.0.1:2080")
                    .desired_width(240.0);
                ui.add_enabled(self.proxy_enabled, edit);
                ui.label("Cookies:");
                ComboBox::from_id_salt("cookies")
                    .selected_text(self.cookies.label())
                    .width(210.0)
                    .show_ui(ui, |ui| {
                        for src in [CookiesSource::None, CookiesSource::Chrome, CookiesSource::Edge] {
                            ui.selectable_value(&mut self.cookies, src.clone(), src.label());
                        }
                        let file_selected = matches!(self.cookies, CookiesSource::File(_));
                        if ui.selectable_label(file_selected, "Файл cookies.txt").clicked() {
                            want_cookies_file = true;
                        }
                    });
            });
            if want_cookies_file {
                self.choose_cookies_file();
            }
            if submit {
                self.start_download(&ctx);
            }
        });
    }

    fn ui_preview(&mut self, ui: &mut Ui) -> bool {
        if self.media_thumbnail_pending {
            if let Some(since) = self.media_thumbnail_since {
                if since.elapsed() > Duration::from_secs(15) {
                    self.media_thumbnail_pending = false;
                    self.media_thumbnail_since = None;
                }
            }
        }
        let loading = self.media_fetching || self.media_thumbnail_pending;
        if loading {
            if !is_valid_url(&self.url) {
                return false;
            }
            ui.ctx().request_repaint();
            let time = ui.ctx().input(|i| i.time) as f32;
            let accent = theme::current_accent(ui.ctx());
            let info = self.media_info.clone();
            ui.add_space(10.0);
            card(accent, self.effects_enabled).show(ui, |ui| {
                ui.horizontal(|ui| {
                    shimmer_placeholder(ui, vec2(168.0, 94.5), accent, time);
                    ui.vertical(|ui| {
                        if let Some(info) = &info {
                            ui.label(RichText::new(info.title.clone()).strong().size(14.0));
                            let meta = media_meta(info);
                            if !meta.is_empty() {
                                ui.label(RichText::new(meta).size(12.0).color(WEAK_TEXT));
                            }
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Загрузка миниатюры…").size(12.0).color(WEAK_TEXT),
                            );
                        } else {
                            placeholder_line(ui, 190.0);
                            ui.add_space(6.0);
                            placeholder_line(ui, 120.0);
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Загрузка информации о видео…")
                                    .size(12.0)
                                    .color(WEAK_TEXT),
                            );
                        }
                    });
                });
            });
            return true;
        }
        let Some(info) = self.media_info.clone() else {
            return false;
        };
        ui.add_space(10.0);
        let texture = self.media_texture.clone();
        let accent = theme::current_accent(ui.ctx());
        let media_url = self.media_url.clone();
        let backing = self.media_accent;
        card(accent, self.effects_enabled).show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(tex) = &texture {
                    let fade = ui
                        .ctx()
                        .animate_value_with_time(Id::unique(("preview-fade", media_url.as_str())), 1.0, 0.35);
                    cover_image(ui, tex, vec2(168.0, 94.5), backing, fade, self.effects_enabled);
                } else {
                    static_placeholder(ui, vec2(168.0, 94.5), accent);
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new(info.title.clone()).strong().size(14.0));
                    let meta = media_meta(&info);
                    if !meta.is_empty() {
                        ui.label(RichText::new(meta).size(12.0).color(WEAK_TEXT));
                    }
                });
            });
        });
        true
    }

    fn ui_queue(&mut self, ui: &mut Ui) {
        let active = self.tasks.iter().filter(|t| !t.status.is_terminal()).count();
        let has_terminal = self.tasks.iter().any(|t| t.status.is_terminal());
        let mut toggle_logs = false;
        let mut clear_completed = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Очередь загрузок").strong().size(15.0));
            ui.label(RichText::new(format!("активных: {active}")).size(12.0).color(WEAK_TEXT));
            let label = if self.logs_open { "Скрыть логи" } else { "Логи" };
            ui.add_space(12.0);
            if animated_button(ui, label, false, true) {
                toggle_logs = true;
            }
            if has_terminal && animated_button(ui, "Очистить завершённые", false, true) {
                clear_completed = true;
            }
        });
        if toggle_logs {
            self.logs_open = !self.logs_open;
        }
        if clear_completed {
            let mut removed_ids: Vec<u64> = Vec::new();
            self.tasks.retain(|t| {
                if t.status.is_terminal() {
                    removed_ids.push(t.id);
                    false
                } else {
                    true
                }
            });
            for removed_id in &removed_ids {
                self.task_entrance_seen.remove(removed_id);
            }
            let remaining_ids: HashSet<u64> = self.tasks.iter().map(|t| t.id).collect();
            self.handles.retain(|id, _| remaining_ids.contains(id));
        }
        ui.add_space(8.0);
        if self.tasks.is_empty() {
            card(theme::current_accent(ui.ctx()), self.effects_enabled).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("Пока пусто — вставьте ссылку выше и нажмите «Скачать».")
                            .color(WEAK_TEXT),
                    );
                    ui.add_space(10.0);
                });
            });
            return;
        }
        let mut actions: Vec<TaskAction> = Vec::new();
        let ids: Vec<u64> = self.tasks.iter().map(|t| t.id).collect();
        for id in ids {
            let Some(task_ref) = self.tasks.iter().find(|t| t.id == id) else {
                continue;
            };
            let mut action: Option<TaskAction> = None;
            if !self.task_entrance_seen.contains(&id) {
                self.task_entrance_seen.insert(id);
                ui.ctx()
                    .animate_value_with_time(Id::unique(("task-entrance", id)), 0.0, 0.0);
            }
            let entrance = ui
                .ctx()
                .animate_value_with_time(Id::unique(("task-entrance", id)), 1.0, 0.35);
            let task_accent = task_ref.accent;
            let effects_enabled = self.effects_enabled;
            let task_status_color = animated_color(
                ui.ctx(),
                Id::unique(("task-status", id)),
                status_color(task_ref),
                0.25,
            );
            ui.scope(|ui| {
                if entrance < 0.999 {
                    ui.multiply_opacity(entrance.clamp(0.0, 1.0));
                    ui.add_space((1.0 - entrance.clamp(0.0, 1.0)) * 10.0);
                }
                card_with_status(task_accent, task_status_color, effects_enabled).show(ui, |ui| {
                let task = task_ref;
                let color = task_status_color;
                ui.horizontal(|ui| {
                    status_dot(ui, color);
                    ui.label(RichText::new(short_text(&task.title, 72)).strong().size(14.0));
                    ui.add_space(8.0);
                    ui.label(RichText::new(status_text(task)).size(12.0).color(color));
                });
                ui.label(
                    RichText::new(short_text(&task.url, 96))
                        .size(11.5)
                        .color(WEAK_TEXT),
                );
                ui.label(
                    RichText::new(format!(
                        "{} • {}",
                        task.preset_label,
                        short_text(&task.dest_dir.display().to_string(), 52)
                    ))
                    .size(11.5)
                    .color(WEAK_TEXT),
                );
                if let Some(tex) = &task.texture {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let fade = ui.ctx().animate_value_with_time(
                            Id::unique(("task-cover-fade", task.id, tex.id())),
                            1.0,
                            0.35,
                        );
                        cover_image(ui, tex, vec2(112.0, 63.0), task.accent, fade, effects_enabled);
                        ui.vertical(|ui| {
                            if !task.channel.is_empty() {
                                ui.label(
                                    RichText::new(task.channel.clone())
                                        .size(12.0)
                                        .color(WEAK_TEXT),
                                );
                            }
                            if let Some(secs) = task.duration_secs {
                                ui.label(
                                    RichText::new(format_duration(secs))
                                        .size(12.0)
                                        .color(WEAK_TEXT),
                                );
                            }
                        });
                    });
                }
                match task.status {
                    TaskStatus::Running | TaskStatus::Merging => {
                        ui.add_space(4.0);
                        progress_bar(ui, ProgressBar {
                            id: Id::unique(("task-progress", task.id)),
                            fraction: task.percent / 100.0,
                            indeterminate: task.status == TaskStatus::Merging,
                            fill: color,
                            glow: task.accent,
                            running: task.status == TaskStatus::Running,
                            effects: effects_enabled,
                        });
                        ui.horizontal(|ui| {
                            ui.label(format!("{:.1}%", task.percent));
                            let details = if task.status == TaskStatus::Merging {
                                "Идёт склейка видео и аудио через FFmpeg…".to_string()
                            } else {
                                running_details(task)
                            };
                            if !details.is_empty() {
                                ui.add_space(12.0);
                                ui.label(RichText::new(details).size(12.0).color(WEAK_TEXT));
                            }
                        });
                        ui.add_space(2.0);
                        speed_wave(ui, &task.speed, color, effects_enabled);
                        if animated_button(ui, "Отменить", false, true) {
                            action = Some(TaskAction::Cancel(task.id));
                        }
                    }
                    TaskStatus::Done => {
                        ui.add_space(2.0);
                        if task.deleted_to_trash {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Файл в корзине")
                                        .size(12.5)
                                        .color(color),
                                );
                                if animated_button(ui, "Убрать", false, true) {
                                    action = Some(TaskAction::Remove(task.id));
                                }
                            });
                        } else if let Some(path) = &task.output_file {
                            let copy_label = match task.copied_at {
                                Some(copied_at)
                                    if copied_at.elapsed() < Duration::from_millis(1500) =>
                                {
                                    ui.ctx().request_repaint_after(
                                        Duration::from_millis(1500)
                                            .saturating_sub(copied_at.elapsed()),
                                    );
                                    "Скопировано!"
                                }
                                _ => "В буфер",
                            };
                            ui.horizontal(|ui| {
                                if animated_button(ui, copy_label, false, true) {
                                    action = Some(TaskAction::CopyToClipboard(task.id));
                                }
                                if animated_button(ui, "В корзину", false, true) {
                                    action = Some(TaskAction::Recycle(task.id));
                                }
                                if animated_button(ui, "Открыть папку", false, true) {
                                    action = Some(TaskAction::OpenFolder(path.clone()));
                                }
                                if animated_button(ui, "Убрать", false, true) {
                                    action = Some(TaskAction::Remove(task.id));
                                }
                            });
                            ui.label(
                                RichText::new(short_text(&path.display().to_string(), 96))
                                    .size(11.5)
                                    .color(WEAK_TEXT),
                            );
                        } else {
                            ui.horizontal(|ui| {
                                if animated_button(ui, "Открыть папку", false, true) {
                                    action =
                                        Some(TaskAction::OpenFolder(task.dest_dir.clone()));
                                }
                                if animated_button(ui, "Убрать", false, true) {
                                    action = Some(TaskAction::Remove(task.id));
                                }
                            });
                        }
                    }
                    TaskStatus::Failed => {
                        ui.add_space(2.0);
                        ui.label(RichText::new(&task.error).size(12.5).color(DANGER));
                        ui.horizontal(|ui| {
                            if animated_button(ui, "Повторить", false, true) {
                                action = Some(TaskAction::Retry(task.id));
                            }
                            if animated_button(ui, "Убрать", false, true) {
                                action = Some(TaskAction::Remove(task.id));
                            }
                        });
                    }
                    TaskStatus::Cancelled => {
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Загрузка отменена пользователем.")
                                    .size(12.5)
                                    .color(WEAK_TEXT),
                            );
                            if animated_button(ui, "Повторить", false, true) {
                                action = Some(TaskAction::Retry(task.id));
                            }
                            if animated_button(ui, "Убрать", false, true) {
                                action = Some(TaskAction::Remove(task.id));
                            }
                        });
                    }
                }
                });
            });
            if let Some(found) = action {
                actions.push(found);
            }
            ui.add_space(10.0);
        }
        let ctx = ui.ctx().clone();
        for item in actions {
            match item {
                TaskAction::Cancel(id) => self.cancel_task(id),
                TaskAction::Remove(id) => self.remove_task(id),
                TaskAction::Retry(id) => self.retry_task(id, &ctx),
                TaskAction::OpenFolder(target) => {
                    if target.is_file() {
                        tools::open_file_in_explorer(&target);
                    } else {
                        tools::open_folder(&target);
                    }
                }
                TaskAction::CopyToClipboard(id) => {
                    let path = self
                        .tasks
                        .iter()
                        .find(|t| t.id == id)
                        .and_then(|t| t.output_file.clone());
                    if let Some(path) = path {
                        match tools::copy_file_to_clipboard(&path) {
                            Ok(()) => {
                                if let Some(task) = self.task_mut(id) {
                                    task.copied_at = Some(Instant::now());
                                }
                                ctx.request_repaint_after(Duration::from_millis(1500));
                            }
                            Err(e) => {
                                self.push_log(format!(
                                    "Не удалось скопировать файл в буфер обмена: {e}"
                                ));
                                self.status_line =
                                    "Не удалось скопировать файл в буфер обмена.".to_string();
                            }
                        }
                    }
                }
                TaskAction::Recycle(id) => {
                    let path = self
                        .tasks
                        .iter()
                        .find(|t| t.id == id)
                        .and_then(|t| t.output_file.clone());
                    if let Some(path) = path {
                        match tools::recycle_file(&path) {
                            Ok(()) => {
                                if let Some(task) = self.task_mut(id) {
                                    task.deleted_to_trash = true;
                                    task.stage = "Файл в корзине".to_string();
                                    task.copied_at = None;
                                }
                            }
                            Err(e) => {
                                self.push_log(format!(
                                    "Не удалось переместить файл в корзину: {e}"
                                ));
                                self.status_line =
                                    "Не удалось переместить файл в корзину.".to_string();
                            }
                        }
                    }
                }
            }
        }
    }

    fn show_logs_panel(&mut self, ui: &mut Ui) {
        let mut clear_logs = false;
        let mut hide_logs = false;
        Panel::bottom("logs_panel")
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0, BORDER))
                    .inner_margin(Margin::symmetric(20, 12)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Логи").strong().size(13.0));
                    ui.label(
                        RichText::new(format!("{} строк", self.logs.len()))
                            .size(11.5)
                            .color(WEAK_TEXT),
                    );
                    ui.add_space(12.0);
                    if animated_button(ui, "Очистить", false, true) {
                        clear_logs = true;
                    }
                    if animated_button(ui, "Скрыть", false, true) {
                        hide_logs = true;
                    }
                });
                if clear_logs {
                    self.logs.clear();
                }
                if hide_logs {
                    self.logs_open = false;
                }
                ScrollArea::vertical()
                    .max_height(170.0)
                    .stick_to_bottom(true)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if self.logs.is_empty() {
                            ui.label(RichText::new("Логов пока нет.").color(WEAK_TEXT));
                        }
                        for line in &self.logs {
                            ui.label(
                                RichText::new(line)
                                    .monospace()
                                    .size(11.5)
                                    .color(WEAK_TEXT),
                            );
                        }
                    });
            });
    }
}

impl eframe::App for BydloApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_events(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if let Some(maximized) = ui.ctx().input(|i| i.viewport().maximized) {
            self.maximized = maximized;
        }
        self.handle_edge_resize(ui);
        let focused = ui.ctx().input(|i| i.focused);
        self.check_focus_clipboard(focused);
        self.check_cjk_font(ui.ctx());
        self.check_url_for_preview(ui.ctx());
        let key = self.config_key_value();
        if key != self.config_key {
            self.config_key = key;
            self.save_config();
        }
        let animated = animated_accent(ui.ctx(), self.target_accent);
        theme::apply_accent_if_changed(ui.ctx(), animated);
        let animated_secondary = animated_color(
            ui.ctx(),
            Id::unique("secondary-accent"),
            self.target_secondary_accent,
            0.35,
        );
        self.ui_titlebar(ui);
        if self.logs_open {
            self.show_logs_panel(ui);
        }
        let active_download = self
            .tasks
            .iter()
            .any(|t| t.status == TaskStatus::Running || t.status == TaskStatus::Merging);
        let viewport_w = ui.ctx().input(|i| i.viewport_rect()).width();
        let avail_w = (viewport_w - 40.0).max(0.0);
        let content_w = avail_w.min(1100.0);
        self.content_width = content_w;
        let side = ((avail_w - content_w) / 2.0).max(0.0);
        CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::same(20)))
            .show(ui, |ui| {
                self.liquid_bg.paint(ui, ui.max_rect(), animated, animated_secondary, self.effects_enabled);
                if let Some(blur) = &self.media_blur_texture {
                    paint_cover_backdrop(ui, ui.max_rect(), blur, self.effects_enabled);
                }
                ui.horizontal_top(|ui| {
                    ui.add_space(side);
                    ui.vertical(|ui| {
                        ui.set_width(content_w);
                        ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                self.ui_new_download(ui);
                                self.ui_preview(ui);
                                ui.add_space(14.0);
                                self.ui_queue(ui);
                            });
                    });
                });
            });
        if self.effects_enabled {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
        if active_download {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        for (_id, handle) in self.handles.drain() {
            handle.abort();
        }
        if let Some(handle) = self.media_handle.take() {
            handle.abort();
        }
    }
}
