"""Package the exporter with its own FFmpeg ABI and private, relative dependencies."""
import pathlib as paths
import plistlib
import re
import shutil
import subprocess
import sys

contents = paths.Path(sys.argv[1])
export = contents / "Frameworks" / "Export"
export.mkdir(parents=True, exist_ok=True)
bundled = {}

def pack(src, dest, binary=False):
    src = src.resolve()
    if dest in bundled:
        assert bundled[dest] == src
        return
    bundled[dest] = src
    shutil.copyfile(src, dest)
    dest.chmod(0o755)
    args = [] if binary else ["-id", "@loader_path/" + dest.name]
    for line in subprocess.check_output(["otool", "-L", str(src)], text=True).splitlines()[1:]:
        dep = paths.Path(line.split(" (compatibility")[0].strip())
        if str(dep).startswith(("/usr/lib/", "/System/")) or dep.resolve() == src:
            continue
        if not dep.is_absolute():
            raise RuntimeError(f"Unexpected dependency {dep} in {src}")
        pack(dep, export / dep.name)
        prefix = "@loader_path/../Frameworks/Export/" if binary else "@loader_path/"
        args.extend(["-change", str(dep), prefix + dep.name])
    subprocess.run(["install_name_tool", *args, dest], check=True)
    if not binary:
        subprocess.run(["strip", "-x", dest], check=True)
    subprocess.run(["codesign", "--force", "--sign", "-", dest], check=True)

pack(paths.Path("target/exporter/ffmpeg"), contents / "MacOS" / "ffmpeg", True)
extensions = re.search(r'MEDIA:\s*&str\s*=\s*"([^"]+)"', paths.Path("src/library.rs").read_text()).group(1).split()
document = {
    "CFBundleTypeName": "Media and playlists",
    "CFBundleTypeExtensions": extensions + "srt vtt ass ssa sub idx smi sup lrc".split(),
    "CFBundleTypeRole": "Viewer", "LSHandlerRank": "Alternate"
}
with (contents / "Info.plist").open("wb") as f:
    plistlib.dump({
        "CFBundleExecutable": "Xplayer", "CFBundleDisplayName": "Xplayer", "CFBundleName": "Xplayer",
        "CFBundleIdentifier": "local.xplayer.player", "CFBundleVersion": "9",
        "CFBundleShortVersionString": "0.7.0", "CFBundlePackageType": "APPL",
        "CFBundleDevelopmentRegion": "zh_CN", "CFBundleIconFile": "Xplayer.icns",
        "NSPrincipalClass": "NSApplication", "NSHighResolutionCapable": True,
        "LSMinimumSystemVersion": "14.0", "LSApplicationCategoryType": "public.app-category.video",
        "CFBundleDocumentTypes": [document],
        "LSEnvironment": {"MallocSpaceEfficient": "1"},
    }, f)

def chunk(code, data):
    return code.encode("ascii") + (len(data) + 8).to_bytes(4, "big") + data

icons = bytearray()
for i, code in enumerate(("icp4", "ic11", "icp5", "ic12", "ic07", "ic13", "ic08", "ic14", "ic09", "ic10")):
    size = (16, 32, 128, 256, 512)[i // 2]
    suffix = "@2x" if i % 2 else ""
    icons.extend(chunk(code, paths.Path(f"target/Xplayer.iconset/icon_{size}x{size}{suffix}.png").read_bytes()))
(contents / "Resources" / "Xplayer.icns").write_bytes(chunk("icns", icons))
