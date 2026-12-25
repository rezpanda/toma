//! En qué nota MIDI cae cada pieza (General MIDI si el nombre se conoce).

use std::collections::BTreeMap;

const GM: [(u8, &[&str]); 16] = [
    (36, &["KICK", "BOMBO", "BD", "BASSDRUM", "BASS"]),
    (37, &["RIM", "SIDESTICK", "STICK", "ARO"]),
    (38, &["SNARE", "CAJA", "SD", "SN"]),
    (39, &["CLAP", "PALMAS"]),
    (40, &["SNARE2", "CAJA2", "RIMSHOT"]),
    (41, &["TOMLOW", "FLOORTOM", "FLOOR", "TOMF", "TOMBASE", "TOM3", "BASE"]),
    (42, &["HIHAT", "HH", "HAT", "CHARLES", "CHARL", "CHARLESTON"]),
    (45, &["TOM", "TOMMID", "TOM2", "TOMMEDIO", "CABRA"]), // CABRA: tom de piel de cabra
    (46, &["OPENHAT", "HHOPEN", "OHAT"]),
    (48, &["TOMHIGH", "TOMHI", "TOM1", "TOMALTO", "RACKTOM"]),
    (49, &["CRASH"]),
    (51, &["RIDE"]),
    (52, &["CHINA"]),
    (53, &["BELL", "CAMPANA", "RIDEBELL"]),
    (55, &["SPLASH"]),
    (56, &["COWBELL", "CENCERRO"]),
];

/// Si es un nombre de pieza conocido.
pub fn known(piece: &str) -> bool {
    GM.iter().any(|(_, names)| names.contains(&piece))
}

/// Nota de cada pieza: primero las elegidas a mano, luego las de nombre conocido, y las demás en la primera libre desde la 37.
/// Una nota elegida que ya está cogida se ignora.
pub fn assign(pieces: &[String], chosen: &BTreeMap<String, u8>) -> BTreeMap<String, u8> {
    let mut out: BTreeMap<String, u8> = BTreeMap::new();
    for p in pieces {
        if let Some(&n) = chosen.get(p)
            && n < 128
            && !out.values().any(|&v| v == n)
        {
            out.insert(p.clone(), n);
        }
    }
    for p in pieces {
        let known = GM.iter().find(|(_, names)| names.contains(&p.as_str())).map(|&(n, _)| n);
        if let Some(n) = known
            && !out.contains_key(p)
            && !out.values().any(|&v| v == n)
        {
            out.insert(p.clone(), n);
        }
    }
    for p in pieces {
        if !out.contains_key(p) {
            let free = (37..128).chain(0..37).find(|n| !out.values().any(|v| v == n)).unwrap_or(127);
            out.insert(p.clone(), free);
        }
    }
    out
}

/// «C1» para la 36, como la escribe Live (do central = C3).
pub fn name(note: u8) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[note as usize % 12], note as i32 / 12 - 2).replace('-', "−")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_unknown_and_chosen() {
        let p: Vec<String> = ["CABRA", "GONG", "HIHAT", "KICK", "TOMLOW"].map(String::from).into();
        let n = assign(&p, &BTreeMap::new());
        assert_eq!([n["KICK"], n["TOMLOW"], n["HIHAT"], n["CABRA"], n["GONG"]], [36, 41, 42, 45, 37]);
        let n = assign(&p, &BTreeMap::from([("CABRA".into(), 36)]));
        assert_eq!((n["CABRA"], n["KICK"]), (36, 38)); // GONG ya tiene la 37
        assert_eq!(name(36), "C1");
        assert_eq!(name(0), "C−2");
    }
}
