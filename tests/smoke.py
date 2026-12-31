"""Run the actual app with generated media, isolated history, and a local HLS origin."""
import functools
import http.server
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import threading

Path = pathlib.Path
root = Path(__file__).resolve().parents[1]
fixtures = root / "target/fixtures"
app = Path(sys.argv[1]).resolve() if len(sys.argv)>1 else root / "dist/Xplayer.app/Contents/MacOS/Xplayer"
work = Path(tempfile.mkdtemp(prefix="playback-", dir=root / "target"))
print(work,flush=True)
shots = work / "exports"
movie, short, sound, broken = [str(fixtures / x) for x in ("电影 2.mkv","电影 10.mp4","sound.flac","corrupt.mkv")]
playlist = str(work / "电影 列表.dpl")

class Handler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass

server = http.server.ThreadingHTTPServer(("127.0.0.1",0),functools.partial(Handler,directory=str(fixtures)))
threading.Thread(target=server.serve_forever,daemon=True).start()
stream = f"http://127.0.0.1:{server.server_port}/stream.m3u8"

def step(cmd, arg=None, wait=0.16):
    d = dict(cmd=cmd,wait=wait)
    if arg is not None:
        d["arg"] = arg
    return d

def probe(label, snap=False):
    return dict(cmd="probe",arg=label,wait=0.12,snapshot=snap)

def play(*files, wait=0.85):
    return step("open",json.dumps(files),wait)

def execute(name, actions, audio=False):
    env = dict(os.environ, XPLAYER_DATA=str(work/"profile"),XPLAYER_SMOKE_DIR=str(work))
    if not audio:
        env["XPLAYER_NULL_AUDIO"]="1"
    seq = [step(s) if isinstance(s,str) else s for s in actions]
    (work/"steps.json").write_text(json.dumps(seq))
    with (work/(name+".log")).open("w") as logs:
        subprocess.run([app],env=env,stdout=logs,stderr=logs,timeout=30+sum(x["wait"] for x in seq),check=True)
    for action in seq:
        if action["cmd"]=="probe":
            key = action["arg"]
            d = json.loads((work/(key+".json")).read_text())
            print(key,d["phase"],round(d["time"],3),d["notice"],d["last_error"],flush=True)

execute("play",[
    probe("empty",True),step("setting:capture",str(shots)),
    play(movie,short,sound,wait=1.6),probe("motion",True),step("button","pause"),probe("paused"),
    step("button","ui:list"),step("scrub","0.32",0.96),probe("position",True),"leave",
    step("key","f",0.28),probe("forward"),step("key","d",0.5),probe("reverse"),
    step("key","c"),step("key","m"),step("key","p"),"star","prop:aid:2",step("key",","),
    step("subtitle",str(fixtures/"extra.srt")),"prop:secondary-sid:1",probe("tracks",True),
    "shot:subtitles","shot:video",step("eq:4","4"),"delta:audio-delay:0.1","delta:brightness:12",
    # A CPU filter can require an asynchronous switch from direct VideoToolbox.
    # Keep the early sample and verify the settled filter chain before toggling it off.
    "rotate:90","filter:vf:mirror:hflip",step("probe","filter_start",0.55),probe("effects",True),
    "filter:vf:mirror:hflip","eq","reset-color","reset-view",step("key","z"),"prop:sub-delay:0","prop:audio-delay:0",
    "prop:secondary-sid:no","prop:sid:1","jump:3",step("key","["),"jump:4.6",step("key","]"),probe("ab"),
    step("export:mp4",wait=1.2),probe("clip"),step("export:m4a",wait=0.65),probe("audio"),
    step("export:gif",wait=1.0),probe("gif"),step("export:jpg",wait=1.4),probe("sheet"),
    step("key","space",2.1),probe("loop"),"pause","ab-clear","prop:chapter:1",probe("chapter"),
    "list-switch:0",step("playlist-save",playlist),step("button","next",0.65),probe("next"),step("button","next",0.7),probe("sound",True),
    play(playlist,wait=1.0),"pause","jump:7.25",probe("before"),
])
execute("restore",[
    step("restore",wait=1.1),"pause",probe("resume"),
    play(broken),probe("broken",True),play(short,sound,wait=3.2),probe("advance"),
    step("url",stream,1.7),probe("hls",True),
    step("button","ui:list",0.4),probe("hls_list",True),step("button","ui:list"),
    play(movie,short,sound),"list-switch:0","play:1","play:0",step("play:2",wait=0.7),probe("rapid"),
    "list-switch:0","clear",probe("clear"),
])
execute("video",[
    play(str(fixtures/"uhd.mp4"),wait=2.5),probe("uhd",True),
    play(str(fixtures/"sample.webm"),wait=1.4),probe("webm"),
    "setting:play",play(movie,short,sound,wait=1.0),probe("autopause"),"setting:play",
    "list-switch:0","move:2,0",probe("moved"),"remove:0",probe("removed"),"ui:list","ui:list",
    "prop:video-crop:480x270+4+4","prop:video-aspect-override:4:3",probe("crop"),
    "reset-view","setting:hw","pause",step("info",wait=0.7),probe("software",True),
    "setting:hw","info",step("key","return",1.3),probe("fullscreen",True),step("key","esc",1.3),probe("window"),
    "history-clear",probe("history"),"stop",probe("stopped"),
    play(movie),"record",step("probe","recording",1.5),step("record",wait=1.0),probe("recorded"),
    "filter:vf:noise:hqdn3d","filter:vf:sharp:unsharp","filter:vf:gray:lavfi=[hue=s=0]",
    "filter:vf:stereo:lavfi=[stereo3d=sbsl:arcd]","filter:af:norm:lavfi=[dynaudnorm=f=100:g=5]",
    "prop:audio-channels:stereo",probe("filters"),"shot:window",probe("windowshot"),
    step("bind","j=space"),step("key","j"),probe("binding"),"bindings-reset",
    "list-switch:0","clear","history-clear",
])
formats = ["sample.mov","legacy.avi","sample.ts","av1.mp4","audio-mp3.mp3","audio-wav.wav","audio-m4a.m4a"]
execute("formats", [action for name in formats
                    for action in (play(str(fixtures/name),wait=1.0),probe(name))])
execute("device",["volume:0",play(sound,wait=1.1),probe("coreaudio")],audio=True)
server.shutdown()
print("Outputs",sorted(f.suffix for f in shots.iterdir()))


from verify import check
check(work)
