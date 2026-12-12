use std::path::{Path, PathBuf};

use futures_util::StreamExt;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc::Sender;

use crate::models::WorkerEvent;
use crate::worker::{ffmpeg_version, format_bytes, send_event};

const FFMPEG_URL: &str = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";

#[cfg(windows)]
fn no_window(cmd: &mut tokio::process::Command) {
    cmd.creation_flags(0x08000000);
}

#[cfg(not(windows))]
fn no_window(_cmd: &mut tokio::process::Command) {}

#[cfg(not(windows))]
fn no_window_std(_cmd: &mut std::process::Command) {}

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
        Some(current) => {
            send_event(
                tx,
                ctx,
                WorkerEvent::Log(format!("Текущий FFmpeg: {}", current.display())),
            )
            .await;
        }
        None => {
            send_event(
                tx,
                ctx,
                WorkerEvent::Log(format!(
                    "FFmpeg не найден, обновление будет установлено в {}",
                    target_dir.display()
                )),
            )
            .await;
        }
    }
    send_event(
        tx,
        ctx,
        WorkerEvent::Log("Скачивание ffmpeg-master-latest-win64-gpl.zip с GitHub (BtbN/FFmpeg-Builds)…".to_string()),
    )
    .await;
    let client = reqwest::Client::builder()
        .user_agent("bydlo")
        .build()
        .map_err(|e| format!("не создать HTTP-клиент: {e}"))?;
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
                send_event(
                    tx,
                    ctx,
                    WorkerEvent::Log(format!(
                        "Скачивание FFmpeg: {} из {} ({}%)",
                        format_bytes(downloaded as f64),
                        format_bytes(total as f64),
                        percent
                    )),
                )
                .await;
            }
        }
    }
    file.flush()
        .await
        .map_err(|e| format!("ошибка записи архива: {e}"))?;
    drop(file);
    send_event(
        tx,
        ctx,
        WorkerEvent::Log("Распаковка ffmpeg.exe, ffprobe.exe, ffplay.exe…".to_string()),
    )
    .await;
    let dir_for_extract = target_dir.clone();
    let zip_for_extract = zip_path.clone();
    let extracted =
        tokio::task::spawn_blocking(move || extract_ffmpeg_exes_from_file(&zip_for_extract, &dir_for_extract))
            .await
            .map_err(|e| format!("фоновая распаковка прервана: {e}"))??;
    let _ = tokio::fs::remove_file(&zip_path).await;
    for name in &extracted {
        send_event(
            tx,
            ctx,
            WorkerEvent::Log(format!("Обновлён {}", target_dir.join(name).display())),
        )
        .await;
    }
    Ok(target_dir)
}

pub fn spawn_ffmpeg_update(rt: &tokio::runtime::Runtime, tx: Sender<WorkerEvent>, ctx: egui::Context) {
    rt.spawn(async move {
        send_event(&tx, &ctx, WorkerEvent::FfmpegUpdating(true)).await;
        match update_ffmpeg(&tx, &ctx).await {
            Ok(dir) => {
                send_event(
                    &tx,
                    &ctx,
                    WorkerEvent::Log(format!("FFmpeg обновлён в {}", dir.display())),
                )
                .await;
                let version = ffmpeg_version().await;
                send_event(&tx, &ctx, WorkerEvent::FfmpegVersion(version)).await;
            }
            Err(e) => {
                send_event(
                    &tx,
                    &ctx,
                    WorkerEvent::Log(format!("Ошибка обновления FFmpeg: {e}")),
                )
                .await;
            }
        }
        send_event(&tx, &ctx, WorkerEvent::FfmpegUpdating(false)).await;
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

async fn check_yt_update_available() -> Option<bool> {
    let program = find_program("yt-dlp");
    let mut cmd = tokio::process::Command::new(&program);
    no_window(&mut cmd);
    let output = cmd.arg("--version").output().await.ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let installed = stdout.lines().next()?.split_whitespace().next()?.to_string();
    let client = reqwest::Client::builder().user_agent("bydlo").build().ok()?;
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
    Some(installed != latest)
}

async fn check_ffmpeg_update_available() -> Option<bool> {
    let program = find_program("ffmpeg");
    let mut cmd = tokio::process::Command::new(&program);
    no_window(&mut cmd);
    let output = cmd.arg("-version").output().await.ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let installed_date = ffmpeg_build_date(stdout.lines().next()?)?;
    let client = reqwest::Client::builder().user_agent("bydlo").build().ok()?;
    let response = client
        .head(FFMPEG_URL)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let latest_date = ffmpeg_date_from_url(response.url().as_str())?;
    Some(installed_date != latest_date)
}

pub fn spawn_latest_version_checks(
    rt: &tokio::runtime::Runtime,
    tx: Sender<WorkerEvent>,
    ctx: egui::Context,
) {
    rt.spawn(async move {
        let yt_available = check_yt_update_available().await;
        send_event(&tx, &ctx, WorkerEvent::YtUpdateAvailable(yt_available)).await;
        let ffmpeg_available = check_ffmpeg_update_available().await;
        send_event(
            &tx,
            &ctx,
            WorkerEvent::FfmpegUpdateAvailable(ffmpeg_available),
        )
        .await;
    });
}

#[cfg(windows)]
fn wide_path_nul(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.len() >= 4 && wide[..4] == [92, 92, 63, 92] {
        wide.drain(..4);
    }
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

#[allow(dead_code)]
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
#[allow(dead_code)]
pub fn copy_file_to_clipboard(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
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
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.len() >= 4 && wide[..4] == [92, 92, 63, 92] {
        wide.drain(..4);
    }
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
#[allow(dead_code)]
pub fn copy_file_to_clipboard(_path: &Path) -> Result<(), String> {
    Err("Копирование файла в буфер обмена не поддерживается на этой платформе.".to_string())
}

#[cfg(windows)]
#[allow(dead_code)]
pub fn recycle_file(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT, SHFileOperationW, SHFILEOPSTRUCTW};
    if !path.is_file() {
        return Err(format!("Файл не найден на диске: {}", path.display()));
    }
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.len() >= 4 && wide[..4] == [92, 92, 63, 92] {
        wide.drain(..4);
    }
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
#[allow(dead_code)]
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
}
