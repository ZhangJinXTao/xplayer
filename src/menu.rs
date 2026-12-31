use crate::{library::*, player::*, playlist::Order};
use serde_json::{Value, json};
fn choice<T: AsRef<str>>(label: T, id: impl AsRef<str>, active: bool) -> Value {
    json!([label.as_ref(), id.as_ref(), active])
}
fn item(label: &str, id: &str) -> Value {
    choice(label, id, false)
}
fn sub(label: &str, entries: Vec<Value>) -> Value {
    json!([label, entries])
}
fn sep() -> Value {
    json!(["-", ""])
}
impl Player {
    fn tracks(&self, k: &str) -> Vec<Value> {
        let kind = match k {
            "vid" => "video",
            "aid" => "audio",
            _ => "sub",
        };
        let current = self.mp.get(k);
        let mut list = vec![choice("关闭", format!("prop:{k}:no"), current == "no")];
        for i in 0..self.mp.num("track-list/count") as usize {
            let get = |s: &str| self.mp.get(&format!("track-list/{i}/{s}"));
            if get("type") != kind {
                continue;
            }
            let id = get("id");
            let label = format!(
                "#{}   {}  {}  {}",
                id,
                get("lang"),
                get("title"),
                get("codec")
            );
            list.push(choice(
                label.trim(),
                format!("prop:{k}:{id}"),
                current == id,
            ));
        }
        list
    }
    fn choices(&self, k: &str, options: &[(&str, &str)]) -> Vec<Value> {
        let current = self.mp.get(k);
        options
            .iter()
            .map(|(name, v)| {
                let active = if k == "video-aspect-override" {
                    let ratio = if *v == "no" {
                        -2.
                    } else if let Some((a, b)) = v.split_once(':') {
                        a.parse::<f64>().unwrap_or_default() / b.parse::<f64>().unwrap_or(1.)
                    } else {
                        v.parse().unwrap_or_default()
                    };
                    (current.parse::<f64>().unwrap_or(-2.) - ratio).abs() < 0.00001
                } else {
                    current == *v
                };
                choice(name, format!("prop:{k}:{v}"), active)
            })
            .collect()
    }
    fn bookmarks(&self) -> Vec<Value> {
        let mut marks = vec![
            item("添加书签     P", "mark"),
            item("添加命名书签…", "ui:mark"),
            item("清除当前文件的书签", "unmark"),
        ];
        if let Some(entries) = self.lib.marks.get(self.path()) {
            let mut remove = vec![];
            marks.push(sep());
            for (i, pt) in entries.iter().enumerate() {
                let label = format!("{}     {}", clock(pt.pos), pt.label);
                marks.push(item(&label, &format!("jump:{}", pt.pos)));
                remove.push(item(&label, &format!("unmark:{i}")));
            }
            if !remove.is_empty() {
                marks.push(sub("删除书签", remove))
            }
        }
        marks.push(sep());
        marks.push(item("上一章节", "chapter:-1"));
        marks.push(item("下一章节", "chapter:1"));
        for i in 0..self.mp.num("chapter-list/count") as usize {
            let p = format!("chapter-list/{i}");
            let label = format!(
                "{}    {}",
                clock(self.mp.num(&format!("{p}/time"))),
                self.mp.get(&format!("{p}/title"))
            );
            marks.push(choice(
                label,
                format!("prop:chapter:{i}"),
                self.mp.num("chapter") == i as f64,
            ));
        }
        marks
    }
    pub fn menu(&self, k: &str) -> Value {
        let l = &self.lib;
        let m = &self.mp;
        let f = |name: &str, id: &str| {
            choice(
                name,
                id,
                self.filters.contains(id.split(':').nth(2).unwrap_or("")),
            )
        };
        let group = |name: &str, tag: &str| sub(name, self.menu(tag).as_array().unwrap().clone());
        let result = match k {
            "recent" | "favorites" => {
                let mut v = vec![];
                for (i, path) in (if k == "recent" {
                    &l.recent
                } else {
                    &l.favorites
                })
                .iter()
                .enumerate()
                {
                    v.push(item(
                        &basename(path),
                        &format!("{}:{i}", if k == "recent" { "recent" } else { "favorite" }),
                    ));
                }
                if v.is_empty() {
                    v.push(item("暂无记录", ""))
                }
                if k == "recent" {
                    v.push(sep());
                    v.push(item("清空观看记录…", "ui:list-history"))
                }
                v
            }
            "lists" => {
                let mut entries = vec![choice(
                    format!("最近观看    {}", l.recent.len()),
                    "list-switch:recent",
                    l.is_recent(),
                )];
                for p in &l.playlists {
                    entries.push(choice(
                        format!("{}    {}", p.title(), p.items.len()),
                        format!("list-switch:{}", p.id),
                        p.id == l.viewing,
                    ));
                }
                entries
            }
            "manage" => {
                let mut entries = vec![];
                if l.viewing != 0 {
                    entries.push(item("重命名…", "ui:list-rename"));
                }
                entries.extend([
                    item("另存为新列表…", "ui:list-copy"),
                    item("导出播放列表…", "ui:save"),
                ]);
                if !l.is_recent() && l.sidebar_count() > 1 {
                    entries.extend([
                        sep(),
                        item("上移选中条目", "ui:row-up"),
                        item("下移选中条目", "ui:row-down"),
                    ]);
                }
                if l.sidebar_count() > 0 || l.viewing != 0 {
                    entries.push(sep());
                }
                if l.sidebar_count() > 0 {
                    entries.push(item(
                        if l.is_recent() {
                            "清空观看记录…"
                        } else {
                            "清空列表内容…"
                        },
                        "ui:list-clear",
                    ));
                }
                if l.viewing != 0 {
                    entries.push(item("删除播放列表…", "ui:list-delete"));
                }
                entries
            }
            "sort" => {
                let q = l.viewed();
                vec![
                    choice(
                        "按剧集自动排序",
                        "list-sort:episode",
                        q.order == Order::Episode,
                    ),
                    choice("按文件名", "list-sort:name", q.order == Order::Name),
                    choice("按添加时间", "list-sort:added", q.order == Order::Added),
                    choice("手动排列", "list-sort:manual", q.order == Order::Manual),
                    sep(),
                    choice(
                        if q.order == Order::Manual {
                            "反转顺序"
                        } else {
                            "倒序"
                        },
                        "list-sort:reverse",
                        q.descending && q.order != Order::Manual,
                    ),
                ]
            }
            "pane-row" => {
                let mut entries = vec![
                    item("新开画面", "ui:row-pane"),
                    item("新开窗口", "ui:row-window"),
                    sep(),
                    item("在当前画面播放", "ui:row-play"),
                    sep(),
                ];
                if l.is_recent() {
                    entries.push(item("移除此条记录", "ui:forget"));
                } else {
                    entries.extend([
                        item("上移", "ui:row-up"),
                        item("下移", "ui:row-down"),
                        item("从列表移除", "ui:row-remove"),
                    ]);
                }
                entries
            }
            "file" => vec![
                item("新建空窗     ⌘N", "ui:new-window"),
                item("新开画面…     ⇧⌘N", "ui:panes"),
                sep(),
                item("打开文件…     ⌘O", "ui:open"),
                item("打开文件夹…     ⇧⌘O", "ui:directory"),
                item("打开网址…     ⌘U", "ui:url"),
                item("打开光盘目录…", "ui:disc"),
                group("最近播放", "recent"),
                choice(
                    "收藏当前媒体",
                    "star",
                    l.favorites.iter().any(|s| s == self.path()),
                ),
                group("个人收藏", "favorites"),
                sep(),
                group("切换播放列表", "lists"),
                item("新建播放列表…", "ui:list-new"),
                item("管理当前列表…", "ui:menu:manage"),
                item("查看当前临时队列", "ui:queue"),
                item("添加到列表…", "ui:append"),
                item("加载同目录文件", "ui:folder"),
                item("恢复上次播放列表", "restore"),
                sep(),
                item("在 Finder 中显示", "ui:reveal"),
                item("关闭媒体     F4", "stop"),
            ],
            "mode" => MODES
                .iter()
                .enumerate()
                .map(|(i, n)| choice(n, format!("mode:{i}"), l.mode as usize == i))
                .collect(),
            "ab" => vec![
                item("设置起点 A     [", "ab-a"),
                item("设置终点 B     ]", "ab-b"),
                item("解除区间循环     \\", "ab-clear"),
                sep(),
                item("导出区间为 MP4", "export:mp4"),
                item("导出区间为 GIF", "export:gif"),
                item("导出区间音频", "export:m4a"),
            ],
            "marks" => self.bookmarks(),
            "speed" => {
                let mut v = vec![
                    item("减速 0.1×     X", "speed-delta:-0.1"),
                    item("加速 0.1×     C", "speed-delta:0.1"),
                    item("原速     Z", "speed:1"),
                    item("自定义速度…", "ui:speed"),
                    sep(),
                ];
                for x in [0.25, 0.5, 0.75, 1., 1.25, 1.5, 1.75, 2., 3., 4., 8., 16.] {
                    v.push(choice(format!("{x}×"), format!("speed:{x}"), l.speed == x))
                }
                v
            }
            "playback" => vec![
                item("播放 / 暂停     空格", "pause"),
                item("上一个     PgUp", "prev"),
                item("下一个     PgDn", "next"),
                item("精确定位…     G", "ui:jump"),
                item("上一帧     D", "step:-1"),
                item("下一帧     F", "step:1"),
                sep(),
                group("播放速度", "speed"),
                group("播放模式", "mode"),
                group("A–B 区间循环     B", "ab"),
                group("章节与书签     H", "marks"),
                sub(
                    "播放结束后",
                    vec![
                        choice("按播放模式继续", "end:0", self.end_action == 0),
                        choice("当前文件结束时暂停", "end:1", self.end_action == 1),
                        choice("当前文件结束时退出", "end:2", self.end_action == 2),
                    ],
                ),
                sub(
                    "定时暂停",
                    vec![
                        item("15 分钟", "sleep:15"),
                        item("30 分钟", "sleep:30"),
                        item("60 分钟", "sleep:60"),
                        item("90 分钟", "sleep:90"),
                        item("取消定时", "sleep:0"),
                    ],
                ),
            ],
            "capture" => vec![
                item("截取原始画面     ⌃E", "shot:video"),
                item("截图含字幕     ⌘E", "shot:subtitles"),
                item("截取窗口画面", "shot:window"),
                item("生成 4 × 4 缩略图", "export:jpg"),
                choice(
                    if self.record {
                        "停止录制"
                    } else {
                        "录制当前媒体流为 MKV"
                    },
                    "record",
                    self.record,
                ),
                group("导出 A–B 区间", "ab"),
                sep(),
                item("选择保存目录…", "ui:capture"),
                item("显示保存目录", "ui:captures"),
            ],
            "video" => vec![
                sub("视频轨道", self.tracks("vid")),
                sub(
                    "宽高比",
                    self.choices(
                        "video-aspect-override",
                        &[
                            ("原始比例", "no"),
                            ("16:9", "16:9"),
                            ("4:3", "4:3"),
                            ("16:10", "16:10"),
                            ("2.35:1", "2.35"),
                            ("1:1", "1:1"),
                            ("9:16", "9:16"),
                        ],
                    ),
                ),
                sub(
                    "画面尺寸",
                    vec![
                        item("适应窗口", "prop:panscan:0"),
                        item("铺满窗口", "prop:panscan:1"),
                        item("放大     +", "delta:video-zoom:0.1"),
                        item("缩小     −", "delta:video-zoom:-0.1"),
                        item("向左平移", "delta:video-pan-x:-0.05"),
                        item("向右平移", "delta:video-pan-x:0.05"),
                        item("向上平移", "delta:video-pan-y:-0.05"),
                        item("向下平移", "delta:video-pan-y:0.05"),
                        item("自定义裁剪…", "ui:crop"),
                        item("恢复原始尺寸", "reset-view"),
                    ],
                ),
                item("顺时针旋转 90°", "rotate:90"),
                item("逆时针旋转 90°", "rotate:-90"),
                f("水平镜像", "filter:vf:mirror:hflip"),
                f("垂直翻转", "filter:vf:flip:vflip"),
                sub(
                    "滤镜",
                    vec![
                        choice("反交错", "toggle:deinterlace", m.yes("deinterlace")),
                        choice("去色带", "toggle:deband", m.yes("deband")),
                        f("降噪", "filter:vf:noise:hqdn3d"),
                        f("锐化", "filter:vf:sharp:unsharp"),
                        f("灰度", "filter:vf:gray:lavfi=[hue=s=0]"),
                        f(
                            "3D 左右 → 红蓝",
                            "filter:vf:stereo:lavfi=[stereo3d=sbsl:arcd]",
                        ),
                    ],
                ),
                item("调整画面…     F7", "ui:colors"),
                item("重置颜色     Q", "reset-color"),
                group("截图与录制     K", "capture"),
                choice("VideoToolbox 硬解", "setting:hw", l.hardware),
            ],
            "audio" => {
                let mut devices = vec![item("系统默认", "prop:audio-device:auto")];
                for i in 0..m.num("audio-device-list/count") as usize {
                    let p = format!("audio-device-list/{i}");
                    let id = m.get(&format!("{p}/name"));
                    if id != "auto" {
                        devices.push(choice(
                            m.get(&format!("{p}/description")),
                            format!("prop:audio-device:{id}"),
                            m.get("audio-device") == id,
                        ));
                    }
                }
                vec![
                    sub("音轨", self.tracks("aid")),
                    item("加载外部音频…", "ui:audio"),
                    sub("输出设备", devices),
                    sub(
                        "声道",
                        self.choices(
                            "audio-channels",
                            &[
                                ("自动", "auto"),
                                ("单声道", "mono"),
                                ("立体声", "stereo"),
                                ("5.1", "5.1"),
                                ("7.1", "7.1"),
                            ],
                        ),
                    ),
                    sep(),
                    item("提高音量     ↑", "gain:5"),
                    item("降低音量     ↓", "gain:-5"),
                    item("音量 100%", "volume:100"),
                    item("音量 150%", "volume:150"),
                    choice("静音     M", "mute", m.yes("mute")),
                    item("延后 0.1 秒", "delta:audio-delay:0.1"),
                    item("提前 0.1 秒", "delta:audio-delay:-0.1"),
                    item("重置同步", "prop:audio-delay:0"),
                    f("响度均衡", "filter:af:norm:lavfi=[dynaudnorm=f=100:g=5]"),
                    choice(
                        "变速保持音调",
                        "toggle:audio-pitch-correction",
                        m.yes("audio-pitch-correction"),
                    ),
                    item("十段均衡器…", "ui:eq"),
                ]
            }
            "sub" => vec![
                item("载入字幕…     ⌘L", "ui:subtitle"),
                choice(
                    "显示字幕     S",
                    "toggle:sub-visibility",
                    m.yes("sub-visibility"),
                ),
                sub("主字幕", self.tracks("sid")),
                sub("第二字幕", self.tracks("secondary-sid")),
                sep(),
                item("字幕提前 0.5 秒     .", "delta:sub-delay:-0.5"),
                item("字幕延后 0.5 秒     ,", "delta:sub-delay:0.5"),
                item("重置同步     /", "prop:sub-delay:0"),
                item("自定义延迟…", "ui:sub-delay"),
                item("字幕上移", "delta:sub-pos:-2"),
                item("字幕下移", "delta:sub-pos:2"),
                item("放大字幕", "delta:sub-scale:0.1"),
                item("缩小字幕", "delta:sub-scale:-0.1"),
                item("恢复字号", "prop:sub-scale:1"),
                sub(
                    "颜色",
                    self.choices(
                        "sub-color",
                        &[
                            ("白色", "#FFFFFF"),
                            ("黄色", "#FFDD66"),
                            ("青色", "#7EE7F8"),
                            ("绿色", "#A4ED85"),
                        ],
                    ),
                ),
                sub(
                    "字符集（重新加载后生效）",
                    self.choices(
                        "sub-codepage",
                        &[
                            ("自动", "auto"),
                            ("UTF-8", "utf-8"),
                            ("GB18030", "gb18030"),
                            ("Big5", "big5"),
                            ("Shift-JIS", "shift-jis"),
                        ],
                    ),
                ),
            ],
            "prefs" => vec![
                choice("记住播放历史与临时列表", "setting:remember", l.remember),
                choice("从上次位置继续", "setting:resume", l.resume),
                choice("打开文件时自动播放", "setting:play", l.auto_play),
                choice("自动加载同目录媒体", "setting:auto", l.auto_folder),
                choice("全屏自动隐藏控制栏", "setting:hide", l.hide_bar),
                choice("静音时跳过视频时间空档", "setting:gaps", l.skip_gaps),
                choice("硬件解码", "setting:hw", l.hardware),
                item("快进步长…", "ui:interval"),
                item("首选字幕语言…", "ui:slang"),
                item("首选音轨语言…", "ui:alang"),
                item("设置截图目录…", "ui:capture"),
                item("清除历史及续播进度…", "ui:list-purge"),
                item("快捷键…", "ui:keys"),
                item("自定义快捷键…", "ui:bind"),
                item("恢复默认快捷键", "bindings-reset"),
            ],
            "window" => vec![
                item("全屏     ↩", "ui:fullscreen"),
                item("窗口置顶", "ui:ontop"),
                item("半倍尺寸     1", "ui:size0.5"),
                item("原始尺寸     2", "ui:size1"),
                item("两倍尺寸     3", "ui:size2"),
                item("播放列表     F6", "ui:list"),
                item("播放信息     Tab", "info"),
                item("媒体属性…", "ui:details"),
                group("偏好设置     F5", "prefs"),
            ],
            "more" => vec![
                item("停止     F4", "stop"),
                group("截图与录制     K", "capture"),
                group("音频     A", "audio"),
                group("偏好设置     F5", "prefs"),
                sep(),
                group("打开与收藏", "file"),
                group("播放", "playback"),
                group("视频", "video"),
                group("字幕", "sub"),
                group("窗口", "window"),
                sep(),
                item("播放信息     Tab", "info"),
                item("快捷键…", "ui:keys"),
            ],
            _ => vec![
                item("复制到新画面", "ui:copy-pane"),
                if self.path().is_empty() {
                    item("新建空窗", "ui:new-window")
                } else {
                    item("复制到新窗口", "ui:copy-window")
                },
                item("单独放大 / 还原", "ui:zoom"),
                item("移到新窗口", "ui:detach"),
                item("关闭当前画面", "ui:close-pane"),
                sep(),
                group("打开与收藏", "file"),
                group("播放", "playback"),
                group("视频", "video"),
                group("音频", "audio"),
                group("字幕", "sub"),
                group("窗口", "window"),
                sep(),
                group("截图与录制     K", "capture"),
                group("章节与书签     H", "marks"),
                item("控制面板     F7", "ui:colors"),
                group("偏好设置     F5", "prefs"),
                item("播放列表     F6", "ui:list"),
                item("全屏     ↩", "ui:fullscreen"),
            ],
        };
        Value::Array(result)
    }
    pub fn settings(&self) -> Value {
        let m = &self.mp;
        json!({"listName":self.lib.sidebar_title(),"listId":self.lib.viewing,"recentView":self.lib.is_recent(),"listCount":self.lib.sidebar_count(),"recentCount":self.lib.recent.len(),"capture":self.lib.capture_dir(),"details":self.details(),"path":self.path(),"brightness":m.num("brightness"),"contrast":m.num("contrast"),"saturation":m.num("saturation"),"hue":m.num("hue"),"gamma":m.num("gamma"),"eq":self.lib.eq,"interval":self.lib.interval,"alang":self.lib.audio_lang,"slang":self.lib.sub_lang,"speed":self.lib.speed,"sub-delay":m.num("sub-delay"),"keys":self.lib.custom_keys})
    }
    pub fn key(&self, k: &str) -> String {
        self.default_key(self.lib.custom_keys.get(k).map_or(k, String::as_str))
    }
    pub fn default_key(&self, k: &str) -> String {
        match k {
            "left" | "right" | "shift-left" | "shift-right" | "ctrl-left" | "ctrl-right"
            | "alt-left" | "alt-right" => {
                let delta = if k.starts_with("shift") {
                    1.
                } else if k.starts_with("ctrl") {
                    30.
                } else if k.starts_with("alt") {
                    60.
                } else {
                    self.lib.interval
                };
                return format!("seek:{}", if k.ends_with("left") { -delta } else { delta });
            }
            "space" => "pause",
            "up" => "gain:5",
            "down" => "gain:-5",
            "return" => "ui:fullscreen",
            "esc" => "ui:exitfull",
            "shift-space" => "ui:all",
            "tab" => "info",
            "pgup" => "prev",
            "pgdn" => "next",
            "f4" => "stop",
            "f5" => "ui:menu:prefs",
            "f6" => "ui:list",
            "f7" => "ui:colors",
            "f9" => "ui:directory",
            "1" => "ui:size0.5",
            "2" => "ui:size1",
            "3" => "ui:size2",
            "4" => "ui:fullscreen",
            "q" => "reset-color",
            "w" => "delta:brightness:-2",
            "e" => "delta:brightness:2",
            "r" => "delta:contrast:-2",
            "t" => "delta:contrast:2",
            "y" => "delta:saturation:-2",
            "u" => "delta:saturation:2",
            "i" => "delta:hue:-2",
            "o" => "delta:hue:2",
            "p" => "mark",
            "[" => "ab-a",
            "]" => "ab-b",
            "\\" => "ab-clear",
            "a" => "ui:menu:audio",
            "s" => "toggle:sub-visibility",
            "d" => "step:-1",
            "f" => "step:1",
            "g" => "ui:jump",
            "h" => "ui:menu:marks",
            "k" => "ui:menu:capture",
            "z" => "speed:1",
            "x" => "speed-delta:-0.1",
            "c" => "speed-delta:0.1",
            "b" => "ui:menu:ab",
            "m" => "mute",
            "," => "delta:sub-delay:0.5",
            "." => "delta:sub-delay:-0.5",
            "/" => "prop:sub-delay:0",
            "=" | "+" => "delta:video-zoom:0.1",
            "-" => "delta:video-zoom:-0.1",
            "cmd-n" => "ui:new-window",
            "cmd-shift-n" => "ui:panes",
            "cmd-o" => "ui:open",
            "cmd-shift-o" => "ui:directory",
            "cmd-u" => "ui:url",
            "cmd-l" => "ui:subtitle",
            "cmd-e" => "shot:subtitles",
            "ctrl-e" => "shot:video",
            "cmd-i" => "ui:details",
            "cmd-," => "ui:menu:prefs",
            "cmd-f" => "ui:fullscreen",
            "cmd-[" => "prev",
            "cmd-]" => "next",
            _ => "",
        }
        .into()
    }
}
