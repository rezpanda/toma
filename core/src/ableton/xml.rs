//! El XML de Ableton: un árbol pequeño, y lo que hace falta para tocarlo.
//!
//! Lo que se sabe de los presets que guarda Live 12.4:
//! - Un parámetro es un elemento con un hijo `<Manual Value=…>`.
//! - Conectarlo a la macro N del rack *más cercano* = un `<KeyMidi>` (canal 16, controlador N) justo antes de `<Manual>` y
//!   el recorrido en `<MidiControllerRange>`, en unidades del parámetro.
//! - Los miembros de ciertas listas llevan `Id="0"…"n-1"`; si falta uno, Live dice que el archivo está dañado.

use crate::Result;
use std::io::{Read, Write};
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub text: String,
    pub kids: Vec<Node>,
}

/// Un valor como lo escribe Live.
pub trait Value {
    fn write(&self) -> String;
}
impl Value for bool {
    fn write(&self) -> String {
        self.to_string()
    }
}
impl Value for &str {
    fn write(&self) -> String {
        self.to_string()
    }
}
impl Value for String {
    fn write(&self) -> String {
        self.clone()
    }
}
impl Value for i64 {
    fn write(&self) -> String {
        self.to_string()
    }
}
impl Value for f64 {
    /// Sin notación científica ni ceros de más.
    fn write(&self) -> String {
        let s = format!("{self:.10}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        if s == "-0" { "0".into() } else { s.into() }
    }
}

impl Node {
    pub fn new(tag: &str) -> Node {
        Node { tag: tag.into(), ..Default::default() }
    }
    pub fn value(tag: &str, v: impl Value) -> Node {
        Node { tag: tag.into(), attrs: vec![("Value".into(), v.write())], ..Default::default() }
    }
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
    pub fn set(&mut self, name: &str, v: impl Value) {
        let v = v.write();
        match self.attrs.iter_mut().find(|(k, _)| k == name) {
            Some((_, old)) => *old = v,
            None => self.attrs.push((name.into(), v)),
        }
    }

    /// Descendiente por ruta, «A/B/C» (el primero de cada nombre).
    pub fn at(&self, path: &str) -> Option<&Node> {
        path.split('/').try_fold(self, |n, tag| n.kids.iter().find(|k| k.tag == tag))
    }
    pub fn at_mut(&mut self, path: &str) -> Option<&mut Node> {
        path.split('/').try_fold(self, |n, tag| n.kids.iter_mut().find(|k| k.tag == tag))
    }
    pub fn child(&mut self, path: &str) -> Result<&mut Node> {
        let tag = self.tag.clone();
        self.at_mut(path).ok_or_else(|| format!("<{tag}> no tiene «{path}»: ¿ha cambiado Live el formato?"))
    }
    /// El primer descendiente con ese nombre, a cualquier profundidad.
    pub fn find(&self, tag: &str) -> Option<&Node> {
        self.kids.iter().find_map(|k| if k.tag == tag { Some(k) } else { k.find(tag) })
    }
    pub fn find_mut(&mut self, tag: &str) -> Option<&mut Node> {
        for k in &mut self.kids {
            if k.tag == tag {
                return Some(k);
            }
            if let Some(n) = k.find_mut(tag) {
                return Some(n);
            }
        }
        None
    }
    pub fn each(&self, f: &mut impl FnMut(&Node)) {
        f(self);
        self.kids.iter().for_each(|k| k.each(f));
    }
    pub fn each_mut(&mut self, f: &mut impl FnMut(&mut Node)) {
        f(self);
        self.kids.iter_mut().for_each(|k| k.each_mut(f));
    }

    pub fn set_value(&mut self, path: &str, v: impl Value) -> Result<()> {
        self.child(path)?.set("Value", v);
        Ok(())
    }
    /// Como `set_value`, pero si el elemento no está, nada.
    pub fn set_if(&mut self, path: &str, v: impl Value) {
        if let Some(n) = self.at_mut(path) {
            n.set("Value", v);
        }
    }
    pub fn set_manual(&mut self, path: &str, v: impl Value) -> Result<()> {
        self.child(path)?.set_value("Manual", v)
    }
    pub fn val(&self, path: &str) -> Option<&str> {
        self.at(path).and_then(|n| n.attr("Value"))
    }

    /// Conecta el parámetro `path` a la macro `macro_` con recorrido `[lo, hi]`.
    pub fn map_to_macro(&mut self, path: &str, macro_: usize, lo: f64, hi: f64, value: f64) -> Result<()> {
        let param = self.child(path)?;
        param.kids.retain(|k| k.tag != "KeyMidi");
        let at = param.kids.iter().position(|k| k.tag == "Manual").ok_or_else(|| format!("«{path}» no es un parámetro"))?;
        let mut km = Node::new("KeyMidi");
        for (tag, v) in [
            ("PersistentKeyString", String::new()),
            ("IsNote", "false".into()),
            ("Channel", "16".into()),
            ("NoteOrController", macro_.to_string()),
            ("LowerRangeNote", "-1".into()),
            ("UpperRangeNote", "-1".into()),
            ("ControllerMapMode", "0".into()),
        ] {
            km.kids.push(Node::value(tag, v));
        }
        param.kids.insert(at, km);
        if param.at("MidiControllerRange").is_none() {
            let mut range = Node::new("MidiControllerRange");
            range.kids = vec![Node::value("Min", 0i64), Node::value("Max", 0i64)];
            param.kids.insert(at + 2, range);
        }
        param.set_value("MidiControllerRange/Min", lo)?;
        param.set_value("MidiControllerRange/Max", hi)?;
        param.set_value("Manual", value)
    }

    /// Quita todas las conexiones MIDI y de macros.
    pub fn strip_mappings(&mut self) {
        self.each_mut(&mut |n| n.kids.retain(|k| k.tag != "KeyMidi"));
    }
}

// --- Leer y escribir -----------------------------------------------------------------------------------------------------

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.into();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';') else { break };
        let code = &rest[1..end];
        let c = match code {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => code
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| code.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match c {
            Some(c) => out.push(c),
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

fn escape(s: &str, attr: bool, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attr => out.push_str("&quot;"),
            '\n' if attr => out.push_str("&#10;"),
            '\r' if attr => out.push_str("&#13;"),
            '\t' if attr => out.push_str("&#09;"),
            c => out.push(c),
        }
    }
}

/// Lo justo para los archivos que escribe Live: elementos, atributos, texto, comentarios y la declaración.
pub fn parse(s: &str) -> Result<Node> {
    let bad = |i: usize| format!("XML que no entiendo en el byte {i}");
    let mut stack: Vec<Node> = vec![Node::default()];
    let mut i = 0;
    while let Some(k) = s[i..].find('<') {
        let text = s[i..i + k].trim();
        if !text.is_empty() {
            stack.last_mut().ok_or_else(|| bad(i))?.text.push_str(&unescape(text));
        }
        i += k;
        let rest = &s[i..];
        if rest.starts_with("<?") || rest.starts_with("<!") {
            let close = if rest.starts_with("<!--") { "-->" } else { ">" };
            i += rest.find(close).ok_or_else(|| bad(i))? + close.len();
            continue;
        }
        if let Some(r) = rest.strip_prefix("</") {
            i += 3 + r.find('>').ok_or_else(|| bad(i))?;
            let n = stack.pop().ok_or_else(|| bad(i))?;
            stack.last_mut().ok_or_else(|| bad(i))?.kids.push(n);
            continue;
        }
        let b = s.as_bytes();
        let mut j = i + 1;
        let name_end = |mut j: usize| {
            while j < b.len() && !b[j].is_ascii_whitespace() && !matches!(b[j], b'>' | b'/' | b'=') {
                j += 1;
            }
            j
        };
        let e = name_end(j);
        let mut n = Node::new(&s[j..e]);
        j = e;
        loop {
            while j < b.len() && b[j].is_ascii_whitespace() {
                j += 1;
            }
            match b.get(j) {
                Some(b'>') => {
                    i = j + 1;
                    stack.push(n);
                    break;
                }
                Some(b'/') => {
                    i = j + 2;
                    stack.last_mut().ok_or_else(|| bad(j))?.kids.push(n);
                    break;
                }
                Some(_) => {
                    let e = name_end(j);
                    let q = *b.get(e + 1).ok_or_else(|| bad(j))?;
                    if b[e] != b'=' || !matches!(q, b'"' | b'\'') {
                        return Err(bad(j));
                    }
                    let v0 = e + 2;
                    let v1 = v0 + s[v0..].find(q as char).ok_or_else(|| bad(j))?;
                    n.attrs.push((s[j..e].into(), unescape(&s[v0..v1])));
                    j = v1 + 1;
                }
                None => return Err(bad(j)),
            }
        }
    }
    match (stack.len(), stack.pop().and_then(|mut r| r.kids.pop())) {
        (1, Some(n)) => Ok(n),
        _ => Err("XML a medias".into()),
    }
}

fn write_node(n: &Node, depth: usize, out: &mut String) {
    out.extend(std::iter::repeat_n('\t', depth));
    out.push('<');
    out.push_str(&n.tag);
    for (k, v) in &n.attrs {
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        escape(v, true, out);
        out.push('"');
    }
    if n.kids.is_empty() && n.text.is_empty() {
        out.push_str(" />\n");
        return;
    }
    out.push('>');
    escape(&n.text, false, out);
    if !n.kids.is_empty() {
        out.push('\n');
        n.kids.iter().for_each(|k| write_node(k, depth + 1, out));
        out.extend(std::iter::repeat_n('\t', depth));
    }
    out.push_str("</");
    out.push_str(&n.tag);
    out.push_str(">\n");
}

/// Un preset (.adg, .adv): XML con gzip.
pub fn read_preset(path: &Path) -> Result<Node> {
    let fail = |e: std::io::Error| format!("no puedo leer {}: {e}", path.display());
    let mut s = String::new();
    flate2::read::MultiGzDecoder::new(std::fs::File::open(path).map_err(fail)?).read_to_string(&mut s).map_err(fail)?;
    parse(&s)
}

pub fn write_preset(root: &Node, path: &Path) -> Result<()> {
    let fail = |e: std::io::Error| format!("no puedo escribir {}: {e}", path.display());
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    write_node(root, 0, &mut s);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(path).map_err(fail)?, flate2::Compression::default());
    gz.write_all(s.as_bytes()).map_err(fail)?;
    gz.finish().map_err(fail)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let s = "<?xml version=\"1.0\"?>\n<A x=\"1 &amp; &quot;2&quot;&#10;\"><B Value=\"-0.5\" /><!-- nada --><C>hola &lt;</C></A>";
        let n = parse(s).unwrap();
        assert_eq!(n.attr("x"), Some("1 & \"2\"\n"));
        assert_eq!((n.val("B"), n.at("C").unwrap().text.as_str()), (Some("-0.5"), "hola <"));
        let mut out = String::new();
        write_node(&n, 0, &mut out);
        assert_eq!(parse(&out).unwrap(), n);
        assert_eq!([1.0.write(), (-12.5).write(), 1e-7.write(), 0.0.write()], ["1", "-12.5", "0.0000001", "0"]);
        assert!(parse("<A><B></A>").is_err());
    }
}
