"""Check recorded states and decode the artifacts independently of the player."""
import json
import subprocess
import sys
from pathlib import Path

def check(work):
    def state(key):
        return json.loads((work / (key+".json")).read_text())
    def inspect(p):
        result = subprocess.check_output(["ffprobe", "-v", "error", "-of", "json", "-show_entries",
            "stream=codec_name,width,height:format=duration", p])
        return json.loads(result)
    def pixels(p):
        return subprocess.check_output(["ffmpeg", "-v", "error", "-i", p, "-frames:v", "1",
            "-vf", "scale=80:45", "-pix_fmt", "gray", "-f", "rawvideo", "-"])
    motion = state("motion")
    assert not state("empty")["surface"] and not state("sound")["surface"] and not state("stopped")["surface"]
    assert motion["visible"] and state("position")["visible"]
    assert "{1000, " in motion["viewport"] and "{700, " in state("position")["viewport"]
    sidebar = state("hls_list")
    assert sidebar["list"] and sidebar["header"] and not sidebar["full"]
    assert sidebar["bounds"] == state("hls")["bounds"] and "{700, " in sidebar["viewport"]
    assert sidebar["time"] > state("hls")["time"] and not sidebar["pause"]
    assert motion["phase"]=="video" and motion["video-format"]=="h264"
    assert motion["frames"]>10 and motion["time"]>0.25 and motion["chapters"]=="2"
    assert motion["hwdec-current"].startswith("videotoolbox") and "第一幕" in motion["sub-text"]
    assert state("paused")["pause"] and state("position")["list"]
    position = state("position")
    assert abs(position["time"]/position["duration"] - 0.32) < 0.01
    assert position["preview"], "No seek preview"
    assert abs(state("forward")["time"] - position["time"] - 1/30)<0.002
    assert abs(state("reverse")["time"] - position["time"])<0.002
    tracks = state("tracks")
    assert tracks["aid"]=="2" and tracks["sid"]=="2" and tracks["secondary-sid"]=="1"
    assert tracks["mute"] and tracks["speed"]==1.1 and float(tracks["sub-delay"])==0.5
    assert tracks["marks"] and tracks["audio-params/samplerate"]=="44100"
    if (work / "filter_start.json").exists():
        start=state("filter_start")
        assert start["pause"] and not start["last_error"]
        assert abs(start["time"]-state("effects")["time"]) < 0.06
    effects=state("effects")
    assert effects["hwdec-current"]=="videotoolbox-copy"
    assert state("ab")["hwdec-current"]=="videotoolbox"
    assert "xplayer_eq" in effects["af"] and "hflip" in effects["vf"]
    assert float(effects["brightness"])==12 and effects["video-rotate"]=="90" and float(effects["audio-delay"])==0.1
    assert not state("ab")["af"] and not state("ab")["vf"]
    assert state("ab")["a"]==3 and abs(state("ab")["b"]-4.6)<0.05
    assert 2.98<=state("loop")["time"]<=4.65 and not state("loop")["pause"]
    assert state("chapter")["chapter"]=="1" and abs(state("chapter")["time"]-9)<0.06
    assert state("next")["active"]==1 and state("sound")["phase"]=="music"
    assert state("resume")["count"]==3 and 0<=state("resume")["time"]-state("before")["time"]<1.25
    assert state("resume")["marks"]==tracks["marks"] and state("resume")["title"]=="电影 2.mkv"
    assert state("broken")["phase"]=="failed" and not state("broken")["notice"]
    assert state("advance")["active"]==1 and state("advance")["phase"]=="music"
    assert state("hls")["phase"]=="video" and state("hls")["time"]>0.2
    assert state("rapid")["active"]==2 and state("rapid")["title"]=="sound.flac"
    assert state("clear")["count"]==0
    assert state("coreaudio")["current-ao"]=="coreaudio" and state("coreaudio")["audio-codec-name"]=="flac"
    uhd=state("uhd")
    assert uhd["video-format"]=="hevc" and uhd["dim"]==[3840,2160] and uhd["time"]>0.4
    assert state("webm")["video-format"]=="vp9" and state("webm")["audio-codec-name"]=="opus"
    for name, video in [("sample.mov","h264"),("legacy.avi","mpeg4"),("sample.ts","h264"),("av1.mp4","av1")]:
        s = state(name)
        assert s["video-format"]==video and s["time"]>0.1 and s["visible"], name
    for name, codec in [("audio-mp3.mp3","mp3"),("audio-wav.wav","pcm_s16le"),("audio-m4a.m4a","aac")]:
        s = state(name)
        assert s["audio-codec-name"]==codec and s["time"]>0.1 and not s["surface"], name
    assert state("autopause")["pause"] and state("autopause")["phase"]=="video"
    assert state("moved")["active"]==2 and state("removed")["active"]==1
    assert state("removed")["title"]==state("autopause")["title"]
    assert state("crop")["video-crop"].startswith("480x270")
    assert state("software")["hwdec-current"] in ("no","") and state("software")["detail"]
    assert state("fullscreen")["full"] and not state("window")["full"]
    assert state("fullscreen")["bounds"]==state("fullscreen")["display"]
    assert state("window")["bounds"]==state("software")["bounds"]
    assert not state("history")["recent"] and state("stopped")["phase"]=="empty"
    for key in ["motion","position","tracks","uhd","hls"]:
        frame=pixels(work/(key+"-gl.png"))
        assert len(frame)==3600 and max(frame)-min(frame)>125, key
    for state_file in work.glob("*.json"):
        d=json.loads(state_file.read_text())
        if isinstance(d,dict) and state_file.name!="broken.json":
            assert not d.get("last_error"),(state_file.name,d["last_error"])
    shots=work/"exports"
    assert state("recording")["record"] and not state("recorded")["record"]
    assert state("binding")["pause"]
    for vf in ("hqdn3d","unsharp","hue","stereo3d"):
        assert vf in state("filters")["vf"]
    assert state("filters")["hwdec-current"]=="videotoolbox-copy"
    assert "dynaudnorm" in state("filters")["af"]
    recording=next(shots.glob("*.mkv"))
    assert float(inspect(recording)["format"]["duration"])>1
    subprocess.run(["ffmpeg","-v","error","-xerror","-i",recording,"-f","null","-"],check=True)
    window=[p for p in shots.glob("*.png") if inspect(p)["streams"][0]["width"]!=640]
    assert len(window)==1
    pngs=[p for p in shots.glob("*.png") if p not in window]
    assert len(pngs)==2 and pixels(pngs[0])!=pixels(pngs[1])
    for ext,codec in [("mp4","h264"),("m4a","aac"),("gif","gif"),("jpg","mjpeg")]:
        result=inspect(next(shots.glob("*."+ext)))
        assert result["streams"][0]["codec_name"]==codec
        if ext in ("mp4","m4a"):
            sample_rate=subprocess.check_output(["ffprobe","-v","error","-select_streams","a:0","-show_entries","stream=sample_rate","-of","csv=p=0",next(shots.glob("*."+ext))],text=True)
            assert sample_rate.strip()=="44100"
        if ext=="jpg":
            assert result["streams"][0]["width"]==1300
        else:
            assert abs(float(result["format"]["duration"])-1.6)<0.12
    print("PASS",work.name,len(list(work.glob("*.json")))-1,"probes")
    for s in (motion,uhd):
        print(s["video-format"],s["dim"],s["hwdec-current"],s["time"],"dropped",s["frame-drop-count"])

if __name__=="__main__":
    check(Path(sys.argv[1]))
