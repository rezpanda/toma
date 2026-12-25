//! Leer pistas (WAV, AIFF, FLAC) y escribir los samples.

use crate::Result;
use std::fs::File;
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_PCM_F32BE, CODEC_TYPE_PCM_F32LE, CODEC_TYPE_PCM_F64BE, CODEC_TYPE_PCM_F64LE, DecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const EXTENSIONS: [&str; 4] = ["wav", "aif", "aiff", "flac"];

/// Profundidad con la que se guarda una pista (y sus samples).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    Int16,
    Int24,
    Int32,
    Float32,
}

impl Depth {
    pub fn label(self) -> &'static str {
        match self {
            Depth::Int16 => "16 bits",
            Depth::Int24 => "24 bits",
            Depth::Int32 => "32 bits",
            Depth::Float32 => "32 bits flotante",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Info {
    pub sample_rate: u32,
    pub frames: usize,
    pub channels: usize,
    pub depth: Depth,
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn open(path: &Path) -> Result<Box<dyn FormatReader>> {
    let file = File::open(path).map_err(|e| format!("no puedo abrir {}: {e}", file_name(path)))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(&ext.to_lowercase());
    }
    symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map(|p| p.format)
        .map_err(|_| format!("{} no es un WAV, AIFF o FLAC que sepa leer", file_name(path)))
}

fn info_of(path: &Path, reader: &dyn FormatReader) -> Result<Info> {
    let bad = || format!("{}: la cabecera está incompleta", file_name(path));
    let p = &reader.default_track().ok_or_else(bad)?.codec_params;
    let float = [CODEC_TYPE_PCM_F32LE, CODEC_TYPE_PCM_F32BE, CODEC_TYPE_PCM_F64LE, CODEC_TYPE_PCM_F64BE].contains(&p.codec);
    let depth = match (float, p.bits_per_sample.unwrap_or(24)) {
        (true, _) => Depth::Float32,
        (_, 16) => Depth::Int16,
        (_, 32) => Depth::Int32,
        _ => Depth::Int24,
    };
    Ok(Info {
        sample_rate: p.sample_rate.ok_or_else(bad)?,
        frames: p.n_frames.ok_or_else(bad)? as usize,
        channels: p.channels.ok_or_else(bad)?.count(),
        depth,
    })
}

/// Lo que dice la cabecera, sin leer el audio.
pub fn probe(path: &Path) -> Result<Info> {
    let reader = open(path)?;
    info_of(path, reader.as_ref())
}

/// El archivo entero (o sus primeros `frames`), un vector por canal.
pub fn read(path: &Path, frames: usize) -> Result<Vec<Vec<f32>>> {
    let mut reader = open(path)?;
    let info = info_of(path, reader.as_ref())?;
    let (id, params) = {
        let t = reader.default_track().ok_or("pista vacía")?;
        (t.id, t.codec_params.clone())
    };
    let fail = |e: SymError| format!("{}: {e}", file_name(path));
    let mut decoder = symphonia::default::get_codecs().make(&params, &DecoderOptions::default()).map_err(fail)?;
    let n = info.frames.min(frames);
    let mut out = vec![Vec::with_capacity(n); info.channels];
    let mut buf: Option<SampleBuffer<f32>> = None;
    while out[0].len() < n {
        let packet = match reader.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(fail(e)),
        };
        if packet.track_id() != id {
            continue;
        }
        let decoded = decoder.decode(&packet).map_err(fail)?;
        let cap = decoded.capacity() as u64;
        let spec = *decoded.spec();
        let b = match &mut buf {
            Some(b) if b.capacity() >= cap as usize * info.channels => b,
            _ => buf.insert(SampleBuffer::new(cap, spec)),
        };
        b.copy_planar_ref(decoded);
        let s = b.samples();
        let got = s.len() / info.channels;
        let take = got.min(n - out[0].len());
        for (c, o) in out.iter_mut().enumerate() {
            o.extend_from_slice(&s[c * got..c * got + take]);
        }
    }
    // un archivo cortado mide menos de lo que dice su cabecera: lo que falta es silencio
    for o in &mut out {
        o.resize(n, 0.0);
    }
    Ok(out)
}

/// Canales a menos de esto (respecto al pico del archivo) son el mismo: mono duplicado.
pub const DUAL_MONO_DB: f32 = -80.0;

/// Un estéreo con L = R de principio a fin. Un solo pasaje distinto basta para que siga siendo estéreo.
pub fn is_dual_mono(ch: &[Vec<f32>]) -> bool {
    let [l, r] = ch else { return false };
    let (mut peak, mut diff) = (0.0f32, 0.0f32);
    for (a, b) in l.iter().zip(r) {
        peak = peak.max(a.abs()).max(b.abs());
        diff = diff.max((a - b).abs());
    }
    peak > 0.0 && diff <= peak * crate::db_to_gain(DUAL_MONO_DB)
}

/// Escribe un WAV (canales por separado) con la profundidad pedida.
pub fn write_wav(path: &Path, ch: &[&[f32]], sample_rate: u32, depth: Depth) -> Result<()> {
    let (bits, sample_format) = match depth {
        Depth::Int16 => (16, hound::SampleFormat::Int),
        Depth::Int24 => (24, hound::SampleFormat::Int),
        Depth::Int32 => (32, hound::SampleFormat::Int),
        Depth::Float32 => (32, hound::SampleFormat::Float),
    };
    let spec = hound::WavSpec { channels: ch.len() as u16, sample_rate, bits_per_sample: bits, sample_format };
    let fail = |e: hound::Error| format!("no puedo escribir {}: {e}", path.display());
    let mut w = hound::WavWriter::create(path, spec).map_err(fail)?;
    let full = ((1i64 << (bits - 1)) - 1) as f64;
    for i in 0..ch[0].len() {
        for c in ch {
            match sample_format {
                hound::SampleFormat::Float => w.write_sample(c[i]),
                hound::SampleFormat::Int => w.write_sample((c[i] as f64 * full).round_ties_even().clamp(-full - 1.0, full) as i32),
            }
            .map_err(fail)?;
        }
    }
    w.finalize().map_err(fail)
}
