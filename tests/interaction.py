"""Check real GPUI inputs and frame delivery while AppKit owns the event loop."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parents[1]
fixtures = root / "target/fixtures"
app = Path(sys.argv[1]).resolve()
background_lists = sys.argv[2:] == ["--background-lists"]
if background_lists and b"XPLAYER_BACKGROUND" not in app.read_bytes():
    raise SystemExit("Background mode required")
work = Path(tempfile.mkdtemp(prefix="interaction-", dir=root / "target"))
print(work, flush=True)


def step(cmd, arg="", wait=0.17):
    return dict(cmd=cmd, arg=arg, wait=wait)


def probe(label):
    return step("probe", label)


def play(*files):
    return step("open", json.dumps([str(fixtures / f) for f in files]), 1.3)


def run(name, steps, profile="data", popups=False):
    out = work / name
    out.mkdir()
    (out / "steps.json").write_text(json.dumps(steps))
    env = dict(os.environ, XPLAYER_DATA=str(work / profile),
               XPLAYER_TEST_FOREGROUND="1", XPLAYER_SMOKE_DIR=str(out), XPLAYER_NULL_AUDIO="1")
    if background_lists:
        env.pop("XPLAYER_TEST_FOREGROUND", None)
        env["XPLAYER_BACKGROUND"] = "1"
    if popups:
        env["XPLAYER_TEST_POPUPS"] = "1"
    with (out / "log").open("w") as log:
        subprocess.run([app], env=env, stdout=log, stderr=log, check=True,
                       timeout=20 + sum(s["wait"] for s in steps))
    if background_lists:
        assert not any(out.glob("*.png"))
    return {p.stem: json.loads(p.read_text()) for p in out.glob("*.json")
            if p.stem != "steps"}


def missed_frame():
    r = run("presentation", [
        play("fhd.mp4"), probe("before"),
        step("miss-frame", wait=1.3), probe("after"),
    ], "frames")
    delta = r["after"]["frames"] - r["before"]["frames"]
    print("Frames presented after missed callback", delta, flush=True)
    assert delta >= 30 and not r["after"]["pause"]


def windowed_toolbar():
    r = run("toolbar", [
        probe("empty"), play("电影 2.mkv"), probe("initial"),
        step("button", "open", 1.35), probe("opened"),
        step("key", "3", 0.5), probe("larger"),
        step("key", "1", 0.5), step("motion", "135,132", 3.4), probe("smaller"),
        step("button", "ui:list", 0.4), probe("list"),
        step("key", "f6", 0.4), probe("back"),
        step("button", "more", 1.3), probe("menu"),
    ], "toolbar-profile", True)
    assert all(s["header"] and s["footer"] and not s["full"] for s in r.values())
    assert r["opened"]["bounds"] == r["initial"]["bounds"]
    assert r["larger"]["bounds"] != r["smaller"]["bounds"]
    assert r["list"]["list"] and not r["back"]["list"]
    assert r["list"]["bounds"] == r["back"]["bounds"] == r["smaller"]["bounds"]
    assert r["menu"]["time"] > r["initial"]["time"] and not r["menu"]["pause"]
    logs = (work / "toolbar/log").read_text()
    assert re.findall(r"popup (\w+) ", logs) == ["open", "root"]
    print("PASS window toolbar, file picker, resize, playlist and more menu", flush=True)


def fullscreen():
    r = run("edges", [
        play("电影 2.mkv"), probe("initial"), step("key", "return", 0.5),
        step("motion", "200,200", 3.45), probe("hidden"),
        step("motion", "450,250"), probe("moved"),
        step("motion", "470,3"), probe("top"),
        step("motion", "-1,350", 0.42), probe("right"),
        step("motion", "-160,320"), probe("inside"),
        step("motion", "200,280", 0.42), probe("away"),
        step("motion", "164,-40", 3.35), probe("holding"),
        step("press", "340,-69"), step("drag", "550,-69", 3.25), probe("dragging"),
        step("release", "550,-69", 0.4), step("motion", "500,240"),
        step("pause", wait=3.4), probe("pausedHide"), step("motion", "500,300"), probe("pausedWake"),
        step("key", "esc", 0.6), probe("restored")
    ], "fullscreen")
    assert r["initial"]["header"] and r["restored"]["header"]
    assert not r["restored"]["full"] and not r["restored"]["list"]
    assert not r["hidden"]["footer"] and not r["hidden"]["header"]
    assert r["top"]["header"] and r["moved"]["footer"]
    # An inactive player must leave the other application's pointer alone.
    assert r["hidden"]["cursorHidden"] == r["hidden"]["keyActive"]
    assert not r["moved"]["cursorHidden"] and not r["restored"]["cursorHidden"]
    assert r["holding"]["footer"] and not r["holding"]["pause"]
    assert r["right"]["side"] == r["inside"]["side"] == 300
    assert r["away"]["side"] == 0 and not r["away"]["list"]
    views = [s for s in r.values() if s["full"]]
    assert len(views) == 10
    assert r["dragging"]["footer"]
    assert not r["pausedHide"]["footer"] and r["pausedWake"]["footer"]
    assert r["pausedWake"]["pause"] and r["pausedHide"]["pause"]
    assert len({s["viewport"].split("}, ")[-1] for s in views}) == 1
    assert all(not r[k]["pause"] for k in ("top", "right", "inside", "away", "holding", "dragging"))
    print("PASS full-screen chrome, reveal and fixed video size", flush=True)


def native_fullscreen():
    r = run("native", [
        step("setting:play"), play("电影 2.mkv"),
        step("jump:1", wait=0.7), probe("seek"),
        step("native-fullscreen", wait=1.25),
        step("motion", "440,230", 3.35), probe("hidden"),
        step("motion", "500,4"), probe("tools"),
        step("motion", "-1,350", 0.45), probe("list"),
        step("motion", "500,300", 0.4),
        step("press", "220,-69"), step("drag", "520,350"),
        step("release", "520,350", 3.45), probe("released"),
        step("key", "esc", 1.25), probe("restored"),
    ], "native-profile")
    assert r["seek"]["pause"] and abs(r["seek"]["time"] - 1) < 0.06
    assert abs(r["seek"]["displayed_time"] - r["seek"]["time"]) < 0.06
    assert r["hidden"]["full"] and not r["hidden"]["footer"]
    assert r["hidden"]["cursorHidden"] == r["hidden"]["keyActive"]
    assert r["tools"]["header"] and r["list"]["side"] == 300
    assert r["released"]["pause"] and not r["released"]["footer"]
    assert abs(r["released"]["displayed_time"] - r["released"]["time"]) < 0.06
    assert not r["restored"]["full"] and r["restored"]["header"]
    print("PASS macOS full screen, paused seeks and release outside the bar", flush=True)


def menus():
    steps = [play("电影 2.mkv")]
    popups = ["mode", "speed", "capture", "audio", "sub", "prefs", "more", "open"]
    for name in popups + ["mute", "ui:list"]:
        if name == "sub":
            steps.append(step("jump:1", wait=0.5))
        if name in ("audio", "capture", "prefs"):
            steps.extend([step("key", {"audio":"a","capture":"k","prefs":"f5"}[name], 1.2), probe(name)])
        else:
            steps.extend([step("button", name, 1.2), probe(name)])
    steps += [step("button", "pause"), probe("paused"),
              step("key", "f5", 1.2), probe("still")]
    r = run("menus", steps, "menus-profile", True)
    logs = (work / "menus/log").read_text()
    samples = re.findall(r"popup (\w+) (\d+)", logs)
    print("modal frames", samples, flush=True)
    assert [v for v, n in samples] == [
        "mode", "speed", "capture", "audio", "sub", "prefs", "more", "open", "prefs"
    ]
    assert all(int(n) >= 18 for v, n in samples[:-1]) and int(samples[-1][1]) <= 1
    assert all(not r[k]["pause"] for k in popups + ["mute", "ui:list"])
    assert r["mute"]["mute"] and r["ui:list"]["list"]
    assert r["paused"]["pause"] and r["still"]["pause"]
    assert abs(r["paused"]["time"] - r["still"]["time"]) < 0.06
    print("PASS toolbar clicks and pause preservation", flush=True)


def playlists():
    folder = work / "series"
    folder.mkdir()
    media = fixtures / "电影 2.mkv"
    # Use real video at each path so playback, seeking and resume all run.
    paths = [folder / ("第" + n + "集.mkv") for n in ["十", "二", "一", "十一", "九"]]
    for path in paths:
        os.link(media, path)
    batch = json.dumps(list(map(str, paths)))
    r = run("lists", [
        step("ui:list"), step("list-new", "追剧"), step("append", batch, 1.3), probe("sorted"),
        step("list-rename", "剧集 A"), step("list-sort:reverse"), probe("reverse"),
        step("list-sort:reverse"), step("pause"), step("jump:5", wait=0.6),
        step("list-new", "剧集 B"), step("append", batch, 0.5), probe("other"),
        step("play:0", wait=0.9), probe("firstB"), step("pause"), step("jump:8", wait=0.6),
        step("list-switch:1"), step("play:0", wait=0.9), probe("resumeA"),
        step("list-switch:2"), probe("browse"),
        step("list-sort:added"), probe("added"), step("list-sort:episode"),
        step("press", "800,100"), step("drag", "800,172"), step("release", "800,172"),
        probe("reordered"), step("list-rename", "剧集 A"), probe("duplicate"),
        step("list-switch:1"), step("pause"), step("jump:5", wait=0.5)
    ], "collections")

    def names(x):
        return [Path(s).name for s in x["entries"]]

    expected = [paths[i].name for i in [2, 1, 4, 0, 3]]
    assert names(r["sorted"]) == expected and r["sorted"]["active"] == 0
    assert names(r["reverse"]) == expected[::-1] and r["reverse"]["active"] == 4
    assert r["other"]["playing_list"] == 1 and r["other"]["viewing"] == 2 and r["other"]["pause"]
    assert r["firstB"]["time"] < 2 and r["firstB"]["playing_list"] == 2
    assert 5 <= r["resumeA"]["time"] < 7
    assert not r["browse"]["pause"] and r["browse"]["time"] > r["resumeA"]["time"]
    assert names(r["added"]) == [p.name for p in paths]
    assert names(r["reordered"]) == expected[1:3] + expected[:1] + expected[3:]
    assert r["reordered"]["sort"] == "manual" and r["duplicate"]["last_error"]
    r = run("restart", [
        probe("initial"), step("list-switch:2"), probe("loaded"), step("play:2", wait=1.1),
        probe("resumeB"), step("list-switch:1"), step("list-delete:1"), probe("deleted"),
        step("list-switch:2"), step("history-clear"), probe("cleared"), step("stop")
    ], "collections")
    assert r["initial"]["names"] == ["剧集 A", "剧集 B"]
    assert names(r["loaded"]) == expected[1:3] + expected[:1] + expected[3:]
    assert 8 <= r["resumeB"]["time"] < 10 and r["resumeB"]["title"] == expected[0]
    assert r["deleted"]["names"] == ["剧集 B"] and not r["deleted"]["pause"]
    assert len(r["cleared"]["entries"]) == 5 and all(p.is_file() for p in paths)
    data = json.loads((work / "collections/library.json").read_text())
    assert not data["positions"] and not data["playlists"][0]["positions"]
    print("PASS lists, drag, sorting, independent resume, restart, deletion", flush=True)


if __name__ == "__main__":
    if background_lists:
        playlists()
        raise SystemExit()
    missed_frame()
    playlists()
    windowed_toolbar()
    fullscreen()
    native_fullscreen()
    menus()
