use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::Sender;

use crate::models::{CookiesSource, DownloadSpec, MediaInfo, WorkerEvent};
use crate::tools::find_program;

pub async fn send_event(tx: &Sender<WorkerEvent>, ctx: &egui::Context, event: WorkerEvent) {
    let _ = tx.send(event).await;
    ctx.request_repaint();
}

#[cfg(windows)]
fn no_window(cmd: &mut tokio::process::Command) {
    cmd.creation_flags(0x08000000);
}

#[cfg(not(windows))]
fn no_window(_cmd: &mut tokio::process::Command) {}

fn base_command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if program
        .file_stem()
        .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case("yt-dlp"))
    {
        cmd.env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8");
    }
    no_window(&mut cmd);
    cmd
}

async fn output_first_line(program: &Path, arg: &str) -> Option<String> {
    let out = base_command(program).arg(arg).output().await.ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().next().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub async fn yt_version() -> Option<String> {
    let program = find_program("yt-dlp");
    output_first_line(&program, "--version").await
}

pub fn short_ffmpeg_version(line: &str) -> Option<String> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() >= 3 && tokens[0] == "ffmpeg" && tokens[1] == "version" {
        let raw = tokens[2];
        let mut segments = raw.split('-');
        let first = segments.next().unwrap_or(raw);
        let version = if first == "N" || first == "n" {
            match segments.next() {
                Some(second) if !second.is_empty() => format!("n{second}"),
                _ => first.to_string(),
            }
        } else {
            first.to_string()
        };
        Some(format!("ffmpeg {version}"))
    } else {
        Some(line.chars().take(48).collect())
    }
}

pub async fn ffmpeg_version() -> Option<String> {
    let program = find_program("ffmpeg");
    let line = output_first_line(&program, "-version").await?;
    short_ffmpeg_version(&line)
}

async fn check_versions(tx: Sender<WorkerEvent>, ctx: egui::Context) {
    send_event(&tx, &ctx, WorkerEvent::Log("Проверка версий yt-dlp и ffmpeg…".to_string())).await;
    let yt = yt_version().await;
    match &yt {
        Some(v) => {
            send_event(&tx, &ctx, WorkerEvent::Log(format!("Найден yt-dlp {v}"))).await;
        }
        None => {
            send_event(&tx, &ctx, WorkerEvent::Log("yt-dlp не найден в PATH и в локальной bin/".to_string())).await;
        }
    }
    send_event(&tx, &ctx, WorkerEvent::YtVersion(yt)).await;
    let ff = ffmpeg_version().await;
    match &ff {
        Some(v) => {
            send_event(&tx, &ctx, WorkerEvent::Log(format!("Найден {v}"))).await;
        }
        None => {
            send_event(&tx, &ctx, WorkerEvent::Log("ffmpeg не найден в PATH и в локальной bin/".to_string())).await;
        }
    }
    send_event(&tx, &ctx, WorkerEvent::FfmpegVersion(ff)).await;
}

pub fn spawn_version_checks(rt: &tokio::runtime::Runtime, tx: Sender<WorkerEvent>, ctx: egui::Context) {
    rt.spawn(async move {
        check_versions(tx, ctx).await;
    });
}

async fn stream_command(program: &Path, args: &[String], tx: &Sender<WorkerEvent>, ctx: &egui::Context) -> Result<i32, String> {
    let mut cmd = base_command(program);
    cmd.args(args);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("не удалось запустить {}: {e}", program.display()))?;
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout")).lines();
    let stderr = child.stderr.take().expect("stderr");
    let err_tx = tx.clone();
    let err_ctx = ctx.clone();
    let err_handle = tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if !line.trim().is_empty() {
                send_event(&err_tx, &err_ctx, WorkerEvent::Log(line)).await;
            }
        }
    });
    while let Ok(Some(line)) = stdout.next_line().await {
        if !line.trim().is_empty() {
            send_event(tx, ctx, WorkerEvent::Log(line)).await;
        }
    }
    let _ = err_handle.await;
    let status = child.wait().await.map_err(|e| e.to_string())?;
    Ok(status.code().unwrap_or(-1))
}

pub fn spawn_ytdlp_update(rt: &tokio::runtime::Runtime, tx: Sender<WorkerEvent>, ctx: egui::Context) {
    rt.spawn(async move {
        send_event(&tx, &ctx, WorkerEvent::YtUpdating(true)).await;
        send_event(&tx, &ctx, WorkerEvent::Log("Обновление yt-dlp: yt-dlp -U…".to_string())).await;
        let program = find_program("yt-dlp");
        match stream_command(&program, &["-U".to_string()], &tx, &ctx).await {
            Ok(0) => {
                send_event(&tx, &ctx, WorkerEvent::Log("yt-dlp обновлён".to_string())).await;
            }
            Ok(code) => {
                send_event(&tx, &ctx, WorkerEvent::Log(format!("Обновление yt-dlp завершилось с кодом {code}"))).await;
            }
            Err(e) => {
                send_event(&tx, &ctx, WorkerEvent::Log(format!("Ошибка обновления yt-dlp: {e}"))).await;
            }
        }
        let yt = yt_version().await;
        send_event(&tx, &ctx, WorkerEvent::YtVersion(yt)).await;
        send_event(&tx, &ctx, WorkerEvent::YtUpdating(false)).await;
    });
}

pub struct ProgressData {
    pub percent: f32,
    pub speed: String,
    pub downloaded: String,
    pub total: String,
    pub eta: String,
}

fn parse_size(token: &str) -> Option<f64> {
    let clean = token.trim_start_matches('~');
    let suffixes: [(&str, f64); 8] = [
        ("GiB", 1024.0 * 1024.0 * 1024.0),
        ("MiB", 1024.0 * 1024.0),
        ("KiB", 1024.0),
        ("GB", 1000.0 * 1000.0 * 1000.0),
        ("MB", 1000.0 * 1000.0),
        ("KB", 1000.0),
        ("B", 1.0),
        ("", 1.0),
    ];
    for (suffix, mult) in suffixes {
        if let Some(num) = clean.strip_suffix(suffix) {
            if let Ok(v) = num.trim().parse::<f64>() {
                return Some(v * mult);
            }
        }
    }
    None
}

pub fn format_bytes(bytes: f64) -> String {
    let units = ["Б", "КиБ", "МиБ", "ГиБ", "ТиБ"];
    let mut value = bytes;
    let mut idx = 0usize;
    while value >= 1024.0 && idx < units.len() - 1 {
        value /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{value:.0} {}", units[idx])
    } else {
        format!("{value:.2} {}", units[idx])
    }
}

pub fn parse_progress(line: &str) -> Option<ProgressData> {
    if !line.contains("[download]") {
        return None;
    }
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let pct_idx = tokens.iter().position(|t| t.ends_with('%'))?;
    let percent: f32 = tokens[pct_idx].trim_end_matches('%').parse().ok()?;
    let mut speed = String::new();
    if let Some(at_idx) = tokens.iter().position(|t| *t == "at") {
        if let Some(next) = tokens.get(at_idx + 1) {
            if next.ends_with("/s") {
                speed = next.to_string();
            }
        }
    }
    let mut eta = String::new();
    if let Some(eta_idx) = tokens.iter().position(|t| *t == "ETA") {
        if let Some(next) = tokens.get(eta_idx + 1) {
            eta = next.to_string();
        }
    }
    let mut total = String::new();
    let mut downloaded = String::new();
    if let Some(of_idx) = tokens.iter().position(|t| *t == "of") {
        let mut size_idx = of_idx + 1;
        if tokens.get(size_idx) == Some(&"~") {
            size_idx += 1;
        }
        if let Some(size_token) = tokens.get(size_idx) {
            if let Some(total_bytes) = parse_size(size_token) {
                total = format_bytes(total_bytes);
                downloaded = format_bytes(total_bytes * (percent as f64) / 100.0);
            }
        }
    }
    Some(ProgressData {
        percent,
        speed,
        downloaded,
        total,
        eta,
    })
}

fn destination_path(line: &str) -> Option<PathBuf> {
    let (_, rest) = line.split_once("Destination:")?;
    let path = rest.trim().trim_matches('"');
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}

fn final_path(line: &str) -> Option<PathBuf> {
    let rest = line.strip_prefix("FINAL_PATH:")?;
    let path = rest.trim().trim_matches('"').trim();
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}

fn quoted_path(line: &str) -> Option<PathBuf> {
    let mut parts = line.split('"');
    let _first = parts.next()?;
    let path = parts.next()?;
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}

#[cfg(windows)]
struct ProcessJob {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
unsafe impl Send for ProcessJob {}

#[cfg(windows)]
impl Drop for ProcessJob {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

#[cfg(not(windows))]
struct ProcessJob;

#[cfg(windows)]
fn assign_to_kill_on_close_job(child: &tokio::process::Child) -> Option<ProcessJob> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JobObjectExtendedLimitInformation,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SET_INFORMATION, PROCESS_TERMINATE};
    unsafe {
        let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
        if job.is_null() {
            return None;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let set_ok = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const std::ffi::c_void,
            std::mem::size_of_val(&info) as u32,
        );
        if set_ok == 0 {
            CloseHandle(job);
            return None;
        }
        let pid = child.id()?;
        let process = OpenProcess(PROCESS_SET_INFORMATION | PROCESS_TERMINATE, 0, pid);
        if process.is_null() {
            CloseHandle(job);
            return None;
        }
        let assign_ok = AssignProcessToJobObject(job, process);
        CloseHandle(process);
        if assign_ok == 0 {
            CloseHandle(job);
            return None;
        }
        Some(ProcessJob { handle: job })
    }
}

#[cfg(not(windows))]
fn assign_to_kill_on_close_job(_child: &tokio::process::Child) -> Option<ProcessJob> {
    None
}

async fn run_download(tx: Sender<WorkerEvent>, ctx: egui::Context, spec: DownloadSpec) {
    let mut args: Vec<String> = vec![
        "--newline".to_string(),
        "--progress".to_string(),
        "--encoding".to_string(),
        "utf-8".to_string(),
        "--print".to_string(),
        "after_move:FINAL_PATH:%(filepath)s".to_string(),
        "--no-playlist".to_string(),
        "--force-ipv4".to_string(),
        "--windows-filenames".to_string(),
        "-P".to_string(),
        spec.dest_dir.to_string_lossy().into_owned(),
    ];
    args.extend(spec.preset.args());
    args.extend(spec.cookies.args());
    if let Some(proxy) = &spec.proxy {
        args.push("--proxy".to_string());
        args.push(proxy.clone());
    }
    args.push(spec.url.clone());
    send_event(&tx, &ctx, WorkerEvent::Log(format!("Запуск yt-dlp: {}", spec.url))).await;
    let program = find_program("yt-dlp");
    let mut cmd = base_command(&program);
    cmd.args(&args);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            send_event(
                &tx,
                &ctx,
                WorkerEvent::TaskFinished {
                    id: spec.id,
                    success: false,
                    message: format!("Не удалось запустить yt-dlp: {e}"),
                },
            )
            .await;
            return;
        }
    };
    let _job = assign_to_kill_on_close_job(&child);
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout")).lines();
    let stderr = child.stderr.take().expect("stderr");
    let err_tx = tx.clone();
    let err_ctx = ctx.clone();
    let err_handle = tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        let mut last_error = String::new();
        while let Ok(Some(line)) = lines.next_line().await {
            if line.contains("ERROR:") {
                last_error = line.clone();
            }
            if !line.trim().is_empty() {
                send_event(&err_tx, &err_ctx, WorkerEvent::Log(line)).await;
            }
        }
        last_error
    });
    let mut last_destination: Option<PathBuf> = None;
    while let Ok(Some(line)) = stdout.next_line().await {
        if let Some(path) = final_path(&line) {
            last_destination = Some(path.clone());
            send_event(
                &tx,
                &ctx,
                WorkerEvent::TaskDestination {
                    id: spec.id,
                    path,
                },
            )
            .await;
            continue;
        }
        if let Some(info) = parse_progress(&line) {
            send_event(
                &tx,
                &ctx,
                WorkerEvent::TaskProgress {
                    id: spec.id,
                    percent: info.percent,
                    speed: info.speed,
                    downloaded: info.downloaded,
                    total: info.total,
                    eta: info.eta,
                },
            )
            .await;
            continue;
        }
        if line.contains("Merging formats into") || line.contains("[Merger]") {
            if let Some(path) = quoted_path(&line) {
                last_destination = Some(path.clone());
                send_event(
                    &tx,
                    &ctx,
                    WorkerEvent::TaskDestination {
                        id: spec.id,
                        path,
                    },
                )
                .await;
            }
            send_event(
                &tx,
                &ctx,
                WorkerEvent::TaskStage {
                    id: spec.id,
                    stage: "Склейка через FFmpeg".to_string(),
                },
            )
            .await;
            send_event(&tx, &ctx, WorkerEvent::Log(line)).await;
            continue;
        }
        if line.contains("[ExtractAudio]") {
            if let Some(path) = destination_path(&line) {
                last_destination = Some(path.clone());
                send_event(
                    &tx,
                    &ctx,
                    WorkerEvent::TaskDestination {
                        id: spec.id,
                        path,
                    },
                )
                .await;
            }
            send_event(
                &tx,
                &ctx,
                WorkerEvent::TaskStage {
                    id: spec.id,
                    stage: "Извлечение аудио (FFmpeg)".to_string(),
                },
            )
            .await;
            send_event(&tx, &ctx, WorkerEvent::Log(line)).await;
            continue;
        }
        if line.contains("[Fixup]") {
            send_event(
                &tx,
                &ctx,
                WorkerEvent::TaskStage {
                    id: spec.id,
                    stage: "Исправление файла".to_string(),
                },
            )
            .await;
            send_event(&tx, &ctx, WorkerEvent::Log(line)).await;
            continue;
        }
        if let Some(path) = destination_path(&line) {
            last_destination = Some(path.clone());
            send_event(
                &tx,
                &ctx,
                WorkerEvent::TaskDestination {
                    id: spec.id,
                    path,
                },
            )
            .await;
            send_event(&tx, &ctx, WorkerEvent::Log(line)).await;
            continue;
        }
        if !line.trim().is_empty() {
            send_event(&tx, &ctx, WorkerEvent::Log(line)).await;
        }
    }
    let last_error = err_handle.await.unwrap_or_default();
    match child.wait().await {
        Ok(status) if status.success() => {
            let message = match &last_destination {
                Some(path) => format!("Готово: {}", path.display()),
                None => format!("Готово: файлы сохранены в {}", spec.dest_dir.display()),
            };
            send_event(
                &tx,
                &ctx,
                WorkerEvent::TaskFinished {
                    id: spec.id,
                    success: true,
                    message,
                },
            )
            .await;
        }
        Ok(status) => {
            let message = if !last_error.is_empty() {
                format!("Ошибка yt-dlp: {last_error}")
            } else {
                format!("yt-dlp завершился с кодом {}", status.code().unwrap_or(-1))
            };
            send_event(
                &tx,
                &ctx,
                WorkerEvent::TaskFinished {
                    id: spec.id,
                    success: false,
                    message,
                },
            )
            .await;
        }
        Err(e) => {
            send_event(
                &tx,
                &ctx,
                WorkerEvent::TaskFinished {
                    id: spec.id,
                    success: false,
                    message: format!("Ошибка ожидания yt-dlp: {e}"),
                },
            )
            .await;
        }
    }
}

async fn run_metadata_fetch(
    tx: Sender<WorkerEvent>,
    ctx: egui::Context,
    url: String,
    proxy: Option<String>,
    cookies: CookiesSource,
) {
    let fail = |message: String| WorkerEvent::MediaInfoFailed {
        url: url.clone(),
        message,
    };
    let program = find_program("yt-dlp");
    let mut cmd = base_command(&program);
    cmd.arg("--dump-single-json")
        .arg("--encoding")
        .arg("utf-8")
        .arg("--no-playlist")
        .arg("--skip-download");
    cmd.args(cookies.args());
    if let Some(proxy_value) = &proxy {
        cmd.arg("--proxy").arg(proxy_value);
    }
    cmd.arg(&url);
    let output = match cmd.output().await {
        Ok(out) => out,
        Err(e) => {
            send_event(&tx, &ctx, fail(format!("не запустить yt-dlp: {e}"))).await;
            return;
        }
    };
    if !output.status.success() {
        let err_text = String::from_utf8_lossy(&output.stderr);
        let first = err_text.lines().next().unwrap_or("yt-dlp вернул ошибку").trim().to_string();
        send_event(&tx, &ctx, fail(first)).await;
        return;
    }
    let value: serde_json::Value = match serde_json::from_slice(&output.stdout) {
        Ok(v) => v,
        Err(e) => {
            send_event(&tx, &ctx, fail(format!("не разобрать ответ yt-dlp: {e}"))).await;
            return;
        }
    };
    let text_field = |keys: &[&str]| -> String {
        for key in keys {
            if let Some(s) = value.get(*key).and_then(|v| v.as_str()) {
                if !s.is_empty() {
                    return s.to_string();
                }
            }
        }
        String::new()
    };
    let info = MediaInfo {
        title: text_field(&["title"]),
        channel: text_field(&["channel", "uploader", "creator"]),
        duration_secs: value.get("duration").and_then(|v| v.as_f64()).map(|f| f as u64),
        thumbnail_url: text_field(&["thumbnail"]),
    };
    if info.title.is_empty() {
        send_event(&tx, &ctx, fail("в ответе yt-dlp нет названия".to_string())).await;
        return;
    }
    let thumbnail_url = info.thumbnail_url.clone();
    send_event(
        &tx,
        &ctx,
        WorkerEvent::MediaInfo {
            url: url.clone(),
            info,
        },
    )
    .await;
    if !thumbnail_url.is_empty() {
        let client = reqwest::Client::builder().user_agent("bydlo").build();
        if let Ok(client) = client {
            if let Ok(response) = client.get(&thumbnail_url).send().await {
                if response.status().is_success() {
                    if let Ok(bytes) = response.bytes().await {
                        send_event(
                            &tx,
                            &ctx,
                            WorkerEvent::ThumbnailBytes {
                                url: url.clone(),
                                bytes: bytes.to_vec(),
                            },
                        )
                        .await;
                    }
                }
            }
        }
    }
}

pub fn spawn_metadata_fetch(
    rt: &tokio::runtime::Runtime,
    tx: Sender<WorkerEvent>,
    ctx: egui::Context,
    url: String,
    proxy: Option<String>,
    cookies: CookiesSource,
) -> tokio::task::AbortHandle {
    rt.spawn(async move {
        run_metadata_fetch(tx, ctx, url, proxy, cookies).await;
    })
    .abort_handle()
}

pub fn spawn_download(
    rt: &tokio::runtime::Runtime,
    tx: Sender<WorkerEvent>,
    ctx: egui::Context,
    spec: DownloadSpec,
) -> tokio::task::AbortHandle {
    rt.spawn(async move {
        run_download(tx, ctx, spec).await;
    })
    .abort_handle()
}

pub fn spawn_retry_download(
    rt: &tokio::runtime::Runtime,
    tx: Sender<WorkerEvent>,
    ctx: egui::Context,
    spec: DownloadSpec,
) -> tokio::task::AbortHandle {
    rt.spawn(async move {
        let program = find_program("yt-dlp");
        let mut cmd = base_command(&program);
        cmd.arg("--rm-cache-dir");
        let _ = cmd.output().await;
        run_download(tx, ctx, spec).await;
    })
    .abort_handle()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_with_eta() {
        let info = parse_progress("[download]  25.0% of ~  100.00MiB at    5.00MiB/s ETA 00:15").unwrap();
        assert!((info.percent - 25.0).abs() < 0.01);
        assert_eq!(info.speed, "5.00MiB/s");
        assert_eq!(info.eta, "00:15");
        assert_eq!(info.total, "100.00 МиБ");
        assert_eq!(info.downloaded, "25.00 МиБ");
    }

    #[test]
    fn parses_finished_progress() {
        let info = parse_progress("[download] 100% of   10.00MiB in 00:00:03 at 3.33MiB/s").unwrap();
        assert!((info.percent - 100.0).abs() < 0.01);
        assert_eq!(info.speed, "3.33MiB/s");
    }

    #[test]
    fn ignores_other_lines() {
        assert!(parse_progress("[youtube] abc: Downloading webpage").is_none());
        assert!(parse_progress("plain text").is_none());
    }

    #[test]
    fn shortens_ffmpeg_build_suffix() {
        assert_eq!(
            short_ffmpeg_version("ffmpeg version n9.1-34-g0cad0744d7-20261211 Copyright (c) 2000-2026 the FFmpeg developers"),
            Some("ffmpeg n9.1".to_string())
        );
        assert_eq!(
            short_ffmpeg_version("ffmpeg version 7.1.1-full_build-www.gyan.dev Copyright"),
            Some("ffmpeg 7.1.1".to_string())
        );
        assert_eq!(
            short_ffmpeg_version("ffmpeg version N-9.1-34-g0cad0744d7-20261211 Copyright (c) 2000-2026 the FFmpeg developers"),
            Some("ffmpeg n9.1".to_string())
        );
    }

    #[test]
    fn parses_final_path() {
        assert_eq!(
            final_path(r"FINAL_PATH:C:\Users\borto\Downloads\video.mp4"),
            Some(PathBuf::from(r"C:\Users\borto\Downloads\video.mp4"))
        );
        assert_eq!(
            final_path(r#"FINAL_PATH: "C:\Users\borto\Downloads\video.mp4" "#),
            Some(PathBuf::from(r"C:\Users\borto\Downloads\video.mp4"))
        );
        assert_eq!(final_path("plain text"), None);
    }

    #[test]
    fn formats_bytes() {
        assert_eq!(format_bytes(512.0), "512 Б");
        assert_eq!(format_bytes(1024.0), "1.00 КиБ");
        assert_eq!(format_bytes(1536.0 * 1024.0), "1.50 МиБ");
    }
}
