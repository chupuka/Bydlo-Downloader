use std::path::{Path, PathBuf};

use futures_util::StreamExt;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc::Sender;

use crate::models::WorkerEvent;
use crate::worker::{ffmpeg_version, format_bytes, send_event};

const FFMPEG_URL: &str = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";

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

pub fn open_folder(path: &Path) {
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("explorer.exe");
        if path.is_file() {
            cmd.arg(format!("/select,{}", path.display()));
        } else {
            cmd.arg(path);
        }
        let _ = cmd.spawn();
    }
    #[cfg(not(windows))]
    {
        let dir = if path.is_file() {
            path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
        } else {
            path.to_path_buf()
        };
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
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
}
