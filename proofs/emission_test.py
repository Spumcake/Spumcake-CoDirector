#!/usr/bin/env python3
"""Writes a small glTF for the proof's emission check: two squares facing a camera. The left one's material
is called "glow" and has an emissive factor and an emissive strength in the file; the right one's is called
"lamp" and has no emission. Rendered with no environment and no sun, only the left one may light up.

  emission_test.py <out.glb>
"""

import json
import struct
import sys


def main():
    out = sys.argv[1]
    # One square, two triangles, in the XY plane facing +Z.
    positions = [(-0.5, -0.5, 0.0), (0.5, -0.5, 0.0), (0.5, 0.5, 0.0), (-0.5, 0.5, 0.0)]
    indices = [0, 1, 2, 0, 2, 3]
    blob = b"".join(struct.pack("<3f", *p) for p in positions) + struct.pack("<6H", *indices)
    blob += b"\0" * (-len(blob) % 4)
    doc = {
        "asset": {"version": "2.0"},
        "extensionsUsed": ["KHR_materials_emissive_strength"],
        "scene": 0,
        "scenes": [{"nodes": [0, 1, 2]}],
        "nodes": [
            {"name": "glowing square", "mesh": 0, "translation": [-0.6, 0.0, 0.0]},
            {"name": "dark square", "mesh": 1, "translation": [0.6, 0.0, 0.0]},
            {"name": "front", "camera": 0, "translation": [0.0, 0.0, 3.0]},
        ],
        "cameras": [{"type": "perspective", "perspective": {"yfov": 0.6, "aspectRatio": 1.7777778, "znear": 0.1, "zfar": 100.0}}],
        "materials": [
            {
                "name": "glow",
                "pbrMetallicRoughness": {"baseColorFactor": [0.05, 0.05, 0.05, 1.0], "metallicFactor": 0.0, "roughnessFactor": 1.0},
                "emissiveFactor": [1.0, 0.5, 0.2],
                "extensions": {"KHR_materials_emissive_strength": {"emissiveStrength": 4.0}},
            },
            {
                "name": "lamp",
                "pbrMetallicRoughness": {"baseColorFactor": [0.05, 0.05, 0.05, 1.0], "metallicFactor": 0.0, "roughnessFactor": 1.0},
            },
        ],
        "meshes": [
            {"primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "material": 0}]},
            {"primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "material": 1}]},
        ],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "min": [-0.5, -0.5, 0.0], "max": [0.5, 0.5, 0.0]},
            {"bufferView": 1, "componentType": 5123, "count": 6, "type": "SCALAR"},
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 48},
            {"buffer": 0, "byteOffset": 48, "byteLength": 12},
        ],
        "buffers": [{"byteLength": len(blob)}],
    }
    text = json.dumps(doc).encode()
    text += b" " * (-len(text) % 4)
    body = struct.pack("<II", len(text), 0x4E4F534A) + text + struct.pack("<II", len(blob), 0x004E4942) + blob
    with open(out, "wb") as f:
        f.write(struct.pack("<III", 0x46546C67, 2, 12 + len(body)) + body)


if __name__ == "__main__":
    main()
