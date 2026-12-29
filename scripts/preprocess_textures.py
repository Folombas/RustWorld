#!/usr/bin/env python3
"""Preprocess textures: JPG -> raw RGB bytes with mip chain.

Usage: python3 scripts/preprocess_textures.py

Reads textures from assets/textures/<set>/<map>.jpg and writes
raw RGB8 bytes (with mip chain) to assets/textures_processed/<set>/<map>.bin

The game loads .bin files directly if they exist, falling back to
JPG decoding otherwise. This speeds up startup significantly.
"""

import os
import sys
from pathlib import Path

try:
    from PIL import Image
except ImportError:
    print("PIL not installed. Run: pip install pillow")
    sys.exit(1)

ASSETS_DIR = Path(__file__).parent.parent / "assets"
TEXTURES_DIR = ASSETS_DIR / "textures"
OUTPUT_DIR = ASSETS_DIR / "textures_processed"

# Texture sets and their target sizes (matching the Rust code)
# Format: set_name -> {map_name: size}
SETS = {
    # Terrain layers: diff at 1024, nor_gl/arm at 512
    "leafy_grass": {"diff": 1024, "nor_gl": 512, "arm": 512},
    "dirt_floor": {"diff": 1024, "nor_gl": 512, "arm": 512},
    "aerial_rocks_02": {"diff": 1024, "nor_gl": 512, "arm": 512},
    "coast_sand_01": {"diff": 1024, "nor_gl": 512, "arm": 512},
    "snow_02": {"diff": 1024, "nor_gl": 512, "arm": 512},
    # Vegetation: diff at 1024, nor_gl/arm at 512
    "trees/fir_tree_01": {"diff": 1024, "nor_gl": 512, "arm": 512},
    "trees/pine_tree_01": {"diff": 1024, "nor_gl": 512, "arm": 512},
    "trees/tree_small_02": {"diff": 1024, "nor_gl": 512, "arm": 512},
    # Misc
    "asphalt_02": {"diff": 1024, "nor_gl": 512, "arm": 512},
}

MAPS = ["diff", "nor_gl", "arm"]


def resize_with_mips(img: Image.Image, size: int) -> bytes:
    """Resize to size and generate full mip chain, return raw RGB bytes."""
    # Resize to target size
    if img.width != size or img.height != size:
        img = img.resize((size, size), Image.Resampling.LANCZOS)
    
    data = bytearray()
    level = img
    mip = 0
    while True:
        data.extend(level.tobytes())
        w, h = level.size
        if w == 1 and h == 1:
            break
        new_w = max(1, w // 2)
        new_h = max(1, h // 2)
        level = level.resize((new_w, new_h), Image.Resampling.BILINEAR)
        mip += 1
    return bytes(data)


def process_set(set_name: str, map_sizes: dict):
    set_dir = TEXTURES_DIR / set_name
    out_dir = OUTPUT_DIR / set_name
    out_dir.mkdir(parents=True, exist_ok=True)
    
    for map_name, size in map_sizes.items():
        src = set_dir / f"{map_name}.jpg"
        if not src.exists():
            print(f"  SKIP {set_name}/{map_name}.jpg (not found)")
            continue
        
        dst = out_dir / f"{map_name}.bin"
        if dst.exists():
            print(f"  SKIP {set_name}/{map_name} (already processed)")
            continue
        
        print(f"  PROCESS {set_name}/{map_name}.jpg -> {map_name}.bin ({size}x{size})")
        img = Image.open(src).convert("RGB")
        data = resize_with_mips(img, size)
        dst.write_bytes(data)
        print(f"    {len(data)} bytes")


def resize_with_mips_rgba(img: Image.Image, size: int) -> bytes:
    """Resize RGBA to size and generate full mip chain, return raw bytes."""
    if img.width != size or img.height != size:
        img = img.resize((size, size), Image.Resampling.LANCZOS)
    
    data = bytearray()
    level = img
    while True:
        data.extend(level.tobytes())
        w, h = level.size
        if w == 1 and h == 1:
            break
        new_w = max(1, w // 2)
        new_h = max(1, h // 2)
        level = level.resize((new_w, new_h), Image.Resampling.BILINEAR)
    return bytes(data)


def process_cards():
    """Process foliage card PNGs (RGBA with alpha)."""
    cards_dir = TEXTURES_DIR / "trees" / "cards"
    out_dir = OUTPUT_DIR / "trees" / "cards"
    out_dir.mkdir(parents=True, exist_ok=True)
    
    for card_name in ["spruce", "pine", "broadleaf"]:
        src = cards_dir / f"{card_name}.png"
        if not src.exists():
            print(f"  SKIP cards/{card_name}.png (not found)")
            continue
        
        dst = out_dir / f"{card_name}.bin"
        if dst.exists():
            print(f"  SKIP cards/{card_name} (already processed)")
            continue
        
        print(f"  PROCESS cards/{card_name}.png -> {card_name}.bin")
        img = Image.open(src).convert("RGBA")
        # Cards keep original size (no resize needed)
        size = max(img.width, img.height)
        data = resize_with_mips_rgba(img, size)
        dst.write_bytes(data)
        print(f"    {len(data)} bytes")


def main():
    print("Preprocessing textures...")
    OUTPUT_DIR.mkdir(parents=True, exist_ok=True)
    
    for set_name, map_sizes in SETS.items():
        print(f"\n{set_name}:")
        process_set(set_name, map_sizes)
    
    print("\nCards:")
    process_cards()
    
    print("\nDone! Processed textures saved to assets/textures_processed/")


if __name__ == "__main__":
    main()
