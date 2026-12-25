//! Dónde están Ableton Live y la User Library.

use super::xml;
use crate::Result;
use std::path::{Path, PathBuf};

fn numbers(name: &str) -> Vec<u32> {
    name.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).collect()).unwrap_or_default()
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// El Live 12 instalado (o `$AUTO_SAMPLE_LIVE_APP`).
pub fn app() -> Result<PathBuf> {
    if let Some(p) = std::env::var_os("AUTO_SAMPLE_LIVE_APP") {
        return Ok(p.into());
    }
    let mut apps: Vec<PathBuf> =
        entries(Path::new("/Applications")).into_iter().filter(|p| file_name(p).starts_with("Ableton Live 12") && file_name(p).ends_with(".app")).collect();
    apps.sort();
    apps.pop().ok_or_else(|| "no encuentro Ableton Live 12 en Aplicaciones: de ahí salen las piezas del Drum Rack".into())
}

pub fn core_library(app: &Path) -> PathBuf {
    app.join("Contents/App-Resources/Core Library")
}

/// La User Library de las preferencias del Live más nuevo; si no, la de siempre.
pub fn user_library() -> PathBuf {
    if let Some(p) = std::env::var_os("AUTO_SAMPLE_USER_LIBRARY") {
        return p.into();
    }
    let mut dirs: Vec<PathBuf> = entries(&home().join("Library/Preferences/Ableton")).into_iter().filter(|p| file_name(p).starts_with("Live ")).collect();
    dirs.sort_by_key(|p| numbers(&file_name(p)));
    for dir in dirs.iter().rev() {
        let Some(root) = std::fs::read_to_string(dir.join("Library.cfg")).ok().and_then(|s| xml::parse(&s).ok()) else { continue };
        let Some(project) = root.find("UserLibrary").and_then(|u| u.at("LibraryProject")) else { continue };
        if let (Some(path), Some(name)) = (project.val("ProjectPath"), project.val("ProjectName"))
            && !path.is_empty()
        {
            let lib = Path::new(path).join(name);
            if lib.is_dir() {
                return lib;
            }
        }
    }
    home().join("Music/Ableton/User Library")
}

/// Versión de la app («12.4»), para la caché de `check`.
pub fn version(app: &Path) -> String {
    let plist = std::fs::read_to_string(app.join("Contents/Info.plist")).unwrap_or_default();
    plist
        .split("<key>CFBundleShortVersionString</key>")
        .nth(1)
        .and_then(|s| s.split("<string>").nth(1))
        .and_then(|s| s.split("</string>").next())
        .and_then(|s| s.split_whitespace().next())
        .map_or_else(|| file_name(app), str::to_owned)
}
