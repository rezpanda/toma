#!/usr/bin/env python3
from pathlib import Path
import subprocess, shlex, re, argparse, numpy as np, soundfile as sf, os, shutil
from collections import defaultdict

REP_EXCLUDE = re.compile(r"(ROOM|OVERHEAD)", re.I)

def sh(cmd: str) -> str:
    return subprocess.check_output(shlex.split(cmd), text=True)

def get_onsets(wav: Path, thr: float, min_gap_ms: float, auto: bool = False, auto_thr: float = 0.1):
    raw  = sh(f"aubiocut -i {shlex.quote(str(wav))} -O specflux -t {thr}")
    raw_times = [float(t) for t in raw.splitlines()]
    mg = min_gap_ms / 1000
    clean, last = [], -mg*2
    for t in raw_times:
        if t - last >= mg:
            clean.append(t)
            last = t
    
    if auto and clean:
        data, sr = sf.read(wav, dtype="float32")
        peaks = []
        for t in clean:
            start = int(t * sr)
            end   = int((t + 0.05) * sr) # 50ms window
            chunk = np.abs(data[start:end])
            peaks.append(chunk.max() if len(chunk) > 0 else 0)
        
        max_p = max(peaks)
        # Use provided ratio of max as heuristic for true hits
        cutoff = max_p * auto_thr
        final = [t for t, p in zip(clean, peaks) if p >= cutoff]
        print(f"   [Auto] {len(clean)} candidates -> {len(final)} hits (cutoff {cutoff:.4f} @ {auto_thr*100}%)")
        return final
    return clean

def smart_trim(data, sr, sil_db=-40, fade_ms=5.0):
    # Convert data to mono amplitude for analysis
    if data.ndim > 1:
        amp = np.mean(np.abs(data), axis=1)
    else:
        amp = np.abs(data)
    
    peak_idx = np.argmax(amp)
    peak = amp[peak_idx]
    
    if peak == 0:
        return data

    # Threshold: db to linear
    thresh = peak * (10 ** (sil_db / 20))
    
    # Scan forward from peak + X ms (to avoid cutting attack)
    # Let's verify silence: MUST be below threshold for at least 'min_dur' samples?
    # Or just "first point below"? 
    # User says: "there is a silence always...".
    # Let's search for the first block of silence (e.g. 5ms)
    
    min_sil_samples = int(0.005 * sr) 
    # Only look after peak
    input_len = len(amp)
    
    cut_idx = input_len # Default: keep all
    
    # Simple state machine: find a run of samples < thresh
    # Optimization: work with windows? Or just iterate?
    # Numpy vectorized search is faster:
    # boolean mask
    is_silence = amp[peak_idx:] < thresh
    
    # Find indices where silence starts
    # We want a continuous run.
    # Convolve can find runs. 
    # Or simply:
    # Smooth envelope first?
    # Let's do a simple window max check (less noise sensitive)
    # Window size 10ms
    win_size = int(0.01 * sr)
    if win_size < 1: win_size = 1
    
    # Moving max using heuristic loop for speed (or stride tricks)
    # We just step by window/2
    found = False
    for i in range(peak_idx, input_len, win_size // 2):
        chunk = amp[i : i + win_size]
        if len(chunk) == 0: break
        if np.max(chunk) < thresh:
            # Silence found at i
            cut_idx = i
            found = True
            break
            
    if not found:
        return data
        
    # Apply fade out at cut_idx
    fade_len = int(fade_ms * 0.001 * sr)
    if cut_idx < fade_len:
        cut_idx = fade_len # Ensure decent length if possible? 
        # Actually if silence is immediate, we might cut attack. 
        # Check: peak_idx vs cut_idx.
        # If cut_idx is too close to peak, maybe don't cut?
        # Assuming peak is transient, silence should be later.
        pass

    if cut_idx > input_len: cut_idx = input_len

    # Slicing
    out_data = data[:cut_idx]
    
    # Fade out
    if fade_len > 0 and len(out_data) > fade_len:
        # Linear fade out
        fade_curve = np.linspace(1.0, 0.0, fade_len)
        if out_data.ndim > 1:
            fade_curve = fade_curve[:, np.newaxis]
            
        out_data[-fade_len:] *= fade_curve
        
    return out_data

def slice_all(tracks, cuts, hits_root, trim_silence=False, sil_db=-40):
    for t in tracks:
        out_dir = hits_root / t.stem
        out_dir.mkdir(parents=True, exist_ok=True)
        
        # Open source file once
        with sf.SoundFile(t) as f:
            sr = f.samplerate
            channels = f.channels
            
            for i, (s0, s1) in enumerate(cuts, 1):
                # Convert seconds to frames
                f0 = int(s0 * sr)
                f1 = int(s1 * sr)
                
                # Check bounds
                if f0 >= f.frames: break
                if f1 > f.frames: f1 = f.frames
                if f1 <= f0: continue
                
                # Seek and read
                f.seek(f0)
                # Read frames
                chunk = f.read(f1 - f0)
                
                if trim_silence:
                    chunk = smart_trim(chunk, sr, sil_db=sil_db)
                
                # Write
                out_path = out_dir / f"{i:04d}.wav"
                sf.write(out_path, chunk, sr)

def peaks(files):
    return {f: abs(sf.read(f, dtype="float32")[0]).max() for f in files}

def reorder_with_table(folder: Path, order_table, velocities):
    files = sorted(folder.glob("*.wav"))  # chronological
    ordered = [files[i] for i in order_table]
    tmp = folder.parent / (folder.name + "_tmp")
    tmp.mkdir(exist_ok=True)
    for src, vel in zip(ordered, velocities):
        tgt = tmp / f"{vel:03d}_{src.name}"
        shutil.move(src, tgt)
    shutil.rmtree(folder)
    tmp.rename(folder)

def normalize_group(folders):
    all_files = []
    for d in folders:
        if d.exists():
            all_files.extend(d.glob("**/*.wav"))
    
    if not all_files:
        return

    # Find global max
    max_peak = 0.0
    for f in all_files:
        d, _ = sf.read(f, dtype="float32")
        if len(d) > 0:
            current_max = np.max(np.abs(d))
            if current_max > max_peak:
                max_peak = current_max
            
    if max_peak <= 0:
        return
        
    target = 1.0 # 0dB
    gain = target / max_peak
    
    print(f"   [Norm] Global Peak: {max_peak:.4f} -> Gain: {gain:.4f}")
    
    if abs(gain - 1.0) < 0.0001:
        return

    # Apply gain
    for f in all_files:
        # Read entire file
        data, sr = sf.read(f, dtype="float32")
        data *= gain
        # Write back (clipping protection? wav is float32 usually in sf read, but saving as? sf.write determines format. 
        # If original was 16bit, we might want to keep it? 
        # sf.write defaults to float32 if data is float. 
        # But 'aubiocut' implies working with standard wavs. 
        # Let's enforce subtype='PCM_16' if we want widely compatible samples?
        # User didn't specify. safely saving as float32 or default is fine for modern DAWs.
        # But let's stick to default sf.write behavior (usually float32 or PCM based on extension? No, based on data type usually).
        sf.write(f, data, sr)

def main():
    pa = argparse.ArgumentParser()
    pa.add_argument("folder", help="Carpeta con WAVs originales")
    pa.add_argument("--cls", help="Token de clase opcional (KICK, TOMLOW, ...). Si no se da, procesa todos los grupos detectados.")
    pa.add_argument("--thr", type=float, default=0.6, help="aubio threshold 0‑1")
    pa.add_argument("--min_gap", type=float, default=40.0, help="ms min entre golpes")
    
    # Defaults ON
    pa.add_argument("--no-auto", action="store_true", help="Desactivar filtrado automático por pico (Auto ON por defecto)")
    pa.add_argument("--auto_thr", type=float, default=0.1, help="Ratio de corte sobre el pico máximo (def 0.1)")
    
    pa.add_argument("--no-trim", action="store_true", help="Desactivar recorte inteligente de cola/silencio (Trim ON por defecto)")
    pa.add_argument("--sil_db", type=float, default=-40.0, help="Umbral Db para silencio (def -40.0)")
    
    pa.add_argument("--out", default="samples", help="Directorio de salida relativo o absoluto")
    args = pa.parse_args()
    
    # Logic inversion for defaults
    use_auto = not args.no_auto
    use_trim = not args.no_trim

    src  = Path(args.folder)
    all_wavs = list(src.glob("*.wav"))
    
    if not all_wavs:
        print(f"[!] No wav files found in {src}")
        return

    # Group by first word
    groups = defaultdict(list)
    for w in all_wavs:
        pref = w.name.split(' ')[0].split('_')[0].split('.')[0].upper()
        groups[pref].append(w)

    # Filter by --cls if provided
    if args.cls:
        pref = args.cls.upper()
        if pref not in groups:
            print(f"[!] No files found for group {pref}")
            return
        groups = {pref: groups[pref]}

    print(f"--- Processing {len(groups)} groups ---")

    for pref, tracks in sorted(groups.items()):
        print(f"\n>> Group: {pref} ({len(tracks)} files)")
        
        rep = next((w for w in tracks if not REP_EXCLUDE.search(w.stem)), None)
        if not rep:
            # Fallback to first file if no close-mic heuristic matches
            rep = sorted(tracks)[0]
            print(f"   [!] No explicit close-mic found (ROOM/OH). Using {rep.name} as reference.")

        try:
            onsets = get_onsets(rep, args.thr, args.min_gap, auto=use_auto, auto_thr=args.auto_thr)
        except Exception as e:
            print(f"   [!] Error processing {rep.name}: {e}")
            continue

        if len(onsets) < 2:
            print(f"   [!] {rep.name}: menos de 2 onsets – saltando grupo")
            continue
            
        cuts = list(zip(onsets, onsets[1:] + [onsets[-1] + 10]))

        if os.path.isabs(args.out):
            hits = Path(args.out)
        else:
            # User wants output PARALLEL to source folder (sibling)
            # If input is ".../pre_samples" and out is "samples" -> ".../samples"
            hits = src.parent / args.out

        hits.mkdir(parents=True, exist_ok=True)
        slice_all(tracks, cuts, hits, trim_silence=use_trim, sil_db=args.sil_db)

        rep_dir = hits / rep.stem
        rep_files = sorted(rep_dir.glob("*.wav"))
        rep_peaks = peaks(rep_files)

        # Orden por pico
        order = sorted(range(len(rep_files)), key=lambda i: rep_peaks[rep_files[i]])
        velocities = [round(i * 127 / (len(order)-1 or 1)) for i in range(len(order))]

        final_folders = []
        for t in tracks:
            folder = hits / t.stem
            reorder_with_table(folder, order, velocities)
            final_folders.append(folder)
        
        normalize_group(final_folders)
        print(f"   ✔ {pref}: {len(cuts)} slices → {hits}")

    print("\n--- All Done! ---")

if __name__ == "__main__":
    main()
