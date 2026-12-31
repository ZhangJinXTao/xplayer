"""Offscreen Xplayer integration tests. Run tests/fixtures.sh once before these tests."""
import argparse
import ctypes
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time

root = Path(__file__).resolve().parents[1]
fixtures = root / "target/fixtures"
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("executable", type=Path, nargs="?", default=root / "target/release/xplayer")
parser.add_argument("--only", choices=["lists","ui", "performance", "cycles", "seven", "motion", "twenty", "gaps"])
parser.add_argument("--strict", action="store_true", help="fail on any new steady-state drops")
args = parser.parse_args()
app = args.executable.resolve()
if b"XPLAYER_BACKGROUND" not in app.read_bytes():
    raise SystemExit("Refusing to launch a build without background mode")
if not __debug__:
    raise SystemExit("Assertions are required")
fhd = "fhd.mp4"
for name in [fhd, "long4k.mp4", "test60.mp4"]:
    assert (fixtures / name).is_file(), name


def step(cmd, arg="", wait=0.2, **kw):
    return dict(cmd=cmd, arg=arg, wait=wait, **kw)


def snap(name, wait=0.15):
    return step("counters", name, wait)


def op(pane, command, value="", wait=0.25):
    return step("target", command, wait, pane=pane, value=value)


def files(*names):
    return json.dumps([str(fixtures / name) for name in names])


def run(label, steps, *, expected_history=None):
    work = Path(tempfile.mkdtemp(prefix="multiview-", dir=root / "target"))
    print(label, work, flush=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith(("XPLAYER_", "DYLD_"))}
    env.update(XPLAYER_BACKGROUND="1", XPLAYER_SMOKE_DIR=str(work),
               XPLAYER_DATA=str(work / "profile"), XPLAYER_NULL_AUDIO="1", RUST_BACKTRACE="1")
    if app.parent.name != "MacOS":
        env["DYLD_LIBRARY_PATH"] = str(root / "target/Frameworks")
    (work / "steps.json").write_text(json.dumps(steps))
    lib = ctypes.CDLL(None)
    usage = (ctypes.c_uint64 * 12)()  # Darwin rusage_info_v0
    samples = []
    with (work / "log").open("w") as log:
        proc = subprocess.Popen([app], env=env, stdout=log, stderr=log)
        deadline = time.monotonic() + 18 + sum(s["wait"] for s in steps)
        try:
            while proc.poll() is None:
                if time.monotonic() > deadline:
                    raise TimeoutError(work)
                if lib.proc_pid_rusage(proc.pid, 0, ctypes.byref(usage)) == 0:
                    samples.append([time.time(), round(usage[9] / 2**20, 1)])
                time.sleep(0.05)
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=5)
    (work / "memory.json").write_text(json.dumps(samples))
    if proc.returncode:
        print((work / "log").read_text()[:1500])
        raise RuntimeError(proc.returncode)
    assert not any(work.glob("*.png"))
    if expected_history is not None:
        saved = json.loads((work / "profile/library.json").read_text())
        assert [Path(p).name for p in saved["recent"]] == expected_history
        if not expected_history:
            assert not saved["last"] and not saved["positions"]
    rows = {}
    stamps = {}
    for s in steps:
        if s["cmd"] != "counters":
            continue
        name = s["arg"]
        path = work / (name + ".json")
        info = json.loads(path.read_text())
        assert info and all(not r["ordered"] and not r["keyActive"] for r in info)
        rows[name] = {r["id"]: r for r in info}
        assert len(info) == len(rows[name])
        stamps[name] = path.stat().st_mtime
    if "start" in rows:
        stable = [m for t, m in samples if stamps["start"] <= t <= stamps["end"]]
        stopped = [m for t, m in samples if stamps["stopped"] - .25 <= t <= stamps["stopped"]]
        print("  process footprint MiB, steady median / peak / stopped",
              statistics.median(stable), max(stable), statistics.median(stopped))
    return rows


def controls():
    r = run("controls", [
        step("add-panes", files(fhd, fhd), 1.65), snap("two"),
        step("button", "-150,-24"), snap("dropdown"), step("button", "-177,-171"), snap("columns"),
        step("motion", "25,-77"), step("button", "25,-77"), snap("clicked"),
        step("press", "180,-77"), step("drag", "280,-77"), step("release", "280,-77"), snap("scrub"),
        step("button", "700,422"), snap("tile"),
        step("press", "500,330"), step("drag", "558,330"), step("release", "558,330"), snap("split"),
        step("button", "558,330", clicks=2), snap("reset"),
        step("button", "702,378", clicks=2), snap("zoom"), step("key", "esc"), snap("back"),
        op(2, "speed:1.25"), op(2, "fraction", ".32"), step("button", "25,-25"), snap("paused"),
        step("button", "25,-25"), snap("resume"), step("button", "123,-25"), snap("volume"),
        step("ui:layout:4"), snap("free"), step("press", "590,66"), step("drag", "512,78"),
        step("release", "512,78"), snap("moved"), step("press", "906,-61"), step("drag", "826,-131"),
        step("release", "826,-131"), snap("shrink"), step("ui:layout:0"),
        step("pointer-out"), snap("hidden"), op(2, "rotate:90", wait=.65), snap("rotated"),
        step("pointer-in"), snap("reveal"),
    ])
    assert all(row["attached"] and row["frames"] > 0 for row in r["two"].values())
    assert r["clicked"][1]["pause"] == "yes" and r["clicked"][2]["pause"] == "no"
    assert 6.8 < float(r["scrub"][1]["time-pos"]) < 7.4
    assert r["tile"][2]["selected"] and r["tile"][2]["pause"] == "no"
    assert r["split"][1]["cuts"][0] > .54 and r["reset"][1]["cuts"] is None
    assert r["zoom"][2]["zoom"] == 2 and r["back"][2]["zoom"] is None
    assert r["dropdown"][1]["dropdown"] and r["columns"][1]["layout"] == "Columns"
    assert all(p["pause"] == "yes" for p in r["paused"].values())
    assert float(r["paused"][2]["speed"]) == 1.25 and float(r["paused"][1]["speed"]) == 1
    assert 3.7 < float(r["paused"][2]["time-pos"]) < 4.9
    assert 6.8 < float(r["paused"][1]["time-pos"]) < 7.4
    assert all(p["pause"] == "no" for p in r["resume"].values())
    assert float(r["volume"][1]["volume"]) == 88 and r["volume"][1]["pause"] == "no"
    assert r["moved"][2]["free"][0] < r["free"][2]["free"][0]
    assert r["shrink"][2]["free"][2] < r["moved"][2]["free"][2]
    assert r["hidden"][1]["hidden"] and not r["reveal"][1]["hidden"]
    assert r["rotated"][2]["area"] == r["reveal"][2]["area"]
    assert r["reveal"][2]["area"][2] < r["reveal"][2]["area"][3]


def windows():
    r = run("windows", [
        step("add-panes", files(fhd, fhd), 1.35), snap("pair"),
        op(2, "speed:1.25"), op(2, "ui:detach", wait=.55), snap("apart"),
        op(2, "ui:back", wait=.6), snap("back"), op(1, "ui:copy-window", wait=1.05),
        snap("copy"), op(3, "mute"), snap("sound"), step("close-window", pane=3, wait=.6),
        snap("closed"), op(2, "ui:new-window", wait=.5), snap("blank"),
        op(4, "open", files(fhd), 1.), snap("again"), op(2, "ui:close-pane", wait=.5),
        snap("oneleft"), op(1, "pointer-out"), snap("outside"),
        step("close-window", pane=4, wait=.45), snap("alone"),
    ])
    assert r["apart"][1]["window"] != r["apart"][2]["window"]
    assert r["back"][1]["window"] == r["back"][2]["window"]
    assert r["back"][2]["frames"] > r["apart"][2]["frames"] > r["pair"][2]["frames"]
    assert float(r["back"][2]["speed"]) == 1.25
    assert r["copy"][3]["window"] != r["copy"][1]["window"]
    assert r["copy"][3]["mute"] == "yes"
    assert r["sound"][1]["mute"] == "no"
    assert r["sound"][3]["mute"] == "no" and r["closed"][1]["mute"] == "no"
    assert not r["blank"][4]["surface"] and r["again"][4]["frames"] > 0
    assert not r["oneleft"][1]["attached"] and r["outside"][1]["hidden"]
    assert list(r["alone"]) == [1] and not r["alone"][1]["hidden"]


def playlist():
    r = run("playlist", [
        step("open", files(fhd, "long4k.mp4", "test60.mp4"), 1.4), step("ui:queue"),
        step("right", "810,138"), snap("row"), step("ui:row-pane", wait=.01),
        step("pointer-out", wait=1.25), snap("away", .6), snap("progress"),
        step("pointer-in"), step("ui:queue"), step("right", "810,138"), step("ui:row-window", wait=1.1), snap("apart"),
        step("close-window", pane=3, wait=.4), op(1, "speed:1.25"), op(1, "ui:copy-pane", wait=1.1),
        snap("copy"),
    ])
    assert r["row"][1]["context"].endswith("long4k.mp4")
    assert r["away"][2]["hidden"] and r["away"][2]["visible"]
    assert r["progress"][2]["frames"] > r["away"][2]["frames"] > 0
    assert r["apart"][1]["filename"] == fhd and r["apart"][1]["pause"] == "no"
    assert r["apart"][2]["filename"] == r["apart"][3]["filename"] == "long4k.mp4"
    assert r["apart"][2]["window"] != r["apart"][3]["window"]
    assert r["copy"][4]["filename"] == fhd and float(r["copy"][4]["speed"]) == 1.25
    assert abs(float(r["copy"][4]["time-pos"]) - float(r["copy"][1]["time-pos"])) < 1.5


def audio():
    r = run("audio routing", [
        step("ui:new-window", wait=.5), op(2, "open", files(fhd), 1.3), snap("first"),
        op(1, "open", files(fhd), 1.), snap("both"), op(2, "ui:close-pane", wait=.55), snap("one"),
    ])
    assert r["first"][2]["mute"] == "no" and r["both"][1]["mute"] == "yes"
    assert list(r["one"]) == [1] and r["one"][1]["mute"] == "no"
    r = run("close active stream after stop", [
        step("add-panes", files(fhd, fhd, fhd), 1.65), op(1, "stop"), snap("handoff"),
        op(2, "ui:close-pane"), snap("third"),
    ])
    assert r["handoff"][2]["mute"] == "no" and r["third"][3]["mute"] == "no"


def cycles():
    steps = [step("open", files(fhd), 1.4), snap("first")]
    for i in range(3):
        steps += [step("add-panes", files(fhd, fhd, fhd), 1.25), snap(f"batch{i}", .35)]
        steps += [op(j + i*3, "ui:close-pane", wait=.08 if j != 2 else .65) for j in (4, 3, 2)]
        steps += [snap(f"single{i}")]
    r = run("repeated open and close", steps + [step("stop", wait=.9), snap("stop")])
    for i in range(3):
        assert len(r[f"batch{i}"]) == 4 and list(r[f"single{i}"]) == [1]
        assert r[f"single{i}"][1]["frames"] > r[f"batch{i}"][1]["frames"]
    assert not r["stop"][1]["surface"]
    print("  first stream cumulative drops", [int(v[1]["frame-drop-count"]) for k, v in r.items() if k != "stop"])


def lifecycle():
    r = run("interrupt startup and resume", [
        step("open", files(fhd), 1.25), snap("playing"),
        step("add-panes", files(fhd), .01), op(2, "ui:close-pane", wait=.35),
        step("add-panes", files(fhd), .22), op(3, "ui:close-pane", wait=.4),
        snap("after"), step("button", "pause"), snap("paused"), step("scrub", ".35"),
        snap("scrub"), step("button", "pause"), snap("resume"),
        step("open", files("corrupt.mkv"), .75), snap("broken"),
        step("open", files("sound.flac"), .85), snap("audio"),
        step("open", files(fhd), 1.1), snap("recovered"), step("stop", wait=.65), snap("end"),
    ])
    assert list(r["after"]) == [1] and r["after"][1]["frames"] > r["playing"][1]["frames"]
    assert r["paused"][1]["pause"] == "yes" and 4 < float(r["scrub"][1]["time-pos"]) < 4.5
    assert r["resume"][1]["pause"] == "no"
    assert not r["broken"][1]["visible"]
    assert r["audio"][1]["filename"] == "sound.flac" and not r["audio"][1]["surface"]
    assert r["recovered"][1]["visible"] and r["recovered"][1]["pause"] == "no"
    assert not r["end"][1]["surface"]


def seven():
    names = [f"seven/{i}.mp4" for i in range(7)]
    assert all((fixtures / name).is_file() for name in names), "Create seven fixtures first"
    r = run("seven mixed streams", [
        step("add-panes", files(*names), 3), snap("start", 4.2), snap("end"),
        step("pointer-out", wait=.8), snap("away", 2.), snap("still"),
        step("pointer-in", wait=.6), snap("back"), step("button", "850,360", .45), snap("clicked"),
        *[op(i, "ui:close-pane", wait=.15) for i in range(7, 1, -1)], step("stop", wait=1.2), snap("stopped"),
    ])
    assert len(r["start"]) == 7 and not r["stopped"][1]["surface"]
    area = 0
    for i, a in r["start"].items():
        b = r["back"][i]
        dims = (1920, 1080) if i in (2, 7) else (1080, 1920)
        assert b["hwdec-current"] == "videotoolbox" and b["pause"] == "no"
        assert (int(b["width"]), int(b["height"])) == dims
        x, y, w, h = a["area"]
        assert abs(w - h * dims[0] / dims[1]) < 2
        area += w*h
        for label in ("end", "away", "still", "back"):
            p = r[label][i]
            assert p["area"] == a["area"] and p["viewport"] == a["viewport"]
            assert p["hidden"] == (label in ("away", "still"))
        assert r["clicked"][i]["pause"] == ("yes" if i == 7 else "no")
        elapsed = float(b["time-pos"]) - float(a["time-pos"])
        frames = b["frames"] - a["frames"]
        lost = sum(int(b[k])-int(a[k]) for k in ("frame-drop-count", "decoder-frame-drop-count"))
        print(f"  {i} {w}x{h} {frames} frames / {elapsed:.2f}s  startup {a['frame-drop-count']}  stable + hover drops {lost}")
        assert frames > 0 and elapsed > 6
        if args.strict:
            assert not lost and abs(frames - elapsed*30) < 4
    width, height = r["start"][1]["size"]
    print(f"  occupied {100*area/(width*height):.1f}%")
    assert area > width*height*.94
    r = run("seven interactions", [
        step("add-panes", files(*names), 2.4), snap("initial"),
        step("button", "325,189", .4), snap("select"),
        step("button", "325,189", .45), snap("pause"), step("button", "325,189", .45), snap("play"),
        step("button", "325,189", .08), step("button", "325,189", .4, clicks=2), snap("zoom"),
        step("button", "325,189", .45), snap("large"), step("key", "esc"), snap("restore"),
        step("button", "-24,-24"), snap("full"), step("button", "325,189", .45), snap("fullplay"),
        step("key", "esc"), snap("ordinary"),
        step("press", "325,189"), step("drag", "85,180"), snap("preview"),
        step("release", "85,180", .55), snap("reorder"),
        step("button", "60,-24"), snap("mute"), step("button", "60,-24"), snap("sound"),
        step("button", "25,-24"), snap("allpaused"), step("button", "25,-24"), snap("playing"),
        step("button", "-150,-24"), step("button", "400,300", .5), snap("dismiss"),
        step("ui:list"), snap("recent"),
        step("right", "805,180"), snap("target"), step("ui:row-window", wait=.9), snap("window"),
        op(8, "ui:master"), snap("independent"), step("close-window", pane=8, wait=.45),
        snap("closed"), step("button", "810,104", .85, clicks=2), snap("reopened"),
        step("ui:queue"), snap("queue"),
    ], expected_history=[f"{i}.mp4" for i in (5, 6, 4, 3, 2, 1, 0)])
    assert [i for i, p in r["initial"].items() if p["mute"] == "no"] == [1]
    assert r["select"][2]["selected"] and r["select"][2]["pause"] == "no"
    assert r["pause"][2]["pause"] == r["large"][2]["pause"] == r["full"][2]["pause"] == "yes"
    assert r["play"][2]["pause"] == r["zoom"][2]["pause"] == r["fullplay"][2]["pause"] == "no"
    assert r["zoom"][2]["zoom"] == 2 and r["restore"][2]["zoom"] is None
    assert r["full"][2]["full"] and not r["ordinary"][2]["full"]
    assert r["preview"][2]["snap"] == 1 and list(r["reorder"]) == [2, 1, 3, 4, 5, 6, 7]
    for i in r["initial"]:
        assert r["reorder"][i]["pause"] == "no" and r["reorder"][i]["frames"] >= r["ordinary"][i]["frames"]
        assert r["mute"][i]["mute"] == "yes" and r["sound"][i]["mute"] == "no"
        assert r["allpaused"][i]["pause"] == "yes" and r["playing"][i]["pause"] == "no"
        assert r["dismiss"][i]["pause"] == "no" and not r["dismiss"][i]["dropdown"]
        assert r["independent"][i]["mute"] == "no"
        assert r["recent"][i]["area"] == r["reorder"][i]["area"]
    assert r["recent"][2]["history"] == [f"{i}.mp4" for i in reversed(range(7))]
    assert r["target"][2]["context"].endswith("/5.mp4") and r["window"][8]["filename"] == "5.mp4"
    assert r["closed"][2]["history"][0] == "5.mp4" and len(r["closed"][2]["history"]) == 7
    assert r["reopened"][2]["filename"] == "5.mp4" and r["queue"][2]["history"] is None
    r = run("history clear from another pane", [
        step("add-panes", files(*names[:2]), 1.6), step("ui:recent"), snap("open"),
        op(1, "fraction", ".5"), op(2, "history-clear"), snap("cleared"),
        op(2, "ui:close-pane", wait=.5), snap("single"),
    ], expected_history=[])
    assert r["open"][2]["sidebar"] and r["open"][2]["history"] == ["1.mp4", "0.mp4"]
    assert r["cleared"][2]["history"] == r["single"][1]["history"] == []


def motion():
    names = [f"seven/{i}.mp4" for i in range(7)]
    r = run("fullscreen animated reorder", [
        step("add-panes", files(*names), 2.5), snap("window"),
        step("ui:fullscreen", wait=.55), snap("start"),
        step("press", "325,189", .1), step("drag", "85,180", .04),
        snap("lift", .04), snap("slide", .25), snap("held", .05),
        # The new wide placeholder extends past the old portrait's right edge.
        step("drag", "220,180", .1), snap("inside", .08),
        step("release", "220,180", .045), snap("landing", .33), snap("landed", 3.25), snap("hidden"),
        step("press", "305,186"), step("drag", "833,460", .28), snap("across"),
        step("key", "esc"), step("release", "833,460", .45), snap("cancel"),
        step("press", "305,186"), step("drag", "833,460", .32), snap("again"),
        step("release", "833,460", .55), snap("across_done"),
        # A portrait over a wide slot. Releasing outside should cancel.
        step("press", "100,160"), step("drag", "830,474", .25), snap("reverse"),
        step("release", "1015,474", .42), snap("outside"),
        step("press", "100,160"), step("drag", "830,474", .25),
        step("release", "830,474", .45), snap("end"),
        op(2, "ui:fit"), snap("fit"), step("ui:layout:3"), snap("grid"),
        step("ui:layout:0"), snap("auto"), step("key", "esc"), snap("restored"),
        *[op(i, "ui:close-pane", wait=.12) for i in range(7, 1, -1)],
        step("stop", wait=1.2), snap("stopped"),
    ])
    assert not r["stopped"][1]["surface"]
    for label in ("start", "landed", "hidden", "cancel", "end", "auto"):
        rows = r[label]
        assert len(rows) == 7 and rows[1]["full"]
        width, height = rows[1]["size"]
        rects = [p["area"] for p in rows.values()]
        assert min(t[0] for t in rects) == min(t[1] for t in rects) == 0
        assert max(x + w for x, _, w, _ in rects) == width
        assert max(y + h for _, y, _, h in rects) == height
        assert all(float(p["panscan"]) == 1 and not p["resizing"] for p in rows.values())
    assert r["held"][2]["snap"] == 1 and r["held"][2]["drag"]
    assert r["inside"][2]["snap"] == 1
    assert r["held"][2]["area"][0] < 0
    assert r["inside"][2]["area"][0] > r["landing"][2]["area"][0] > r["landed"][2]["area"][0]
    offsets = [r[k][1]["area"][0] for k in ("start", "lift", "slide", "held")]
    assert all(a < b for a, b in zip(offsets, offsets[1:])), offsets
    assert r["landing"][2]["moving"] == 2 and r["landed"][2]["moving"] is None
    assert r["hidden"][2]["hidden"] and not r["across"][2]["hidden"]
    assert r["across"][2]["snap"] == 7 and r["again"][2]["snap"] == 7
    assert list(r["landed"]) == list(r["cancel"]) == [2, 1, 3, 4, 5, 6, 7]
    assert list(r["across_done"]) == list(r["outside"]) == [1, 3, 4, 5, 6, 7, 2]
    assert r["reverse"][1]["snap"] == 2 and not r["outside"][1]["drag"]
    assert list(r["end"]) == [3, 4, 5, 6, 7, 2, 1]
    assert not float(r["fit"][2]["panscan"]) and float(r["fit"][1]["panscan"]) == 1
    assert not r["restored"][1]["full"]
    print("  neighbor x", [round(x, 1) for x in offsets])
    for i, a in r["start"].items():
        b = r["end"][i]
        assert r["landed"][i]["area"] == r["hidden"][i]["area"] == r["cancel"][i]["area"]
        assert r["window"][i]["panscan"] == r["grid"][i]["panscan"] == r["restored"][i]["panscan"]
        assert r["again"][i]["surfaceChanges"] == a["surfaceChanges"]
        assert r["across_done"][i]["surfaceChanges"] - a["surfaceChanges"] <= 1
        assert r["outside"][i]["surfaceChanges"] == r["across_done"][i]["surfaceChanges"]
        assert b["surfaceChanges"] - r["outside"][i]["surfaceChanges"] <= 1
        assert b["hwdec-current"] == "videotoolbox" and b["pause"] == "no"
        assert b["frames"] > r["landed"][i]["frames"] > a["frames"]
        frames = b["frames"] - a["frames"]
        elapsed = float(b["time-pos"]) - float(a["time-pos"])
        lost = sum(int(b[k]) - int(a[k]) for k in ("frame-drop-count", "decoder-frame-drop-count"))
        print(f"  {i} {frames} frames / {elapsed:.2f}s  startup {a['frame-drop-count']}  drag drops {lost}")
        if args.strict:
            assert not lost and abs(frames - elapsed * 30) < 4


def gaps():
    assert (fixtures / "hold.mp4").is_file(), "Rebuild the fixtures with tests/fixtures.sh"
    r = run("skip confirmed gaps only when muted and enabled", [
        step("add-panes", files("hold.mp4", "hold.mp4"), 2.65), snap("hold"),
        op(1, "setting:gaps", wait=2.3), snap("skipped"),
    ])
    for row in r["hold"].values():
        assert not row["skipGaps"] and 1.4 < float(row["time-pos"]) < 1.6
    a, b = r["skipped"][1], r["skipped"][2]
    assert a["skipGaps"] and b["skipGaps"]
    assert a["mute"] == "no" and float(a["time-pos"]) < 1.6
    assert b["mute"] == "yes" and float(b["time-pos"]) >= 6.5


def twenty():
    names = [f"seven/{i % 7}.mp4" for i in range(20)]
    r = run("two windows, ten streams each", [
        step("add-panes", files(*names[:10]), 2.7), step("ui:new-window", wait=.45),
        snap("first", .05), op(11, "add-panes", files(*names[10:]), 2.8),
        snap("start", 8.), snap("end"), step("close-window", pane=11, wait=.7), snap("remaining"),
        *[op(i, "ui:close-pane", wait=.09) for i in range(10, 1, -1)],
        step("stop", wait=1.2), snap("stopped"),
    ])
    assert len(r["remaining"]) == 10 and not r["stopped"][1]["surface"]
    assert len(r["start"]) == len(r["end"]) == 20
    assert r["start"][1]["window"] != r["start"][11]["window"]
    startup = sum(int(r["start"][i]["frame-drop-count"]) - int(r["first"][i]["frame-drop-count"])
                  for i in range(1, 11))
    print("  first window drops while opening second", startup)
    for start in (1, 11):
        losses, counts = [], []
        for i in range(start, start + 10):
            a, b = r["start"][i], r["end"][i]
            dims = (1920, 1080) if (i - 1) % 7 in (1, 6) else (1080, 1920)
            for row in (a, b):
                assert row["window"] == r["start"][start]["window"]
                assert row["hwdec-current"] == "videotoolbox" and row["pause"] == "no"
                assert (int(row["width"]), int(row["height"])) == dims and float(row["speed"]) == 1
                assert row["attached"] and row["visible"] and not row["skipGaps"]
            elapsed = float(b["time-pos"]) - float(a["time-pos"])
            counts.append(b["frames"] - a["frames"])
            losses.append(sum(int(b[k]) - int(a[k]) for k in ("frame-drop-count", "decoder-frame-drop-count")))
            assert elapsed > 7.5 and counts[-1] > 0
            if args.strict:
                assert abs(counts[-1] - elapsed * 30) < 4, (i, counts[-1], elapsed)
        print("  window", start // 10 + 1, "frames", counts, "stable drops", losses)
        if args.strict:
            assert not any(losses)
    r = run("changes while opening", [
        step("add-panes", files(*names[:10]), .3), op(1, "ui:all", wait=.04),
        op(1, "ui:volume", "17", .04), op(1, "ui:master", wait=.04),
        op(1, "history-clear", wait=.04), op(1, "ui:zoom", wait=2.3), snap("zoomed"),
        op(1, "ui:zoom", wait=.5), snap("all"),
    ], expected_history=[])
    assert len(r["zoomed"]) == 10 and r["zoomed"][1]["selected"] and r["zoomed"][1]["zoom"] == 1
    assert all(p["pause"] == p["mute"] == "yes" and float(p["volume"]) == 17 for p in r["all"].values())


def performance(count, name, fps, dims):
    r = run(f"{count} x {name}", [
        step("add-panes", files(*([name]*count)), 2.0), snap("start", 2.0 if fps == 60 else 3.15),
        snap("end"), *[op(i, "ui:close-pane", wait=.15) for i in range(count, 1, -1)],
        step("stop", wait=1.15), snap("stopped"),
    ])
    assert len(r["start"]) == count and not r["stopped"][1]["surface"]
    drops = []
    for i in range(1, count+1):
        a, b = r["start"][i], r["end"][i]
        assert b["hwdec-current"] == "videotoolbox" and b["pause"] == "no"
        assert (int(b["width"]), int(b["height"])) == dims
        elapsed = float(b["time-pos"]) - float(a["time-pos"])
        frames = b["frames"] - a["frames"]
        lost = sum(int(b[k]) - int(a[k]) for k in ("frame-drop-count", "decoder-frame-drop-count"))
        print(f"  {i}   {elapsed:.2f}s   {frames} frames   startup {a['frame-drop-count']}   stable drops {lost}")
        assert elapsed >= 1.8 and frames > 0
        drops.append(lost)
        if args.strict:
            assert abs(frames - elapsed * fps) < 4 and not lost
    return sum(drops)


def sidebar_controls():
    buttons = ["mode", "speed", "sub", "more"]
    shortcuts = {"k": "capture", "a": "audio", "f5": "prefs"}
    r = run("sidebar controls", [
        step("open", files(fhd), 1.4),
        *[s for name in buttons for s in (step("button", name), snap(name))],
        *[s for key in shortcuts for s in (step("key", key), snap(key))],
        step("key", "f6", .8), step("button", "-200,63"), snap("switch"),
        step("button", "-56,63"), snap("recent"),
        step("list-copy", "测试"), step("button", "-56,63"), snap("named"),
        step("list-switch:recent"), step("button", "-26,116"), snap("removed"),
        step("list-delete:0"), step("list-rename", "不能改名"), snap("protected"),
        step("key", "f6"), step("ui:copy-pane", wait=1.3), snap("tiles")
    ])
    for label, menu in [(k, k) for k in buttons] + list(shortcuts.items()) + [
        ("switch", "lists"), ("recent", "manage"), ("named", "manage")
    ]:
        entry = r[label][1]
        assert entry["popup"]["cmd"] == "ui:menu:" + menu, (label, entry["popup"]["cmd"])
        assert entry["pause"] == "no"
    assert r["recent"][1]["covers"] == 1
    def commands(label):
        return [m[1] for m in r[label][1]["popup"]["items"]]
    assert commands("switch") == ["list-switch:recent"]
    assert "ui:list-delete" not in commands("recent") and "ui:list-clear" in commands("recent")
    assert "ui:list-delete" in commands("named") and "ui:list-clear" in commands("named")
    assert r["removed"][1]["history"] == [] and r["removed"][1]["covers"] == 0
    assert r["protected"][1]["listTitle"] == "最近观看"
    assert len(r["tiles"]) == 2


def shared_sidebar():
    r = run("shared list identity", [
        step("ui:list"), step("list-new", "一起看"),
        step("append", files(fhd, "test60.mp4"), 1.5),
        step("ui:new-window", wait=.5), op(2, "list-switch:1"),
        step("button","-56,63"), op(2, "list-sort:reverse"), step("ui:row-up"),
        step("right", "815,103"), snap("selected"),
        op(2, "list-sort:reverse"), step("ui:row-remove"), snap("removed"),
        op(2, "play:0", wait=1.2), snap("other"),
        step("list-delete:1"), snap("deleted"), snap("later", .3)
    ])
    assert r["selected"][1]["context"].endswith(fhd)
    assert r["removed"][1]["listCount"] == 1
    assert r["other"][2]["filename"] == "test60.mp4"
    for pane, name in [(1, fhd), (2, "test60.mp4")]:
        for label in ("other", "deleted", "later"):
            row = r[label][pane]
            assert row["filename"] == name and row["pause"] == "no"
        assert r["later"][pane]["listTitle"] == "最近观看"
        assert r["later"][pane]["frames"] > r["deleted"][pane]["frames"]


def unified_lists():
    r = run("unified playlists", [
        step("list-new", "旅行影集"), step("append", files(fhd,"test60.mp4"), 1.6),
        step("key","f6"), snap("playing"), step("clear:1"), snap("empty"),
        step("append",files("test60.mp4"),.6),snap("refilled"),
        step("list-delete:1"), snap("deleted"), step("clear:recent"),snap("cleared"),
        step("open",files(fhd),1.1),snap("opened"),
        step("list-copy","副本"),snap("copy"),step("list-switch:recent"),
        step("recent-remove",str(fixtures/fhd)),snap("removed"),
        step("list-switch:2"),snap("kept"),step("play:0",wait=1.1),snap("before"),
        step("list-delete:2"),snap("after"),
    ])
    assert r["empty"][1]["pause"] == "no" and r["empty"][1]["filename"] == fhd
    assert r["refilled"][1]["frames"] > r["playing"][1]["frames"]
    for label, title, count in [
        ("playing","旅行影集",2), ("empty","旅行影集",0), ("refilled","旅行影集",1),
        ("deleted","最近观看",1), ("cleared","最近观看",0), ("opened","最近观看",1),
        ("copy","副本",1), ("removed","最近观看",0), ("kept","副本",1), ("after","最近观看",1),
    ]:
        p = r[label][1]
        assert (p["listTitle"],p["listCount"]) == (title,count), label
        assert p["pause"] == "no" and p["filename"] == fhd, label
    assert r["after"][1]["frames"] > r["before"][1]["frames"]
    assert r["after"][1]["history"] == [fhd]


if args.only in (None, "lists"):
    sidebar_controls()
    unified_lists()
    shared_sidebar()
if args.only in (None, "gaps"):
    gaps()
if args.only in (None, "twenty"):
    twenty()
if args.only in (None, "seven"):
    seven()
if args.only in (None, "motion"):
    motion()
if args.only in (None, "ui"):
    controls()
    windows()
    playlist()
    audio()
if args.only in (None, "cycles"):
    cycles()
    lifecycle()
if args.only in (None, "performance"):
    for count, name, fps in [(1, fhd, 30), (4, fhd, 30), (2, "long4k.mp4", 24), (2, "test60.mp4", 60)]:
        performance(count, name, fps, (1920, 1080) if name == fhd else (3840, 2160))
print("PASS")
