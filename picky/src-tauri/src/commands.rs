use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::Serialize;
use tauri::{AppHandle, Manager};

#[derive(Debug, Serialize)]
pub struct ImagePair {
    pub preview: String,
    pub raw: String,
}

#[tauri::command]
pub async fn contains_images(path: String) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || contains_images_sync(path))
        .await
        .map_err(|error| error.to_string())?
}

fn contains_images_sync(path: String) -> Result<bool, String> {
    let dir = Path::new(&path);

    if !dir.exists() || !dir.is_dir() {
        return Err("Invalid folder".into());
    }

    let raw_extensions = [
        "cr2", "cr3", "nef", "arw", "dng", "orf", "rw2", "raf", "sr2", "pef",
    ];

    let mut previews: HashMap<String, ()> = HashMap::new();
    let mut raws: HashMap<String, ()> = HashMap::new();

    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();

        if !path.is_file() {
            continue;
        }

        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase());

        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string());

        match (ext, stem) {
            (Some(ext), Some(stem)) if ["jpg", "jpeg", "png"].contains(&ext.as_str()) => {
                previews.insert(stem, ());
            }
            (Some(ext), Some(stem)) if raw_extensions.contains(&ext.as_str()) => {
                raws.insert(stem, ());
            }
            _ => {}
        }
    }

    if previews.is_empty() {
        return Ok(false);
    }

    for stem in previews.keys() {
        if !raws.contains_key(stem) {
            return Ok(false);
        }
    }

    Ok(true)
}

#[tauri::command]
pub async fn map_images(app: AppHandle, path: String) -> Result<Vec<ImagePair>, String> {
    let asset_scope = app.asset_protocol_scope();
    tauri::async_runtime::spawn_blocking(move || {
        let folder = fs::canonicalize(&path).map_err(|error| error.to_string())?;
        if !folder.is_dir() {
            return Err("Invalid folder".into());
        }

        let mut images = map_images_sync(path)?;
        for image in &mut images {
            let preview = fs::canonicalize(&image.preview).map_err(|error| error.to_string())?;
            if !preview.starts_with(&folder) {
                return Err("Preview is outside the selected folder".into());
            }
            asset_scope
                .allow_file(&preview)
                .map_err(|error| error.to_string())?;
            image.preview = preview.to_string_lossy().into_owned();
        }

        Ok(images)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn map_images_sync(path: String) -> Result<Vec<ImagePair>, String> {
    let dir = Path::new(&path);

    if !dir.exists() || !dir.is_dir() {
        return Err("Invalid folder".into());
    }

    let mut previews: HashMap<String, String> = HashMap::new();
    let mut raws: HashMap<String, String> = HashMap::new();

    let raw_extensions = [
        "cr2", "cr3", "nef", "arw", "dng", "orf", "rw2", "raf", "sr2", "pef",
    ];

    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();

        if !path.is_file() {
            continue;
        }

        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase());

        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string());

        match (ext, stem) {
            (Some(ext), Some(stem)) if ["jpg", "jpeg", "png"].contains(&ext.as_str()) => {
                previews.insert(stem, path.to_string_lossy().to_string());
            }
            (Some(ext), Some(stem)) if raw_extensions.contains(&ext.as_str()) => {
                raws.insert(stem, path.to_string_lossy().to_string());
            }
            _ => {}
        }
    }

    let mut result = Vec::new();

    for (stem, preview) in previews {
        if let Some(raw) = raws.get(&stem) {
            result.push(ImagePair {
                preview,
                raw: raw.clone(),
            });
        }
    }

    result.sort_by(|left, right| left.preview.cmp(&right.preview));
    Ok(result)
}

#[tauri::command]
pub async fn copy_image_to_wanna_edit(image_path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || copy_image_to_wanna_edit_sync(image_path))
        .await
        .map_err(|error| error.to_string())?
}

fn copy_image_to_wanna_edit_sync(image_path: String) -> Result<(), String> {
    let image_path = Path::new(&image_path);

    let file_name = image_path
        .file_name()
        .ok_or_else(|| "Invalid filepath".to_string())?;

    let target_dir = image_path
        .parent()
        .ok_or_else(|| "No parent-directory found".to_string())?
        .join("wanna_edit");

    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;

    let target_path = target_dir.join(file_name);

    fs::copy(image_path, &target_path).map_err(|e| e.to_string())?;

    Ok(())
}
