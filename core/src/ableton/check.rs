//! ¿Lo cargaría Live? Dos errores que ya costaron un «archivo dañado»: listas sin `Id` y elementos donde Live no los pone.

use super::rack::ID_LISTS;
use super::xml::{Node, read_preset};
use super::{live, templates};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// (abuelo, padre, elemento).
type Context = (String, String, String);

pub fn list_ids(root: &Node) -> Vec<String> {
    let mut out = Vec::new();
    root.each(&mut |n| {
        if n.kids.is_empty() {
            return;
        }
        let ids: Vec<Option<&str>> = n.kids.iter().map(|k| k.attr("Id")).collect();
        if ID_LISTS.contains(&n.tag.as_str()) {
            if ids.iter().enumerate().any(|(i, id)| *id != Some(i.to_string().as_str())) {
                out.push(format!("<{}> tiene los Id mal", n.tag));
            }
        } else if ids.iter().any(Option::is_none) && ids.iter().any(Option::is_some) && n.kids.iter().all(|k| k.tag == n.kids[0].tag) {
            out.push(format!("<{}>: a algún <{}> le falta el Id", n.tag, n.kids[0].tag));
        }
    });
    out
}

fn contexts(root: &Node, bare_device: bool, out: &mut HashSet<Context>) {
    fn walk(n: &Node, name: &str, parent: &str, grand: &str, out: &mut HashSet<Context>) {
        let c = (grand.to_owned(), parent.to_owned(), n.tag.clone());
        if !out.contains(&c) {
            out.insert(c);
        }
        n.kids.iter().for_each(|k| walk(k, &k.tag, name, parent, out));
    }
    // un dispositivo suelto (.adv) cuenta como si estuviera en el hueco de un rack
    walk(root, if bare_device { "Device" } else { &root.tag }, "", "", out);
}

fn presets(dir: &Path, out: &mut Vec<PathBuf>) {
    for p in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
        if p.is_dir() {
            presets(&p, out);
        } else if p.extension().is_some_and(|e| e == "adg") {
            out.push(p);
        }
    }
}

/// Dónde escribe Live cada elemento, según todos sus racks de fábrica. Se guarda por versión en `~/Library/Caches`.
fn live_contexts(app: &Path) -> &'static HashSet<Context> {
    static KNOWN: OnceLock<HashSet<Context>> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let cache = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(format!("Library/Caches/auto_sample/contexts-{}.json", live::version(app))));
        if let Some(known) = cache.as_ref().and_then(|c| std::fs::read(c).ok()).and_then(|b| serde_json::from_slice(&b).ok()) {
            return known;
        }
        let lib = live::core_library(app);
        let mut files = Vec::new();
        presets(&lib.join("Racks"), &mut files);
        files.extend(templates::SOURCES.iter().map(|s| lib.join(s)));
        let mut known = HashSet::new();
        for f in files {
            if let Ok(root) = read_preset(&f) {
                contexts(&root, f.extension().is_some_and(|e| e == "adv"), &mut known);
            }
        }
        if let Some(c) = cache
            && let Some(dir) = c.parent()
        {
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(&c, serde_json::to_vec(&known).unwrap_or_default());
        }
        known
    })
}

pub fn misplaced(root: &Node, app: &Path) -> Vec<String> {
    let known = live_contexts(app);
    let mut mine = HashSet::new();
    contexts(root, false, &mut mine);
    let mut bad: Vec<&Context> = mine.iter().filter(|c| c.1 != "Device" && !known.contains(*c)).collect();
    bad.sort();
    bad.iter().map(|(g, p, t)| format!("<{t}> dentro de <{g}>/<{p}>: Live nunca lo escribe ahí")).collect()
}
