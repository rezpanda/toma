//! Qué es cada archivo de la carpeta (mayúsculas o no; palabras separadas por espacio, `_` o `-`):
//!
//! - `KICK IN.wav`, `CABRA.wav` → micros cercanos. La primera palabra es la *pieza* (el pad); el resto, el micro
//!   (`CLOSE` si no hay).
//! - `ROOM.wav`, `OVERHEAD.wav`, `OH L.wav` → micros *compartidos*: oyen todas las piezas y se cortan para todas.
//! - `KICK ROOM.wav` → un room o un overhead solo de esa pieza (pistas separadas a mano).
//! - `TOM 1.wav`, `TOM LOW.wav`, `FLOOR TOM.wav` → el nombre de la pieza son las dos palabras (`TOM1`, `TOMLOW`, `FLOORTOM`).
//! - `01 KICK.wav`, `YUANYO_KICK.wav` → el número de delante y lo que llevan delante todos los archivos no cuentan.

use crate::audio::{self, Info};
use crate::{Result, notes};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const OVERHEAD_WORDS: [&str; 7] = ["OH", "OHS", "OVERHEAD", "OVERHEADS", "OVER", "CYM", "CYMBALS"];
const ROOM_WORDS: [&str; 9] = ["ROOM", "ROOMS", "AMB", "AMBIENT", "AMBIENCE", "AMBIENTE", "FAR", "HALL", "SALA"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    Close,
    Overhead,
    Room,
}

impl Role {
    pub fn id(self) -> &'static str {
        match self {
            Role::Close => "close",
            Role::Overhead => "overhead",
            Role::Room => "room",
        }
    }
}

fn words(text: &str) -> Vec<String> {
    text.to_uppercase().split(|c: char| c.is_whitespace() || c == '_' || c == '-').filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

fn mic_role(words: &[String]) -> Role {
    let any = |set: &[&str]| words.iter().any(|w| set.contains(&w.as_str()));
    if any(&OVERHEAD_WORDS) {
        Role::Overhead
    } else if any(&ROOM_WORDS) {
        Role::Room
    } else {
        Role::Close
    }
}

/// Pieza (`None`: compartido), micro y papel.
pub type Name = (Option<String>, String, Role);

/// Piezas que, con un número detrás, son otra pieza y no otro micro.
const NUMBERED: [&str; 3] = ["TOM", "RACKTOM", "FLOORTOM"];

fn is_shared(word: &str) -> bool {
    OVERHEAD_WORDS.contains(&word) || ROOM_WORDS.contains(&word)
}

fn is_number(word: &str) -> bool {
    !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit())
}

/// El nombre de la pieza y cuántas palabras ocupa.
fn piece(w: &[String]) -> (String, usize) {
    let (mut name, mut used) = (w[0].clone(), 1);
    if let Some(second) = w.get(1) {
        let both = format!("{name}{second}");
        // «RIDE BELL» puede ser un micro del ride, y «SNARE 2», el segundo de la caja
        if !is_number(second) && name != "RIDE" && notes::known(&both) {
            (name, used) = (both, 2);
        }
    }
    if let Some(n) = w.get(used).filter(|n| is_number(n) && NUMBERED.contains(&name.as_str())) {
        let n = n.trim_start_matches('0');
        name.push_str(if n.is_empty() { "0" } else { n });
        used += 1;
    }
    (name, used)
}

fn name(w: &[String], used: usize, piece: String) -> Name {
    if is_shared(&w[0]) {
        return (None, w.join(" "), mic_role(w));
    }
    let mic = if w.len() > used { w[used..].join(" ") } else { "CLOSE".into() };
    (Some(piece), mic, mic_role(&w[used..]))
}

/// Si empieza por una pieza de nombre conocido.
fn starts_known(w: &[String]) -> bool {
    let p = piece(w).0;
    notes::known(&p) || NUMBERED.iter().any(|n| p.strip_prefix(n).is_some_and(is_number))
}

/// Quita los números de delante («01 KICK», «1. KICK»). Un número solo se queda.
fn drop_numbers(all: &mut [Vec<String>]) -> bool {
    let mut any = false;
    for w in all {
        while w.len() > 1 && is_number(w[0].trim_end_matches(['.', ')'])) {
            w.remove(0);
            any = true;
        }
    }
    any
}

/// Quita lo que llevan delante todos los archivos (el proyecto, la fecha), si detrás aparece alguna pieza conocida.
fn drop_prefix(all: &mut Vec<Vec<String>>) {
    let mut w = all.clone();
    loop {
        let common = w.len() > 1 && w.iter().all(|x| x.len() > 1 && x[0] == w[0][0] && !starts_known(x) && !is_shared(&x[0]));
        if common {
            w.iter_mut().for_each(|x| {
                x.remove(0);
            });
        }
        if !drop_numbers(&mut w) && !common {
            break;
        }
    }
    if w.iter().any(|x| starts_known(x)) {
        *all = w;
    }
}

/// Qué es cada archivo, por su nombre sin extensión. Se miran todos juntos: lo que se repite delante no es la pieza.
pub fn classify(stems: &[String]) -> Vec<Option<Name>> {
    let raw: Vec<Vec<String>> = stems.iter().map(|s| words(s)).collect();
    let mut all: Vec<Vec<String>> = raw.iter().filter(|w| !w.is_empty()).cloned().collect();
    drop_numbers(&mut all);
    drop_prefix(&mut all);
    let mut names: Vec<Name> = all
        .iter()
        .map(|w| {
            let (p, used) = piece(w);
            name(w, used, p)
        })
        .collect();
    let mut seen = std::collections::BTreeSet::new();
    if !names.iter().all(|n| seen.insert((&n.0, &n.1))) {
        // dos archivos han quedado iguales: lo que se ha quitado los distinguía
        names = raw.iter().filter(|w| !w.is_empty()).map(|w| name(w, 1, w[0].clone())).collect();
    }
    let mut names = names.into_iter();
    raw.iter().map(|w| if w.is_empty() { None } else { names.next() }).collect()
}

#[derive(Clone, Debug)]
pub struct Track {
    pub path: PathBuf,
    pub piece: Option<String>,
    /// Nombre del micro, p. ej. «IN», «CLOSE», «ROOM».
    pub mic: String,
    pub role: Role,
    pub info: Info,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub folder: PathBuf,
    pub tracks: Vec<Track>,
    pub sample_rate: u32,
    /// Lo que se puede usar: el archivo más corto.
    pub frames: usize,
    pub warnings: Vec<String>,
}

impl Session {
    /// Nombre y largo de cada archivo: si coinciden, es la misma toma, esté en la carpeta que esté.
    pub fn files(&self) -> Vec<(String, usize)> {
        self.tracks.iter().map(|t| (t.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), t.info.frames)).collect()
    }

    pub fn pieces(&self) -> Vec<String> {
        let mut p: Vec<String> = self.tracks.iter().filter_map(|t| t.piece.clone()).collect();
        p.sort();
        p.dedup();
        p
    }

    fn sorted(&self, mut idx: Vec<usize>) -> Vec<usize> {
        idx.sort_by(|&a, &b| {
            let (a, b) = (&self.tracks[a], &self.tracks[b]);
            (a.role, &a.mic).cmp(&(b.role, &b.mic))
        });
        idx
    }

    fn own(&self, piece: &str) -> Vec<usize> {
        self.sorted((0..self.tracks.len()).filter(|&i| self.tracks[i].piece.as_deref() == Some(piece)).collect())
    }

    /// Micros compartidos por todas las piezas.
    pub fn shared(&self) -> Vec<usize> {
        self.sorted((0..self.tracks.len()).filter(|&i| self.tracks[i].piece.is_none()).collect())
    }

    /// Los que deciden cuándo ha sonado la pieza.
    pub fn close_mics(&self, piece: &str) -> Vec<usize> {
        let own = self.own(piece);
        let close: Vec<usize> = own.iter().copied().filter(|&i| self.tracks[i].role == Role::Close).collect();
        if close.is_empty() { own } else { close }
    }

    /// Todas las pistas que se cortan para la pieza: las suyas y las compartidas.
    pub fn mics_for(&self, piece: &str) -> Vec<usize> {
        let mut all = self.own(piece);
        let names: Vec<&str> = all.iter().map(|&i| self.tracks[i].mic.as_str()).collect();
        let extra: Vec<usize> = self.shared().into_iter().filter(|&i| !names.contains(&self.tracks[i].mic.as_str())).collect();
        all.extend(extra);
        self.sorted(all)
    }
}

pub fn scan(folder: &Path) -> Result<Session> {
    if !folder.is_dir() {
        return Err(format!("no encuentro la carpeta {}", folder.display()));
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .map_err(|e| format!("no puedo leer la carpeta: {e}"))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let ext = p.extension().and_then(|e| e.to_str()).map(str::to_lowercase);
            let hidden = p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
            !hidden && ext.is_some_and(|e| audio::EXTENSIONS.contains(&e.as_str()))
        })
        .collect();
    files.sort();
    if files.is_empty() {
        return Err("en esa carpeta no hay pistas WAV, AIFF o FLAC".into());
    }
    let mut tracks = Vec::new();
    let stems: Vec<String> = files.iter().map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()).collect();
    for (path, name) in files.into_iter().zip(classify(&stems)) {
        let Some((piece, mic, role)) = name else { continue };
        let info = audio::probe(&path)?;
        tracks.push(Track { path, piece, mic, role, info });
    }

    let mut rates: Vec<u32> = tracks.iter().map(|t| t.info.sample_rate).collect();
    rates.sort();
    rates.dedup();
    if rates.len() != 1 {
        return Err(format!("las pistas tienen frecuencias de muestreo distintas: {rates:?}"));
    }
    let frames = tracks.iter().map(|t| t.info.frames).min().unwrap_or(0);
    let mut warnings = Vec::new();
    if tracks.iter().any(|t| t.info.frames != frames) {
        warnings.push("Las pistas no duran lo mismo: puede que los micros no estén alineados.".into());
    }
    if tracks.iter().all(|t| t.piece.is_none()) {
        return Err("no encuentro ningún micro de pieza (por ejemplo, «KICK IN.wav»)".into());
    }
    let close: Vec<&str> = tracks.iter().filter(|t| t.role == Role::Close).filter_map(|t| t.piece.as_deref()).collect();
    if close.len() > 2 && !notes::known(close[0]) && close.iter().all(|p| *p == close[0]) {
        warnings.push(format!("Todas las pistas han ido a «{}»: pon la pieza al principio del nombre.", close[0]));
    }
    let mut seen: BTreeMap<(Option<&str>, &str), &Path> = BTreeMap::new();
    for t in &tracks {
        if let Some(other) = seen.insert((t.piece.as_deref(), &t.mic), &t.path) {
            let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            return Err(format!("dos archivos para el mismo micro: «{}» y «{}»", name(other), name(&t.path)));
        }
    }
    Ok(Session { folder: folder.to_owned(), sample_rate: rates[0], frames, warnings, tracks })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        for (stem, piece, mic, role) in [
            ("KICK IN", Some("KICK"), "IN", Role::Close),
            ("CABRA", Some("CABRA"), "CLOSE", Role::Close),
            ("CABRA XLR", Some("CABRA"), "XLR", Role::Close),
            ("kick_room", Some("KICK"), "ROOM", Role::Room),
            ("ROOM", None, "ROOM", Role::Room),
            ("OH L", None, "OH L", Role::Overhead),
            ("Overheads", None, "OVERHEADS", Role::Overhead),
            ("TOMLOW OVERHEAD", Some("TOMLOW"), "OVERHEAD", Role::Overhead),
        ] {
            assert_eq!(classify(&[stem.to_owned()]), [Some((piece.map(str::to_owned), mic.to_owned(), role))], "{stem}");
        }
    }

    /// Los mismos casos que `tests/test_session.py`.
    #[test]
    fn names_together() {
        for (stems, want) in [
            ("TOM 1|TOM 02 IN|TOM 4|FLOOR TOM|RACK TOM 1", "TOM1/CLOSE|TOM2/IN|TOM4/CLOSE|FLOORTOM/CLOSE|RACKTOM1/CLOSE"),
            ("TOM LOW|TOM HIGH|HI HAT|BASS DRUM IN", "TOMLOW/CLOSE|TOMHIGH/CLOSE|HIHAT/CLOSE|BASSDRUM/IN"),
            ("SNARE 1|SNARE 2|RIDE BELL|TOMLOW 2", "SNARE/1|SNARE/2|RIDE/BELL|TOMLOW/2"),
            ("01 KICK IN|02 KICK OUT|3. GONG|04 ROOM", "KICK/IN|KICK/OUT|GONG/CLOSE|*/ROOM"),
            ("YUANYO_KICK|YUANYO_CABRA XLR|YUANYO_OH L", "KICK/CLOSE|CABRA/XLR|*/OH L"),
            ("2024-05-01 Mi Tema 01 KICK|2024-05-01 Mi Tema 02 GONG", "KICK/CLOSE|GONG/CLOSE"),
            // sin nada conocido detrás, lo que se repite puede ser la pieza
            ("GONG IN|GONG OUT|GONG ROOM", "GONG/IN|GONG/OUT|GONG/ROOM"),
            ("KICK IN|KICK OUT", "KICK/IN|KICK/OUT"),
            ("RACK TOM 1|RACK TOM 2", "RACKTOM1/CLOSE|RACKTOM2/CLOSE"),
            // si al quitar el número dos quedan iguales, el número se queda
            ("808 KICK|909 KICK", "808/KICK|909/KICK"),
        ] {
            let stems: Vec<String> = stems.split('|').map(str::to_owned).collect();
            let got: Vec<String> = classify(&stems).into_iter().flatten().map(|(p, m, _)| format!("{}/{m}", p.unwrap_or("*".into()))).collect();
            assert_eq!(got.join("|"), want);
        }
    }
}
