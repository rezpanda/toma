#!/usr/bin/env python3
import os
import sys
import gzip
import shutil
import argparse
import copy
import xml.etree.ElementTree as ET
from pathlib import Path
from collections import defaultdict

# ---------------------------------------------------------
# CONSTANTS
# ---------------------------------------------------------

# STARTING NOTE (C1)
START_NOTE = 36

# GLOBAL ID COUNTER
CURRENT_ID = 10000

def get_id():
    global CURRENT_ID
    CURRENT_ID += 1
    return str(CURRENT_ID)

# ---------------------------------------------------------
# XML HELPERS
# ---------------------------------------------------------

def load_xml(path):
    """Loads XML from a file (handles .adg gzip or .xml plain)."""
    if str(path).endswith('.adg'):
        with gzip.open(path, 'rt', encoding='utf-8') as f:
            return ET.parse(f)
    else:
        return ET.parse(path)

def set_val(node, tag, value):
    """Helper to set the 'Value' attribute of a specific child tag."""
    child = node.find(tag)
    if child is not None:
        child.set('Value', str(value))

def create_sample_part(template_part, part_id, name, abs_path, 
                      min_vel=1, max_vel=127, root_note=60):
    """Clones a MultiSamplePart and fills it with specific sample data (ABSOLUTE PATHS)."""
    part = copy.deepcopy(template_part)
    part.set('Id', part_id)
    
    set_val(part, 'Name', name)
    set_val(part, 'RootKey', root_note)
    set_val(part, 'SampleStart', 0)
    set_val(part, 'SampleEnd', 9999999) # Live will fix this
    
    # Ranges
    vel_range = part.find('VelocityRange')
    if vel_range:
        set_val(vel_range, 'Min', min_vel)
        set_val(vel_range, 'Max', max_vel)
        set_val(vel_range, 'CrossfadeMin', min_vel)
        set_val(vel_range, 'CrossfadeMax', max_vel)

    # File Reference
    sample_ref = part.find('SampleRef')
    if sample_ref:
        file_ref = sample_ref.find('FileRef')
        if file_ref:
            set_val(file_ref, 'Name', Path(abs_path).name)
            
            # Reset RelativePath to empty/default instead of structural deletion
            # Setting RelativePathType to 0 (No Relative Path)
            set_val(file_ref, 'RelativePathType', 0)
            
            # Clear RelativePath Value if it exists as an attribute
            # But DO NOT delete children nodes blindly if we aren't sure.
            # Best approach: Copy the structure but set Path to absolute.
            set_val(file_ref, 'Path', abs_path)
            
            # Reset metadata
            set_val(file_ref, 'OriginalFileSize', 0)
            set_val(file_ref, 'OriginalCrc', 0)
            set_val(file_ref, 'Type', 2) # Wav
            
            # Attempt to clear inner RelativePath content if it exists
            rel_path = file_ref.find('RelativePath')
            if rel_path is not None:
                # Just set Value to empty string if it's a simple tag
                rel_path.set('Value', '')
                # If it has children (Dirs), we might leave them or clear them. 
                # Safer to just leave them be if Type is 0.
                    
    return part

def scan_and_group_instruments(hits_root):
    """
    Scans the hits_root directory.
    Groups folders by their detected Instrument Prefix (first word).
    Returns: { "KICK": {"IN": Path(...), "OUT": Path(...)}, ... }
    """
    instruments = defaultdict(dict)
    
    # List all directories
    subdirs = sorted([d for d in hits_root.iterdir() if d.is_dir()])
    
    for d in subdirs:
        # Heuristic: First word is Instrument Name. Remainder is Layer Name.
        parts = d.name.split(' ')
        instr_name = parts[0].upper()
        
        if len(parts) > 1:
            layer_name = " ".join(parts[1:]).upper()
        else:
            layer_name = "MAIN" 
            
        instruments[instr_name][layer_name] = d.resolve() # Store Absolute Path
        
    return instruments

# ---------------------------------------------------------
# MAIN LOGIC
# ---------------------------------------------------------

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("hits_folder", help="Path to input samples folder")
    parser.add_argument("--ref", default="test/drum_yy/ref.xml", help="Path to reference XML/ADG file")
    parser.add_argument("--out", default="DrumRack", help="Output Project Name")
    args = parser.parse_args()
    
    hits_root = Path(args.hits_folder).resolve()
    output_root = hits_root.parent / args.out
    
    # 0. PREPARE OUTPUT (CLEAN)
    if output_root.exists(): shutil.rmtree(output_root)
    output_root.mkdir(parents=True)
    # NO SAMPLES FOLDER CREATION!
    
    # 1. LOAD REFERENCE TEMPLATES
    print(f"Loading reference from {args.ref}...")
    try:
        tree = load_xml(args.ref)
        root = tree.getroot()
    except Exception as e:
        print(f"Error loading reference: {e}")
        return

    # Extract Boilerplate Components
    tpl_root_device = root.find(".//DrumGroupDevice")
    tpl_instr_branch = root.find(".//InstrumentBranchPreset")
    tpl_multisampler = tpl_instr_branch.find(".//MultiSampler")
    tpl_sample_part = tpl_multisampler.find(".//MultiSamplePart")
    
    if not all([tpl_root_device, tpl_instr_branch, tpl_sample_part]):
        print("Error: Could not extract all necessary templates from reference.")
        return

    print("Templates extracted successfully.")

    # 2. SCAN INSTRUMENTS
    print(f"Scanning samples in {hits_root}...")
    instruments_map = scan_and_group_instruments(hits_root)
    print(f"Found {len(instruments_map)} instruments: {list(instruments_map.keys())}")

    # 3. GENERATE NEW STRUCTURE
    new_root = copy.deepcopy(root)
    main_drum_device = new_root.find(".//DrumGroupDevice")
    main_drum_device.set('Id', get_id())
    main_drum_device.find("LomId").set('Value', get_id())
    
    # Reset Scroll Position to show C1 (Note 36) -> approx row 9
    # But 0 is safe start.
    set_val(main_drum_device, 'PadScrollPosition', 0)
    
    # Clear existing pads (Branches)
    main_branches = new_root.find(".//BranchPresets")
    if main_branches is None:
        main_branches = new_root.find(".//GroupDevicePreset/BranchPresets")
        
    for child in list(main_branches):
        main_branches.remove(child)

    # SORT INSTRUMENTS (Alphabetical or Custom)
    sorted_instr_names = sorted(instruments_map.keys())
    
    # Ensure KICK is first (User Preference)
    if "KICK" in sorted_instr_names:
        sorted_instr_names.remove("KICK")
        sorted_instr_names.insert(0, "KICK")

    for i, instr_name in enumerate(sorted_instr_names):
        note = START_NOTE + i
        layers = instruments_map[instr_name]
        
        print(f"Processing {instr_name} -> Note {note} ({len(layers)} layers)...")
        
        # --- Create Pad (DrumBranchPreset) ---
        tpl_drum_branch = root.find(".//DrumBranchPreset")
        new_pad_branch = copy.deepcopy(tpl_drum_branch)
        
        # TRY: Set Pad ID to the Note Number.
        # This might force Live to align visual pad to note.
        new_pad_branch.set('Id', str(note)) 
        set_val(new_pad_branch, 'Name', instr_name)
        
        # Set Note
        zone = new_pad_branch.find("ZoneSettings")
        set_val(zone, 'ReceivingNote', note)
        set_val(zone, 'SendingNote', 60) # Internal C3
        
        # --- Instrument Rack (GroupDevicePreset) ---
        pad_dev_presets = new_pad_branch.find("DevicePresets")
        for child in list(pad_dev_presets):
            pad_dev_presets.remove(child)
            
        tpl_group_preset = root.find(".//InstrumentGroupDevice/../..")
        new_instr_rack_preset = copy.deepcopy(tpl_group_preset)
        new_instr_rack_preset.set('Id', get_id())
        
        new_instr_dev = new_instr_rack_preset.find(".//InstrumentGroupDevice")
        new_instr_dev.set('Id', get_id())
        new_instr_dev.find("LomId").set('Value', get_id())
        
        instr_branches_node = new_instr_rack_preset.find("BranchPresets")
        for child in list(instr_branches_node):
            instr_branches_node.remove(child)

        # --- PROCESS LAYERS ---
        sorted_layers = sorted(layers.items())
        
        for layer_name, src_folder in sorted_layers:
            # print(f"  Layer: {layer_name}")
            
            files = sorted(list(src_folder.glob("*.wav")))
            # Smart Sort by prefix
            try: files.sort(key=lambda x: int(x.name.split('_')[0]))
            except ValueError: pass

            if not files: continue

            # Create Chain
            new_layer_branch = copy.deepcopy(tpl_instr_branch)
            new_layer_branch.set('Id', get_id())
            set_val(new_layer_branch, 'Name', layer_name)
            
            # --- MIXER & MACRO MAPPING ---
            mixer = new_layer_branch.find(".//AudioBranchMixerDevice")
            if mixer:
                mixer.set('Id', get_id())
                mixer.find("LomId").set("Value", "0") # LOM ID 0 for mixer is seemingly okay usually
                
                # Assign Macro Index (0=Macro1, 1=Macro2...)
                # NoteOrController Value = Layer Index
                macro_idx = sorted_layers.index((layer_name, src_folder))
                
                # UPDATE MACRO DISPLAY NAME (in the Nested Rack Device)
                # We need to find the correct MacroDisplayNames.X tag in new_instr_dev
                macro_name_tag = f"MacroDisplayNames.{macro_idx}"
                name_node = new_instr_dev.find(macro_name_tag)
                if name_node is not None:
                    # Clean layer name (Distinctive part)
                    # scan_and_group_instruments already strips the prefix.
                    # so 'layer_name' IS the distinctive part (e.g. "IN", "OUT").
                    name_node.set('Value', layer_name)

                vol_node = mixer.find("Volume")
                if vol_node:
                    key_midi = vol_node.find("KeyMidi")
                    if key_midi:
                        # Ensure Channel is 16 (matches Reference)
                        set_val(key_midi, "Channel", 16)
                        # Map layer index to Macro Index (0=Macro1, etc)
                        set_val(key_midi, "NoteOrController", min(macro_idx, 15))

            # --- SAMPLER ---
            ms = new_layer_branch.find(".//MultiSampler")
            ms.set('Id', get_id())
            ms.find("LomId").set('Value', get_id())
            
            # Add Samples
            parts_node = ms.find(".//SampleParts")
            for child in list(parts_node):
                parts_node.remove(child)
            
            step = 127 / len(files)
            for idx, f in enumerate(files):
                # NO COPYING. USE ABSOLUTE PATH.
                abs_path = str(f.resolve())
                
                min_v = int(idx * step)
                max_v = int((idx + 1) * step) - 1
                if idx == 0: min_v = 1
                if idx == len(files)-1: max_v = 127
                if min_v > max_v: max_v = min_v
                
                # FORCE CLEAN NAME (No underscores unless in original?)
                # Actually, simply use the filename as is.
                clean_name = f.name
                
                part_node = create_sample_part(
                    tpl_sample_part, get_id(), f.stem, abs_path,
                    min_vel=min_v, max_vel=max_v
                )
                
                # Extra Safety: Ensure FileRef 'Name' is set correctly in create_sample_part
                
                parts_node.append(part_node)
                
            instr_branches_node.append(new_layer_branch)

        pad_dev_presets.append(new_instr_rack_preset)
        main_branches.append(new_pad_branch)

    # 4. WRITE OUTPUT
    out_file = output_root / f"{args.out}.adg"
    print(f"Writing {out_file}...")
    
    xml_str = ET.tostring(new_root, encoding='utf-8', method='xml').decode('utf-8')
    if not xml_str.startswith('<?xml'):
        xml_str = '<?xml version="1.0" encoding="UTF-8"?>\n' + xml_str
        
    with gzip.open(out_file, 'wt', encoding='utf-8') as f:
        f.write(xml_str)
        
    print("Done!")

if __name__ == "__main__":
    main()
