"""Makes src-tauri/assets/models/bandit-v2-split.onnx and bandit-v2-music.ranges (RES-7).

The effects-only graph (bandit-v2-effects.onnx, git history before 27 Dec 2026) was exported from
BandIt v2 with only its sound effects mask estimator. This copies that estimator's part of the
graph (every node that depends on its weights, down to the output) as a second output, `music`,
whose weights are the music estimator's, read from bandit-v2-music.weights. Nothing else changes,
so the effects output is the same as before.

    python3 scripts/bandit_split_graph.py <effects-only.onnx> <checkpoint-multi.ckpt> <out dir>

Needs `torch` (only to read the checkpoint's tensor names) and `onnx`. To check: write both weight
files from the ranges and run the graph with onnxruntime against the effects-only graph (effects)
and against it with the music estimator's weights in place of the effects one's (music); on
27 Dec both matched exactly.
"""
import copy
import os
import pickle
import struct
import sys
import zipfile

import numpy as np
import onnx
from onnx import helper

graph_path, ckpt_path, out_dir = sys.argv[1:4]
here = os.path.dirname(os.path.abspath(__file__))
effects_ranges = os.path.join(here, "..", "src-tauri", "assets", "models", "bandit-v2-effects.ranges")

# Where each checkpoint tensor's bytes are in the file (entries are stored, not compressed).
z = zipfile.ZipFile(ckpt_path)
f = open(ckpt_path, "rb")


def data_offset(info):
    f.seek(info.header_offset)
    head = f.read(30)
    name_len, extra_len = struct.unpack("<HH", head[26:30])
    return info.header_offset + 30 + name_len + extra_len


offsets = {i.filename.split("/")[-1]: data_offset(i) for i in z.infolist() if "/data/" in i.filename}


class Names(pickle.Unpickler):
    def find_class(self, module, name):
        if name == "_rebuild_tensor_v2":
            return lambda storage, start, size, *rest: ("T", storage, start, tuple(size))
        try:
            return super().find_class(module, name)
        except Exception:
            return lambda *a, **k: None

    def persistent_load(self, pid):
        return (pid[2], pid[1])


sizes = {"FloatStorage": 4, "HalfStorage": 2, "BFloat16Storage": 2, "LongStorage": 8}
where = {}
for key, value in Names(z.open("archive/data.pkl")).load()["state_dict"].items():
    if isinstance(value, tuple) and value[0] == "T":
        (storage, cls), start, size = value[1], value[2], value[3]
        width = sizes.get(getattr(cls, "__name__", ""), 4)
        where[key] = (offsets[storage] + start * width, int(np.prod(size)) * width if size else width)
by_place = {v: k for k, v in where.items()}

model = onnx.load(graph_path, load_external_data=False)
g = model.graph
external = [t for t in g.initializer if t.external_data]
place = lambda t: int({e.key: e.value for e in t.external_data}["offset"])
external.sort(key=place)
ranges = np.fromfile(effects_ranges, dtype="<u4").reshape(-1, 2)
assert len(ranges) == len(external)
to_ckpt = {t.name: by_place[(int(o), int(n))] for t, (o, n) in zip(external, ranges)}
effects = {name: key for name, key in to_ckpt.items() if ".sfx." in key}

# The effects estimator's cone: every node fed, directly or not, by its weights.
cone_values, cone = set(effects), []
for node in g.node:
    if any(i in cone_values for i in node.input):
        cone.append(node)
        cone_values.update(node.output)
assert "effects" in cone_values
music = lambda v: "music/" + v
for node in cone:
    copied = copy.deepcopy(node)
    copied.name = music(node.name)
    copied.input[:] = [music(i) if i in cone_values else i for i in node.input]
    copied.output[:] = [music(o) for o in node.output]
    g.node.append(copied)

inits = {t.name: t for t in g.initializer}
music_ranges, at = [], 0
for name in sorted(effects, key=lambda n: place(inits[n])):
    offset, length = where[effects[name].replace(".sfx.", ".music.")]
    tensor = copy.deepcopy(inits[name])
    tensor.name = music(name)
    del tensor.external_data[:]
    for k, v in (("location", "bandit-v2-music.weights"), ("offset", str(at)), ("length", str(length))):
        entry = tensor.external_data.add()
        entry.key, entry.value = k, v
    g.initializer.append(tensor)
    music_ranges.append((offset, length))
    at += length

g.node.append(helper.make_node("Identity", ["music/effects"], ["music"], name="music_out"))
out = copy.deepcopy([o for o in g.output if o.name == "effects"][0])
out.name = "music"
g.output.append(out)
onnx.save(model, os.path.join(out_dir, "bandit-v2-split.onnx"))
np.array(music_ranges, dtype="<u4").tofile(os.path.join(out_dir, "bandit-v2-music.ranges"))
print(f"music weights: {at} bytes in {len(music_ranges)} tensors")
