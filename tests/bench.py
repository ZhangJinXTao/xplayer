"""Compare signed player binaries with identical local clips using Darwin per-process counters."""
import ctypes
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import time

root = Path(__file__).resolve().parents[1]
fixtures = root / "target/fixtures"
app = Path(sys.argv[1]).resolve()
work = Path(tempfile.mkdtemp(prefix="perf-", dir=root / "target"))
print(work, flush=True)
commands = []
phases = []

def segment(label, duration, cmd=None, arg=None):
    if cmd:
        commands.append(dict(cmd=cmd, wait=1.4, **({"arg":arg} if arg is not None else {})))
    commands.extend([dict(cmd="probe",arg=label+suffix,wait=delay)
                     for suffix,delay in [("-start",duration),("-end",0.12)]])
    phases.append(label)

switches = "--switches" in sys.argv[2:]
if not switches:
    segment("idle", 3)
    segment("1080p", 5, "open", json.dumps([str(fixtures/"fhd.mp4")]))
    segment("pause", 3, "pause")
    segment("4k", 6, "open", json.dumps([str(fixtures/"long4k.mp4")]))
    segment("pause4k", 3, "pause")
    segment("audio", 3, "open", json.dumps([str(fixtures/"sound.flac")]))
    segment("stop", 3, "stop")
if switches or "--stress" in sys.argv[2:]:
    for i in range(8 if switches else 3):
        segment(f"60fps-{i}", 1.65 if switches else 3.5, "open", json.dumps([str(fixtures/"test60.mp4")]))
        segment(f"stop-{i}", 1.35 if switches else 1.4, "stop")
(work/"steps.json").write_text(json.dumps(commands))
lib = ctypes.CDLL(None)
timebase = (ctypes.c_uint32*2)()
assert lib.mach_timebase_info(ctypes.byref(timebase)) == 0
ns = timebase[0]/timebase[1]
usage = (ctypes.c_uint64*12)()  # rusage_info_v0 from sys/resource.h
env = dict(os.environ)
for prefix in ["EMBER", "XPLAYER"]:
    env[prefix+"_DATA"]=str(work/"data")
    env[prefix+"_SMOKE_DIR"]=str(work)
    env[prefix+"_NULL_AUDIO"]="1"
with (work/"app.log").open("w") as logs:
    proc = subprocess.Popen([app],env=env,stdout=logs,stderr=logs)
    deadline = time.monotonic()+80
    samples = []
    try:
        while proc.poll() is None:
            if time.monotonic()>deadline:
                raise TimeoutError(work)
            if lib.proc_pid_rusage(proc.pid,0,ctypes.byref(usage))==0:
                samples.append((time.time(),(usage[2]+usage[3])*ns/1e9,usage[9]/2**20,usage[8]/2**20))
            time.sleep(0.04)
    finally:
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=5)
assert proc.returncode==0,work/"app.log"
(work/"samples.json").write_text(json.dumps(samples))
result={}
for phase in phases:
    paths = [work/(phase+s+".json") for s in ("-start","-end")]
    start,end=[p.stat().st_mtime for p in paths]
    a,b=[json.loads(p.read_text()) for p in paths]
    # Exclude the marker commands themselves and their menu queries.
    rows=[r for r in samples if start+0.2<r[0]<end-0.1]
    assert len(rows)>20,(phase,len(rows))
    elapsed=rows[-1][0]-rows[0][0]
    progress=b["time"]-a["time"]
    expected_phase="empty" if phase=="idle" or phase.startswith("stop") else "music" if phase=="audio" else "video"
    assert b["phase"]==expected_phase,(phase,b)
    if phase in ["1080p","4k","audio"] or phase.startswith("60fps"):
        assert abs(progress-(end-start))<0.35,(phase,progress)
    elif phase.startswith("pause"):
        assert b["pause"] and abs(progress)<0.05
    if phase in ["1080p", "4k"] or phase.startswith("60fps"):
        expected={"1080p":30,"4k":24}.get(phase,60)*(end-start)
        assert b["frames"]-a["frames"]>expected*0.85,(phase,"too few frames")
        if "visible" in b:
            assert b["visible"] and b["hwdec-current"]=="videotoolbox"
    if expected_phase!="video" and "surface" in b:
        assert not b["surface"],phase
    if "activity" in b:
        assert bool(b["activity"]) == (expected_phase=="video" and not b["pause"]), phase
    result[phase]=dict(unoccluded=b.get("unoccluded"),cpu=round(100*(rows[-1][1]-rows[0][1])/elapsed,2),
        footprint=round(statistics.median(r[2] for r in rows),1),
        peak=round(max(r[2] for r in rows),1),
        rss=round(statistics.median(r[3] for r in rows),1),
        startup_dropped=int(a["frame-drop-count"] or 0),
        dropped=int(b["frame-drop-count"] or 0)-int(a["frame-drop-count"] or 0),
        frames=b["frames"]-a["frames"],decoder=b["hwdec-current"])
    print(phase,result[phase],flush=True)
(work/"result.json").write_text(json.dumps(result,indent=2))

# Keep raw results even when accepting the build would be unsafe.
if "--strict" in sys.argv[2:]:
    for phase, row in result.items():
        a = json.loads((work / (phase + "-start.json")).read_text())
        assert a["unoccluded"] and row["unoccluded"], (phase, "window occluded")
        if phase in ("1080p", "4k") or phase.startswith("60fps"):
            assert row["dropped"] == 0, (phase, row)
