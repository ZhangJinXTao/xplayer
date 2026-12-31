#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
mkdir -p target/fixtures
cd target/fixtures
cat > chapters.txt <<'END'
;FFMETADATA1
[CHAPTER]
TIMEBASE=1/1000
START=0
END=9000
title=Chapter A
[CHAPTER]
TIMEBASE=1/1000
START=9000
END=18000
title=Chapter B
END
cat > '电影 2.zh.srt' <<'END'
1
00:00:00,010 --> 00:00:08,500
第一幕 · 字幕测试

2
00:00:09,000 --> 00:00:17,900
第二幕 · 测试成功
END
cat > 'extra.srt' <<'END'
1
00:00:00,000 --> 00:00:17,990
English Test
END
ffmpeg -v error -y -f lavfi -i testsrc2=size=640x360:rate=30:duration=18 \
 -f lavfi -i sine=frequency=440:duration=18:sample_rate=48000 \
 -f lavfi -i anullsrc=r=44100:cl=stereo:d=18 -i chapters.txt \
 -map 0:v -map 1:a -map 2:a -map_chapters 3 -metadata:s:a:0 language=eng -metadata:s:a:1 language=zho \
 -c:v libx264 -preset veryfast -g 30 -threads 3 -c:a aac '电影 2.mkv'
ffmpeg -v error -y -i '电影 2.mkv' -map 0:v -map 0:a:1 -map_chapters -1 -t 2 -c copy '电影 10.mp4'
ffmpeg -v error -y -i '电影 2.mkv' -map 0:a:1 -map_chapters -1 -c:a flac sound.flac
printf 'invalid media' > corrupt.mkv
ffmpeg -v error -y -i '电影 2.mkv' -c copy -map 0:v -map 0:a:1 -hls_time 2 -hls_list_size 0 stream.m3u8
ffmpeg -v error -y -f lavfi -i testsrc2=size=3840x2160:rate=24:duration=5 \
 -c:v libx265 -pix_fmt yuv420p10le -preset ultrafast -x265-params pools=3:log-level=error:frame-threads=2 -tag:v hvc1 uhd.mp4
ffmpeg -v error -y -i '电影 2.mkv' -map 0:v -map 0:a:1 -t 4 -map_chapters -1 -c:v libvpx-vp9 -speed 8 -threads 2 -c:a libopus sample.webm
# Short high-resolution benchmarks plus software-decoded and audio-only cases.
ffmpeg -v error -y -f lavfi -i testsrc2=size=1920x1080:rate=30:duration=12 -i sound.flac -t 12 \
 -threads 3 -c:v libx264 -preset veryfast -g 30 -pix_fmt yuv420p -c:a aac fhd.mp4
ffmpeg -v error -y -stream_loop 2 -i uhd.mp4 -c copy -tag:v hvc1 long4k.mp4
ffmpeg -v error -y -i fhd.mp4 -t 4 -c copy sample.mov
ffmpeg -v error -y -i fhd.mp4 -t 4 -c copy sample.ts
ffmpeg -v error -y -i '电影 2.mkv' -t 4 -threads 2 -c:v mpeg4 -c:a libmp3lame legacy.avi
ffmpeg -v error -y -i '电影 2.mkv' -t 4 -c:v libsvtav1 -preset 12 -svtav1-params lp=2 -c:a aac av1.mp4
ffmpeg -v error -y -i sound.flac -t 4 audio-mp3.mp3 -t 4 audio-wav.wav -t 4 audio-m4a.m4a
# Use the same 360 distinct presentation timestamps at 2.5x the original cadence.
ffmpeg -v error -y -itsscale 0.4 -i long4k.mp4 -c copy -tag:v hvc1 \
 -bsf:v hevc_metadata=tick_rate=60/1 -video_track_timescale 60000 test60.mp4

# Seven separate files to check recent history and aspect-aware layout.
mkdir -p seven
(
    cd seven
    ffmpeg -nostdin -v error -y -i ../fhd.mp4 -vf transpose=1 -c:v libx264 -preset veryfast -crf 19 -threads 3 -c:a copy portrait.mp4
    for i in 0 1 2 3 4 5 6; do
        src=portrait.mp4
        if [[ "$i" = 1 || "$i" = 6 ]]; then src=../fhd.mp4; fi
        ffmpeg -nostdin -v error -y -stream_loop 3 -i "$src" -ss "$i" -t 36 -c copy "$i.mp4"
    done
)

# A five second time gap, with no intervening video samples.
ffmpeg -nostdin -v error -y -f lavfi -i testsrc2=s=320x180:r=30:d=8 \
    -vf "setpts=PTS+gte(T\\,1.5)*5/TB" -fps_mode vfr -c:v libx264 -threads 2 -bf 0 hold.mp4
