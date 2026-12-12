use std::path::{Path, PathBuf};

use futures_util::StreamExt;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc::Sender;

use crate::models::{ToolKind, ToolUpdateInfo, ToolUpdateState, WorkerEvent};
use crate::worker::{ffmpeg_version, format_bytes, no_window, send_event, yt_version};

const FFMPEG_URL: &str = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";
const YTDLP_EXE_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";

#[cfg(not(windows))]
fn no_window_std(_cmd: &mut std::process::Command) {}

pub(crate) fn http_client() -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder().user_agent("bydlo").build()
}

async fn log_line(tx: &Sender<WorkerEvent>, ctx: &egui::Context, message: String) {
    send_event(tx, ctx, WorkerEvent::Log(message)).await;
}

pub fn find_in_path(file_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(file_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn local_bin_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join("bin");
        }
    }
    PathBuf::from("bin")
}

pub fn local_bin_program(name: &str) -> Option<PathBuf> {
    let candidate = local_bin_dir().join(format!("{name}.exe"));
    if candidate.is_file() {
        Some(candidate)
    } else {
        None
    }
}

pub fn find_program(name: &str) -> PathBuf {
    if let Some(found) = find_in_path(&format!("{name}.exe")) {
        return found;
    }
    if let Some(found) = find_in_path(name) {
        return found;
    }
    if let Some(found) = local_bin_program(name) {
        return found;
    }
    PathBuf::from(name)
}

pub fn ffmpeg_install_dir() -> PathBuf {
    if let Some(found) = find_in_path("ffmpeg.exe") {
        if let Some(parent) = found.parent() {
            return parent.to_path_buf();
        }
    }
    local_bin_dir()
}

#[cfg(windows)]
pub fn add_local_bin_to_user_path() -> Result<(), String> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY_CURRENT_USER,
        KEY_QUERY_VALUE, KEY_SET_VALUE, REG_EXPAND_SZ,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
    };
    let dir_text = local_bin_dir().display().to_string();
    let dir_trimmed = dir_text.trim_end_matches('\\').to_lowercase();
    unsafe {
        let subkey: Vec<u16> = "Environment".encode_utf16().chain(std::iter::once(0)).collect();
        let mut key: windows_sys::Win32::System::Registry::HKEY = std::ptr::null_mut();
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            &mut key,
        );
        if status != 0 {
            return Err(format!("не открыть HKCU\\Environment: код {status}"));
        }
        let name: Vec<u16> = "Path".encode_utf16().chain(std::iter::once(0)).collect();
        let mut needed: u32 = 0;
        let query = RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut needed,
        );
        let mut current = String::new();
        if query == 0 && needed > 0 {
            let mut buffer = vec![0u8; needed as usize];
            let mut got = needed;
            let query2 = RegQueryValueExW(
                key,
                name.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                buffer.as_mut_ptr(),
                &mut got,
            );
            if query2 == 0 {
                let units: Vec<u16> = buffer
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u16::from_le_bytes(*pair))
                    .collect();
                current = String::from_utf16_lossy(&units)
                    .trim_end_matches('\0')
                    .to_string();
            }
        }
        let already = current.split(';').any(|part| {
            part.trim().trim_end_matches('\\').to_lowercase() == dir_trimmed
        });
        if already {
            RegCloseKey(key);
            return Ok(());
        }
        let new_value = if current.trim().is_empty() {
            dir_text.clone()
        } else {
            format!("{};{}", current.trim_end_matches(';'), dir_text)
        };
        let mut wide: Vec<u16> = new_value.encode_utf16().collect();
        wide.push(0);
        let bytes: Vec<u8> = wide.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        let set_status = RegSetValueExW(
            key,
            name.as_ptr(),
            0,
            REG_EXPAND_SZ,
            bytes.as_ptr(),
            bytes.len() as u32,
        );
        RegCloseKey(key);
        if set_status != 0 {
            return Err(format!("не записать Path в HKCU\\Environment: код {set_status}"));
        }
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            subkey.as_ptr() as windows_sys::Win32::Foundation::LPARAM,
            SMTO_ABORTIFHUNG,
            5000,
            std::ptr::null_mut(),
        );
        std::env::set_var("PATH", &new_value);
        Ok(())
    }
}

#[cfg(not(windows))]
pub fn add_local_bin_to_user_path() -> Result<(), String> {
    Ok(())
}

fn extract_ffmpeg_exes_from_file(zip_path: &Path, target_dir: &Path) -> Result<Vec<String>, String> {
    let file = std::fs::File::open(zip_path).map_err(|e| format!("не открыть архив: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("не открыть архив: {e}"))?;
    let wanted = ["ffmpeg.exe", "ffprobe.exe", "ffplay.exe"];
    let mut extracted: Vec<String> = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("запись архива: {e}"))?;
        let name = entry.name().replace('\\', "/");
        let file_name = name.rsplit('/').next().unwrap_or("").to_string();
        if wanted.contains(&file_name.as_str()) && !extracted.contains(&file_name) {
            let tmp_path = target_dir.join(format!("{file_name}.new"));
            {
                let mut out = std::fs::File::create(&tmp_path)
                    .map_err(|e| format!("не создать {}: {e}", tmp_path.display()))?;
                std::io::copy(&mut entry, &mut out)
                    .map_err(|e| format!("не записать {file_name}: {e}"))?;
            }
            let dest_path = target_dir.join(&file_name);
            std::fs::rename(&tmp_path, &dest_path).map_err(|e| {
                format!(
                    "не заменить {}: {e} (возможно, файл сейчас используется)",
                    dest_path.display()
                )
            })?;
            extracted.push(file_name);
        }
    }
    if extracted.len() < wanted.len() {
        return Err(format!(
            "в архиве найдены не все exe, найдено: {}",
            extracted.join(", ")
        ));
    }
    Ok(extracted)
}

async fn update_ffmpeg(tx: &Sender<WorkerEvent>, ctx: &egui::Context) -> Result<PathBuf, String> {
    let target_dir = ffmpeg_install_dir();
    tokio::fs::create_dir_all(&target_dir)
        .await
        .map_err(|e| format!("не создать папку {}: {e}", target_dir.display()))?;
    match find_in_path("ffmpeg.exe").or_else(|| local_bin_program("ffmpeg")) {
        Some(current) => log_line(tx, ctx, format!("Текущий FFmpeg: {}", current.display())).await,
        None => log_line(tx, ctx, format!("FFmpeg не найден, обновление будет установлено в {}", target_dir.display())).await,
    }
    log_line(tx, ctx, "Скачивание ffmpeg-master-latest-win64-gpl.zip с GitHub (BtbN/FFmpeg-Builds)…".to_string()).await;
    let client = http_client().map_err(|e| format!("не создать HTTP-клиент: {e}"))?;
    let response = client
        .get(FFMPEG_URL)
        .send()
        .await
        .map_err(|e| format!("запрос не выполнен: {e}"))?
        .error_for_status()
        .map_err(|e| format!("сервер вернул ошибку: {e}"))?;
    let total = response.content_length().unwrap_or(0);
    let zip_path = std::env::temp_dir().join("bydlo-ffmpeg-update.zip");
    let mut file = tokio::fs::File::create(&zip_path)
        .await
        .map_err(|e| format!("не создать временный файл архива: {e}"))?;
    let mut stream = response.bytes_stream();
    let mut downloaded: u64 = 0;
    let mut last_percent: i64 = -1;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("ошибка скачивания: {e}"))?;
        downloaded += chunk.len() as u64;
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("ошибка записи архива: {e}"))?;
        if total > 0 {
            let percent = (downloaded as i64 * 100) / total as i64;
            if (percent >= last_percent + 5 || percent >= 100) && percent != last_percent {
                last_percent = percent;
                send_event(tx, ctx, WorkerEvent::ToolProgress { tool: ToolKind::Ffmpeg, percent: Some(percent as f32 / 100.0), unpacking: false }).await;
                log_line(tx, ctx, format!("Скачивание FFmpeg: {} из {} ({}%)", format_bytes(downloaded as f64), format_bytes(total as f64), percent)).await;
            }
        }
    }
    file.flush()
        .await
        .map_err(|e| format!("ошибка записи архива: {e}"))?;
    drop(file);
    send_event(tx, ctx, WorkerEvent::ToolProgress { tool: ToolKind::Ffmpeg, percent: None, unpacking: true }).await;
    log_line(tx, ctx, "Распаковка ffmpeg.exe, ffprobe.exe, ffplay.exe…".to_string()).await;
    let dir_for_extract = target_dir.clone();
    let zip_for_extract = zip_path.clone();
    let extracted =
        tokio::task::spawn_blocking(move || extract_ffmpeg_exes_from_file(&zip_for_extract, &dir_for_extract))
            .await
            .map_err(|e| format!("фоновая распаковка прервана: {e}"))??;
    let _ = tokio::fs::remove_file(&zip_path).await;
    for name in &extracted {
        log_line(tx, ctx, format!("Обновлён {}", target_dir.join(name).display())).await;
    }
    if target_dir == local_bin_dir() {
        match add_local_bin_to_user_path() {
            Ok(()) => log_line(tx, ctx, format!("Папка {} добавлена в пользовательский Path", target_dir.display())).await,
            Err(e) => log_line(tx, ctx, format!("Не удалось добавить bin/ в Path: {e}")).await,
        }
    }
    Ok(target_dir)
}

pub fn spawn_ffmpeg_update(rt: &tokio::runtime::Runtime, tx: Sender<WorkerEvent>, ctx: egui::Context) {
    rt.spawn(async move {
        send_event(&tx, &ctx, WorkerEvent::FfmpegUpdating(true)).await;
        match update_ffmpeg(&tx, &ctx).await {
            Ok(dir) => {
                log_line(&tx, &ctx, format!("FFmpeg обновлён в {}", dir.display())).await;
                let version = ffmpeg_version().await;
                send_event(&tx, &ctx, WorkerEvent::FfmpegVersion(version)).await;
            }
            Err(e) => log_line(&tx, &ctx, format!("Ошибка обновления FFmpeg: {e}")).await,
        }
        send_event(&tx, &ctx, WorkerEvent::FfmpegUpdating(false)).await;
    });
}

async fn install_ytdlp(tx: &Sender<WorkerEvent>, ctx: &egui::Context) -> Result<PathBuf, String> {
    let dir = local_bin_dir();
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("не создать папку {}: {e}", dir.display()))?;
    log_line(tx, ctx, "Скачивание yt-dlp.exe с GitHub Releases…".to_string()).await;
    let client = http_client().map_err(|e| format!("не создать HTTP-клиент: {e}"))?;
    let response = client
        .get(YTDLP_EXE_URL)
        .send()
        .await
        .map_err(|e| format!("запрос не выполнен: {e}"))?
        .error_for_status()
        .map_err(|e| format!("сервер вернул ошибку: {e}"))?;
    let total = response.content_length().unwrap_or(0);
    let tmp_path = dir.join("yt-dlp.exe.new");
    let mut file = tokio::fs::File::create(&tmp_path)
        .await
        .map_err(|e| format!("не создать временный файл: {e}"))?;
    let mut stream = response.bytes_stream();
    let mut downloaded: u64 = 0;
    let mut last_percent: i64 = -1;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("ошибка скачивания: {e}"))?;
        downloaded += chunk.len() as u64;
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("ошибка записи yt-dlp.exe: {e}"))?;
        if total > 0 {
            let percent = (downloaded as i64 * 100) / total as i64;
            if percent != last_percent {
                last_percent = percent;
                send_event(tx, ctx, WorkerEvent::ToolProgress { tool: ToolKind::YtDlp, percent: Some(percent as f32 / 100.0), unpacking: false }).await;
            }
        }
    }
    file.flush()
        .await
        .map_err(|e| format!("ошибка записи yt-dlp.exe: {e}"))?;
    drop(file);
    let dest_path = dir.join("yt-dlp.exe");
    tokio::fs::rename(&tmp_path, &dest_path)
        .await
        .map_err(|e| format!("не заменить {}: {e} (возможно, файл сейчас используется)", dest_path.display()))?;
    match add_local_bin_to_user_path() {
        Ok(()) => log_line(tx, ctx, format!("Папка {} добавлена в пользовательский Path", dir.display())).await,
        Err(e) => log_line(tx, ctx, format!("Не удалось добавить bin/ в Path: {e}")).await,
    }
    Ok(dest_path)
}

pub fn spawn_ytdlp_install(rt: &tokio::runtime::Runtime, tx: Sender<WorkerEvent>, ctx: egui::Context) {
    rt.spawn(async move {
        send_event(&tx, &ctx, WorkerEvent::YtUpdating(true)).await;
        match install_ytdlp(&tx, &ctx).await {
            Ok(path) => {
                log_line(&tx, &ctx, format!("yt-dlp установлен в {}", path.display())).await;
                let version = yt_version().await;
                send_event(&tx, &ctx, WorkerEvent::YtVersion(version)).await;
            }
            Err(e) => log_line(&tx, &ctx, format!("Ошибка установки yt-dlp: {e}")).await,
        }
        send_event(&tx, &ctx, WorkerEvent::ToolProgress { tool: ToolKind::YtDlp, percent: None, unpacking: false }).await;
        send_event(&tx, &ctx, WorkerEvent::YtUpdating(false)).await;
    });
}

fn ffmpeg_build_date(line: &str) -> Option<String> {
    let token = line.split_whitespace().nth(2)?;
    let last = token.rsplit('-').next()?;
    if last.len() == 8 && last.chars().all(|c| c.is_ascii_digit()) {
        Some(last.to_string())
    } else {
        None
    }
}

fn ffmpeg_date_from_url(url: &str) -> Option<String> {
    let start = url.find("autobuild-")? + "autobuild-".len();
    let rest = &url[start..];
    let mut parts = rest.split('-');
    let year = parts.next()?;
    let month = parts.next()?;
    let day = parts.next()?;
    let valid = [year, month, day]
        .iter()
        .all(|part| part.chars().all(|c| c.is_ascii_digit()));
    if year.len() == 4 && month.len() == 2 && day.len() == 2 && valid {
        Some(format!("{year}{month}{day}"))
    } else {
        None
    }
}

async fn program_first_line(name: &str, arg: &str) -> Option<String> {
    let program = find_program(name);
    let mut cmd = tokio::process::Command::new(&program);
    no_window(&mut cmd);
    let output = cmd.arg(arg).output().await.ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout).lines().next().map(str::to_string)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn parse_date_days(text: &str) -> Option<i64> {
    let trimmed = text.trim();
    let compact: String = trimmed.chars().take(8).collect();
    if compact.len() == 8 && compact.chars().all(|c| c.is_ascii_digit()) {
        let rest_digit = trimmed.chars().nth(8).map(|c| c.is_ascii_digit()).unwrap_or(false);
        if !rest_digit {
            let year: i64 = compact[0..4].parse().ok()?;
            let month: i64 = compact[4..6].parse().ok()?;
            let day: i64 = compact[6..8].parse().ok()?;
            return Some(days_from_civil(year, month, day));
        }
    }
    let mut parts = trimmed
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty());
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    Some(days_from_civil(year, month, day))
}

fn lag_days(installed: &str, latest: &str) -> Option<i64> {
    let installed_days = parse_date_days(installed)?;
    let latest_days = parse_date_days(latest)?;
    Some((latest_days - installed_days).max(0))
}

async fn check_yt_update_state() -> Option<ToolUpdateState> {
    let first = program_first_line("yt-dlp", "--version").await?;
    let installed = first.split_whitespace().next()?.to_string();
    let client = http_client().ok()?;
    let response = client
        .get("https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest")
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let body = response.text().await.ok()?;
    let value: serde_json::Value = serde_json::from_str(&body).ok()?;
    let latest = value
        .get("tag_name")?
        .as_str()?
        .trim()
        .trim_start_matches('v')
        .to_string();
    if latest.is_empty() {
        return None;
    }
    if installed == latest {
        return Some(ToolUpdateState::UpToDate);
    }
    let published = value.get("published_at").and_then(|field| field.as_str());
    let lag = published
        .and_then(|date| lag_days(&installed, date))
        .or_else(|| lag_days(&installed, &latest));
    Some(ToolUpdateState::Outdated(ToolUpdateInfo {
        lag_days: lag,
        latest,
    }))
}

async fn check_ffmpeg_update_state() -> Option<ToolUpdateState> {
    let first = program_first_line("ffmpeg", "-version").await?;
    let installed_date = ffmpeg_build_date(&first)?;
    let client = http_client().ok()?;
    let response = client
        .head(FFMPEG_URL)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let latest_date = ffmpeg_date_from_url(response.url().as_str())?;
    if installed_date == latest_date {
        return Some(ToolUpdateState::UpToDate);
    }
    let lag = lag_days(&installed_date, &latest_date);
    let latest = format!("{}-{}-{}", &latest_date[0..4], &latest_date[4..6], &latest_date[6..8]);
    Some(ToolUpdateState::Outdated(ToolUpdateInfo {
        lag_days: lag,
        latest,
    }))
}

pub fn spawn_latest_version_checks(
    rt: &tokio::runtime::Runtime,
    tx: Sender<WorkerEvent>,
    ctx: egui::Context,
) {
    rt.spawn(async move {
        if let Some(state) = check_yt_update_state().await {
            send_event(&tx, &ctx, WorkerEvent::YtUpdateState(state)).await;
        }
        if let Some(state) = check_ffmpeg_update_state().await {
            send_event(&tx, &ctx, WorkerEvent::FfmpegUpdateState(state)).await;
        }
    });
}

#[cfg(windows)]
fn wide_path(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.len() >= 4 && wide[..4] == [92, 92, 63, 92] {
        wide.drain(..4);
    }
    wide
}

#[cfg(windows)]
fn wide_path_nul(path: &Path) -> Vec<u16> {
    let mut wide = wide_path(path);
    wide.push(0);
    wide
}

#[cfg(windows)]
fn shell_open_dir(path: &Path) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let verb: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    let wide = wide_path_nul(path);
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

#[cfg(windows)]
fn select_file_in_explorer(path: &Path) -> bool {
    use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows_sys::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems};
    unsafe {
        let hr_init = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let need_uninit = hr_init == 0 || hr_init == 1;
        let wide = wide_path_nul(path);
        let pidl = ILCreateFromPathW(wide.as_ptr());
        let mut selected = false;
        if !pidl.is_null() {
            let hr = SHOpenFolderAndSelectItems(pidl, 0, std::ptr::null(), 0);
            selected = hr >= 0;
            ILFree(pidl);
        }
        if need_uninit {
            CoUninitialize();
        }
        selected
    }
}

pub fn open_folder(path: &Path) {
    #[cfg(windows)]
    {
        if path.is_file() {
            open_file_in_explorer(path);
        } else {
            shell_open_dir(path);
        }
    }
    #[cfg(not(windows))]
    {
        let dir = if path.is_file() {
            path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
        } else {
            path.to_path_buf()
        };
        let mut cmd = std::process::Command::new("xdg-open");
        no_window_std(&mut cmd);
        let _ = cmd.arg(dir).spawn();
    }
}

pub fn open_file_in_explorer(path: &Path) {
    #[cfg(windows)]
    {
        if path.is_file() {
            if select_file_in_explorer(path) {
                return;
            }
            if let Some(parent) = path.parent() {
                shell_open_dir(parent);
            }
        } else if path.is_dir() {
            shell_open_dir(path);
        } else if let Some(parent) = path.parent() {
            shell_open_dir(parent);
        }
    }
    #[cfg(not(windows))]
    {
        open_folder(path);
    }
}

#[cfg(windows)]
pub fn copy_file_to_clipboard(path: &Path) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{GetLastError, GlobalFree};
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT};
    use windows_sys::Win32::System::Ole::CF_HDROP;
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE};
    if !path.is_file() {
        return Err(format!("Файл не найден на диске: {}", path.display()));
    }
    #[repr(C)]
    struct DropFiles {
        p_files: u32,
        pt_x: i32,
        pt_y: i32,
        f_nc: i32,
        f_wide: i32,
    }
    let wide = wide_path(path);
    let header = DropFiles {
        p_files: 20,
        pt_x: 0,
        pt_y: 0,
        f_nc: 0,
        f_wide: 1,
    };
    let mut data: Vec<u8> = Vec::new();
    data.extend_from_slice(unsafe {
        std::slice::from_raw_parts(
            std::ptr::addr_of!(header).cast::<u8>(),
            std::mem::size_of::<DropFiles>(),
        )
    });
    for unit in &wide {
        data.extend_from_slice(&unit.to_le_bytes());
    }
    data.extend_from_slice(&0u16.to_le_bytes());
    data.extend_from_slice(&0u16.to_le_bytes());
    unsafe {
        let class_name: Vec<u16> = "STATIC".encode_utf16().chain(std::iter::once(0)).collect();
        let window_name: Vec<u16> = vec![0];
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            window_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            let code = GetLastError();
            return Err(format!(
                "Не удалось создать окно буфера обмена (ошибка {code})"
            ));
        }
        let result = (|| {
            let hglobal = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, data.len());
            if hglobal.is_null() {
                let code = GetLastError();
                return Err(format!(
                    "Не удалось выделить память для буфера обмена (ошибка {code})"
                ));
            }
            let locked = GlobalLock(hglobal);
            if locked.is_null() {
                let code = GetLastError();
                let _ = GlobalFree(hglobal);
                return Err(format!(
                    "Не удалось заблокировать память для буфера обмена (ошибка {code})"
                ));
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), locked as *mut u8, data.len());
            let _ = GlobalUnlock(hglobal);
            if OpenClipboard(hwnd) == 0 {
                let code = GetLastError();
                let _ = GlobalFree(hglobal);
                return Err(format!(
                    "Не удалось открыть буфер обмена (ошибка {code})"
                ));
            }
            if EmptyClipboard() == 0 {
                let code = GetLastError();
                let _ = GlobalFree(hglobal);
                let _ = CloseClipboard();
                return Err(format!(
                    "Не удалось очистить буфер обмена (ошибка {code})"
                ));
            }
            if SetClipboardData(CF_HDROP as u32, hglobal).is_null() {
                let code = GetLastError();
                let _ = GlobalFree(hglobal);
                let _ = CloseClipboard();
                return Err(format!(
                    "Не удалось поместить файл в буфер обмена (ошибка {code})"
                ));
            }
            let _ = CloseClipboard();
            Ok(())
        })();
        let _ = DestroyWindow(hwnd);
        result
    }
}

#[cfg(not(windows))]
pub fn copy_file_to_clipboard(_path: &Path) -> Result<(), String> {
    Err("Копирование файла в буфер обмена не поддерживается на этой платформе.".to_string())
}

#[cfg(windows)]
pub fn recycle_file(path: &Path) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT, SHFileOperationW, SHFILEOPSTRUCTW};
    if !path.is_file() {
        return Err(format!("Файл не найден на диске: {}", path.display()));
    }
    let mut wide = wide_path(path);
    wide.push(0);
    wide.push(0);
    unsafe {
        let mut op: SHFILEOPSTRUCTW = std::mem::zeroed();
        op.wFunc = FO_DELETE;
        op.pFrom = wide.as_ptr();
        op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT) as u16;
        let res = SHFileOperationW(&mut op);
        if res == 0 {
            Ok(())
        } else {
            Err(format!(
                "Не удалось переместить файл в корзину (код {res})"
            ))
        }
    }
}

#[cfg(not(windows))]
pub fn recycle_file(_path: &Path) -> Result<(), String> {
    Err("Перемещение файла в корзину не поддерживается на этой платформе.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    #[test]
    fn extracts_exes_regardless_of_depth() {
        let dir = std::env::temp_dir().join(format!("bydlo-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut buffer = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(Cursor::new(&mut buffer));
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file("ffmpeg-master-latest-win64-gpl/bin/ffmpeg.exe", options).unwrap();
            writer.write_all(b"ffmpeg").unwrap();
            writer.start_file("ffmpeg-master-latest-win64-gpl/bin/ffprobe.exe", options).unwrap();
            writer.write_all(b"ffprobe").unwrap();
            writer.start_file("other/ffplay.exe", options).unwrap();
            writer.write_all(b"ffplay").unwrap();
            writer.start_file("ffmpeg-master-latest-win64-gpl/doc/readme.txt", options).unwrap();
            writer.write_all(b"text").unwrap();
            writer.finish().unwrap();
        }
        let zip_path = dir.join("test.zip");
        std::fs::write(&zip_path, &buffer).unwrap();
        let extracted = extract_ffmpeg_exes_from_file(&zip_path, &dir).unwrap();
        assert_eq!(extracted.len(), 3);
        assert_eq!(std::fs::read_to_string(dir.join("ffmpeg.exe")).unwrap(), "ffmpeg");
        assert_eq!(std::fs::read_to_string(dir.join("ffprobe.exe")).unwrap(), "ffprobe");
        assert_eq!(std::fs::read_to_string(dir.join("ffplay.exe")).unwrap(), "ffplay");
        assert!(!dir.join("readme.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_ffmpeg_build_dates() {
        assert_eq!(
            ffmpeg_build_date("ffmpeg version n9.1-34-g0cad0744d7-20261211 Copyright"),
            Some("20261211".to_string())
        );
        assert_eq!(
            ffmpeg_build_date("ffmpeg version 7.1.1-full_build-www.gyan.dev Copyright"),
            None
        );
        assert_eq!(
            ffmpeg_date_from_url("https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-12-11-12-34/ffmpeg-master-latest-win64-gpl.zip"),
            Some("20261211".to_string())
        );
    }

    #[test]
    fn computes_lag_days_between_release_dates() {
        assert_eq!(lag_days("2026.01.03", "2026-01-15T12:00:00Z"), Some(12));
        assert_eq!(lag_days("20261206", "2026-12-11"), Some(5));
        assert_eq!(lag_days("2026-02-28", "2026-03-01"), Some(1));
        assert_eq!(lag_days("2026-03-01", "2026-02-28"), Some(0));
        assert_eq!(lag_days("unknown", "2026-01-15"), None);
    }
}
