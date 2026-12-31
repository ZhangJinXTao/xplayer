"""Compare the actual video framebuffer at identical presentation timestamps."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parents[1]
fixtures = root / "target/fixtures"
work = Path(tempfile.mkdtemp(prefix="frames-", dir=root / "target"))
print(work, flush=True)

steps = []
samples = []


def action(cmd, arg="", wait=0.25, capture=False):
    steps.append(dict(cmd=cmd, arg=arg, wait=wait, snapshot=capture))


def sample(name, path=None, when="1.0"):
    if path:
        action("open", json.dumps([str(fixtures / path)]), wait=1.25)
    action("jump:" + when, wait=0.75)
    action("probe", name, capture=True)
    samples.append(name)


action("setting:play")  # Hold the image while seeking to each sample.
sample("fhd", "fhd.mp4")
sample("uhd", "long4k.mp4")
sample("uhd-later", when="3.5")
action("key", "return", wait=1.1)
sample("full")
action("key", "esc", wait=1.1)
sample("sub", "电影 2.mkv")
action("filter:vf:mirror:hflip", wait=1.0)
sample("mirror")
action("filter:vf:mirror:hflip", wait=1.0)
sample("vp9", "sample.webm")
sample("av1", "av1.mp4")


def measure(label, binary):
    out = work / label
    out.mkdir()
    (out / "steps.json").write_text(json.dumps(steps))
    env = dict(os.environ, XPLAYER_DATA=str(out / "profile"),
               XPLAYER_SMOKE_DIR=str(out), XPLAYER_NULL_AUDIO="1")
    with (out / "log").open("w") as log:
        subprocess.run([Path(binary).resolve()], env=env, stdout=log, stderr=log,
                       timeout=75, check=True)
    results = {}
    for name in samples:
        state = json.loads((out / (name + ".json")).read_text())
        assert state["phase"] == "video" and state["pause"] and state["visible"], name
        assert not state["last_error"] and state["full"] == (name == "full"), name
        expected = 3.5 if name == "uhd-later" else 1.0
        assert abs(state["time"] - expected) < 0.06, (name, state["time"])
        if name == "sub":
            assert "第一幕" in state["sub-text"]
        png = out / (name + "-gl.png")
        size = subprocess.check_output(["ffprobe", "-v", "error", "-show_entries",
            "stream=width,height", "-of", "csv=p=0", png], text=True).strip()
        rgb = subprocess.check_output(["ffmpeg", "-v", "error", "-i", png,
            "-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
        assert len(set(rgb[::307])) > 30, name
        results[name] = dict(time=state["time"], size=size, decoder=state["hwdec-current"],
                             sha256=hashlib.sha256(rgb).hexdigest())
    assert results["mirror"]["sha256"] != results["sub"]["sha256"]
    (out / "pixel-hashes.json").write_text(json.dumps(results, indent=2))
    return results


reference = measure("reference", sys.argv[1])
candidate = measure("candidate", sys.argv[2])
for name in samples:
    print(name, reference[name]["size"], reference[name]["time"],
          "identical" if reference[name] == candidate[name] else "DIFF")
assert reference == candidate, work
print("PASS", len(samples), "RGB frames, including dimensions, timestamps and decoder")
