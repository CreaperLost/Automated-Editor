#!/usr/bin/env python3
"""Runs a packaged Mac app with no window and no other FFmpeg on PATH: a new project, a clip with
a transparent WebM over it, an exported MP4, and a look at its pixels. Called by mac-dmg-check.sh.

    mac-app-export-check.py <AeroEdits.app> <clip.mp4> <work dir>
"""
import json
import os
import re
import subprocess
import sys
import tempfile
import time

app, clip, work = (os.path.abspath(p) for p in sys.argv[1:4])
programs = os.path.join(app, "Contents", "MacOS")
ffmpeg, ffprobe = (os.path.join(programs, name) for name in ("ffmpeg", "ffprobe"))
aeroedits = os.path.join(programs, "aeroedits")
# A home of its own, in /tmp: a unix socket path must fit in 104 bytes.
home = tempfile.mkdtemp(prefix="aem.", dir="/tmp")
env = {"HOME": home, "PATH": "/usr/bin:/bin", "TMPDIR": tempfile.gettempdir()}


def run(*args):
    done = subprocess.run(args, env=env, stdout=subprocess.PIPE, timeout=300)
    if done.returncode:
        sys.exit(f"{os.path.basename(args[0])} {args[1]} failed: {done.stdout.decode()}")
    return done.stdout


def tool(name, **arguments):
    text = run(aeroedits, "do", "more", "--tool", name, "--args", json.dumps(arguments)).decode()
    print(f"--- {name}\n{text.strip()}")
    return text


def info():
    return json.loads(run(aeroedits, "do", "project_info"))


graphic = os.path.join(work, "graphic.webm")
run(
    ffmpeg, "-v", "error", "-y", "-f", "lavfi", "-i",
    "color=c=black@0.0:s=320x180:r=30:d=2,format=rgba,"
    "drawbox=x=120:y=60:w=80:h=60:color=white:t=fill:replace=1",
    "-c:v", "libvpx-vp9", "-pix_fmt", "yuva420p", graphic,
)
serve = subprocess.Popen([aeroedits, "serve", "--autopilot"], env=env)
try:
    for _ in range(60):
        if any(name.endswith(".sock") for _, _, files in os.walk(home) for name in files):
            break
        if serve.poll() is not None:
            sys.exit("`aeroedits serve` stopped")
        time.sleep(0.5)
    status = run(aeroedits, "do", "status").decode()
    if os.environ.get("EXPECT_MODELS") and "not part of this build" in status:
        sys.exit(f"the local models are missing from this build:\n{status}")
    made = run(aeroedits, "do", "create", "--name", "Mac app check", "--location", work).decode()
    folder = re.search(r"^Created (.+) and opened it", made).group(1)
    tool("media_import", paths=[clip, graphic])
    project = info()
    media = {m["name"]: m["id"] for m in project["media"]}
    tool(
        "propose_edit", project=project["project"], expectedRevision=project["revision"],
        reason="the clip", edits=[{"kind": "placeAsset", "assetId": media["clip.mp4"], "atUs": 0}],
    )
    project = info()
    tool(
        "propose_edit", project=project["project"], expectedRevision=project["revision"],
        reason="the graphic",
        broll=[{"media": media["graphic.webm"], "atS": 1, "lengthS": 2, "fromS": 0}],
    )
finally:
    serve.terminate()
    serve.wait(timeout=30)

out = os.path.join(work, "mac-app.mp4")
run(aeroedits, "render", folder, "--out", out, "--size", "320x180")


def frame(path, at):
    return run(ffmpeg, "-v", "error", "-ss", str(at), "-i", path, "-frames:v", "1",
               "-f", "rawvideo", "-pix_fmt", "rgb24", "-")


def pixel(data, x, y):
    at = (y * 320 + x) * 3
    return tuple(data[at : at + 3])


before, during = frame(out, 0.5), frame(out, 2)
centre, corner = pixel(during, 160, 90), pixel(during, 100, 40)
if min(centre) < 235 or min(pixel(before, 160, 90)) >= 235:
    sys.exit(f"the graphic is not on the clip: {pixel(before, 160, 90)} then {centre}")
if max(corner) < 25:
    sys.exit(f"the graphic is not transparent: {corner} beside it")
streams = json.loads(
    run(ffprobe, "-v", "error", "-show_entries", "stream=codec_name:format=duration", "-of", "json", out)
)
codecs = [s["codec_name"] for s in streams["streams"]]
seconds = float(streams["format"]["duration"])
if codecs != ["h264", "aac"] or abs(seconds - 6) > 0.2:
    sys.exit(f"unexpected export: {codecs}, {seconds} s")
print(f"macOS .dmg: exported {seconds:.1f} s ({', '.join(codecs)}), transparent WebM over a clip")
