"""Check a local application bundle for build-machine dependencies before handoff."""
import platform
import plistlib
import subprocess
import sys
from pathlib import Path

app = Path(sys.argv[1] if len(sys.argv)>1 else "dist/Xplayer.app")
contents = app/"Contents"
subprocess.run(["codesign","--verify","--strict","--deep",app],check=True)
info = plistlib.loads((contents/"Info.plist").read_bytes())
for field in ("CFBundleExecutable","CFBundleName","CFBundleDisplayName"):
    assert info[field]=="Xplayer",field
assert info["CFBundleIdentifier"]=="local.xplayer.player"
assert info["LSEnvironment"]["MallocSpaceEfficient"] == "1"
assert info["CFBundleIconFile"]=="Xplayer.icns"
assert (contents/"MacOS"/info["CFBundleExecutable"]).is_file()
assert (contents/"Resources"/info["CFBundleIconFile"]).read_bytes().startswith(b"icns")
files = [*(contents/"Frameworks").rglob("*.dylib"),*(contents/"MacOS").glob("*")]
for file in files:
    archs=subprocess.check_output(["lipo","-archs",file],text=True).split()
    assert platform.machine() in archs,(file,archs)
    libraries = subprocess.check_output(["otool","-L",file],text=True)
    for line in libraries.splitlines():
        if not line.startswith("\t"):
            continue
        dep = line.strip().split(" (compatibility")[0]
        if dep.startswith(("/usr/lib/","/System/")):
            continue
        prefixes = {"@loader_path":file.parent,"@executable_path":contents/"MacOS","@rpath":contents/"Frameworks"}
        name,_,suffix = dep.partition("/")
        assert name in prefixes,(file,dep)
        resolved = (prefixes[name]/suffix).resolve()
        assert resolved.is_file() and contents.resolve() in resolved.parents,(file,dep)
print("PASS",app,len(files),"binaries and libraries")

# Check the installed helper, not the development machine's ffmpeg on PATH.
helper = contents / "MacOS/ffmpeg"
for tool in [helper, contents / "MacOS/Xplayer"]:
    assert tool.stat().st_mode & 0o111, tool

def capabilities(binary, option):
    listing = subprocess.check_output([binary, "-hide_banner", "-" + option], text=True)
    if option == "protocols":
        return set(listing.split("Input:")[1].split("Output:")[0].split())
    if option == "hwaccels":
        return set(listing.splitlines()[1:]) - {""}
    return {name for line in listing.splitlines() if line.startswith(" ")
            and len(line.split()) >= 2 and line.split()[1] != "="
            for name in line.split()[1].split(",")}

required = {
    "encoders": {"libx264", "aac", "mjpeg", "gif"},
    "muxers": {"mp4", "ipod", "image2", "image2pipe", "gif"},
    "filters": {"scale", "pad", "crop", "fps", "tile", "aresample", "format", "transpose"},
    "hwaccels": {"videotoolbox"},
}
if len(sys.argv) > 2:
    reference = Path(sys.argv[2]) / "Contents/MacOS/ffmpeg"
    for option in ("demuxers", "decoders", "protocols", "hwaccels"):
        required[option] = capabilities(reference, option) | required.get(option, set())
for option, expected in required.items():
    actual = capabilities(helper, option)
    assert expected and not (expected - actual), (option, sorted(expected - actual))
    print("PASS", option, len(actual))
