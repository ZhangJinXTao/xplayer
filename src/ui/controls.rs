use super::{
    icons::icon,
    layout::{self, Axis, Mode, Rect},
    multi::Drag,
    *,
};
const ACCENT: u32 = 0x419dff;
const ACCENT_LIGHT: u32 = 0x74bcff;
const ACCENT_INK: u32 = 0x06182e;
const BRIGHT: u32 = 0xf4f5f8;
const TEXT: u32 = 0xd6d9e2;
const DIM: u32 = 0x959aa9;
const BAR: u32 = 0x1a1c22;
const DARK: u32 = 0x101115;

fn ago(timestamp: u64) -> String {
    if timestamp == 0 {
        return String::new();
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    match now.saturating_sub(timestamp) {
        0..60 => "刚刚".into(),
        t @ 60..3600 => format!("{} 分钟前", t / 60),
        t @ 3600..86400 => format!("{} 小时前", t / 3600),
        t => format!("{} 天前", t / 86400),
    }
}

// The virtual list requests only visible rows. Run one job at a time, even
// during fast scrolling. Do not allocate a decoder per row or write thumbnails.
#[derive(Default)]
pub(super) struct Covers {
    images: HashMap<String, Option<std::sync::Arc<Image>>>,
    task: Option<Task<()>>,
}
impl Covers {
    pub(super) fn count(&self) -> usize {
        self.images.values().flatten().count()
    }
    pub(super) fn retain(&mut self, paths: &[String], cx: &mut App) {
        self.images.retain(|path, image| {
            if paths.contains(path) {
                return true;
            }
            if let Some(image) = image.take() {
                image.release_asset(cx);
            }
            false
        });
    }
    pub(super) fn clear(&mut self, cx: &mut App) {
        self.task = None;
        for image in self.images.drain().filter_map(|(_, image)| image) {
            image.release_asset(cx);
        }
    }
    fn get(&mut self, path: &str, cx: &mut Context<Viewer>) -> Option<std::sync::Arc<Image>> {
        if let Some(image) = self.images.get(path) {
            return image.clone();
        }
        if self.task.is_some() || !path.starts_with('/') {
            return None;
        }
        let path = path.to_owned();
        self.task = Some(cx.spawn(async move |view, cx| {
            let (path, bytes) = cx
                .background_executor()
                .spawn(async move {
                    let bytes = crate::preview::cover(&path);
                    (path, bytes)
                })
                .await;
            let _ = view.update(cx, |v, cx| {
                v.covers.task = None;
                if session::get(v.picked).is_none()
                    || !edit(v.picked, |p| {
                        p.lib.is_recent() && p.lib.recent.contains(&path)
                    })
                {
                    cx.notify();
                    return;
                }
                let image = bytes.map(|bytes| {
                    let img = std::sync::Arc::new(Image::from_bytes(ImageFormat::Jpeg, bytes));
                    img.claim_asset(cx);
                    img
                });
                v.covers.images.insert(path, image);
                cx.notify();
            });
        }));
        None
    }
}
fn tool(cmd: &'static str, image: &'static str, selected: bool) -> impl IntoElement {
    div()
        .id(cmd)
        .flex_none()
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(0x34363e)))
        .child(icon(image, 17., if selected { ACCENT } else { TEXT }))
        .on_click(move |_, w, _| send(w, cmd, ""))
}
fn launch(
    cmd: &'static str,
    image: &'static str,
    name: &'static str,
    primary: bool,
) -> impl IntoElement {
    let ink = if primary { ACCENT_INK } else { BRIGHT };
    div()
        .id(cmd)
        .w(px(126.))
        .h(px(39.))
        .rounded(px(8.))
        .flex()
        .justify_center()
        .items_center()
        .gap(px(8.))
        .bg(rgb(if primary { ACCENT } else { 0x282b32 }))
        .text_color(rgb(ink))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(if primary { ACCENT_LIGHT } else { 0x343840 })))
        .child(icon(image, 16., ink))
        .child(name)
        .on_click(move |_, w, _| send(w, cmd, ""))
}
fn list_button(cmd: &'static str, text: &str) -> impl IntoElement {
    div()
        .id(cmd)
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .rounded(px(5.))
        .px(px(8.))
        .h(px(26.))
        .cursor_pointer()
        .text_color(rgb(TEXT))
        .text_size(px(12.))
        .hover(|s| s.bg(rgb(0x383b43)))
        .child(text.to_owned())
        .on_click(move |_, w, _| send(w, cmd, ""))
}
fn drop_action(paths: &[String], playing: bool, append: bool) -> &'static str {
    if append {
        return "append";
    }
    if (playing || paths.len() > 1)
        && paths.iter().all(|p| {
            crate::library::supported(p)
                && !matches!(
                    crate::library::ext(p).as_str(),
                    "m3u" | "m3u8" | "pls" | "dpl"
                )
        })
    {
        "add-panes"
    } else {
        "open"
    }
}
fn fraction(x: f32, width: f32) -> f32 {
    ((x - INSET) / (width - 2. * INSET).max(1.)).clamp(0., 1.)
}
fn volume_at(w: &Window, x: f32, width: f32, multi: bool) {
    let start = if multi { 85. } else { width - 136. };
    send(
        w,
        "ui:volume",
        &(((x - start) / 86.).clamp(0., 1.) * 200.)
            .round()
            .to_string(),
    );
}
impl Viewer {
    pub(super) fn sync_layers(&self, w: &Window) {
        if self.panes.len() != 1 {
            return;
        }
        let top = if self.top_visible(w) { HEADER } else { 0. };
        let bottom = if self.hidden { 0. } else { FOOT };
        let side = self.side_width(w);
        unsafe {
            xplayer_viewport(
                self.picked,
                top.into(),
                bottom.into(),
                side.into(),
                self.video(),
                self.state["pause"] == false,
                full(w),
                full(w) && self.hidden,
            )
        }
    }
    fn header(&self, w: &Window) -> impl IntoElement {
        let title = self.state["title"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("Xplayer");
        div()
            .flex()
            .flex_none()
            .h(px(HEADER))
            .items_center()
            .bg(rgb(BAR))
            .pr(px(9.))
            .child(div().w(px(105.)).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .justify_center()
                    .flex()
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, w, _| {
                        if !full(w) {
                            w.start_window_move()
                        }
                    })
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(title.to_owned()),
                    ),
            )
            .when(self.origin.is_some(), |s| {
                s.child(list_button("ui:back", "移回"))
            })
            .when(f32::from(w.viewport_size().width) >= 580., |s| {
                s.child(
                    div()
                        .id("ui:panes")
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .px(px(10.))
                        .h(px(27.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .bg(rgb(ACCENT))
                        .hover(|s| s.bg(rgb(ACCENT_LIGHT)))
                        .child(icon("pane", 16., ACCENT_INK))
                        .text_color(rgb(ACCENT_INK))
                        .child("新开画面")
                        .on_click(|_, w, _| send(w, "ui:panes", "")),
                )
                .child(
                    div()
                        .id("ui:new-window")
                        .h(px(30.))
                        .flex()
                        .items_center()
                        .px(px(8.))
                        .gap(px(5.))
                        .rounded(px(5.))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(0x34363e)))
                        .child(icon("win", 16., TEXT))
                        .child("新建空窗")
                        .on_click(|_, w, _| send(w, "ui:new-window", "")),
                )
            })
            .when(f32::from(w.viewport_size().width) < 580., |s| {
                s.child(tool("ui:panes", "pane", false))
                    .child(tool("ui:new-window", "win", false))
            })
            .child(tool("ui:open", "folder", false))
            .child(tool("ui:list", "list", self.list_open(w)))
            .child(tool("ui:menu:more", "more", self.state["record"] == true))
    }
    fn center(&self, w: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let phase = self.state["phase"].as_str().unwrap_or("empty");
        let music = phase == "music";
        let idle = matches!(phase, "empty" | "failed");
        let small = f32::from(w.viewport_size().height) < 450.;
        let title = match phase {
            "failed" => "无法播放",
            "loading" => "正在载入…",
            "music" => self.state["title"].as_str().unwrap_or("音频播放"),
            _ => "Xplayer",
        };
        let caption = match phase {
            "failed" => self.state["error"].as_str().unwrap_or(""),
            "loading" => self.state["title"].as_str().unwrap_or(""),
            "music" => "音频播放",
            _ => "将视频、音频或文件夹拖到这里",
        };
        let mut pane = div()
            .id("surface")
            .flex_1()
            .h_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .bg(rgb(if self.video() { 0 } else { DARK }))
            .on_scroll(cx.listener(|v, e: &ScrollEvent, w, _| {
                if v.last_scroll.elapsed() < Duration::from_millis(50) {
                    return;
                }
                let delta = e.delta.pixel_delta(px(20.));
                let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
                if dx.abs().max(dy.abs()) < 0.5 {
                    return;
                }
                v.last_scroll = Instant::now();
                send(
                    w,
                    if dy.abs() > dx.abs() {
                        if dy > 0. { "gain:2" } else { "gain:-2" }
                    } else if dx < 0. {
                        "seek:2"
                    } else {
                        "seek:-2"
                    },
                    "",
                );
            }));
        if self.video() || music {
            pane = pane.on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, e: &MouseDownEvent, w, _| {
                    // A fast click can arrive during an edge reveal, before GPUI
                    // commits the new hit boxes. Never treat toolbar input as video.
                    if full(w) {
                        let size = w.viewport_size();
                        let (x, y) = (f32::from(e.position.x), f32::from(e.position.y));
                        if y >= f32::from(size.height) - FOOT
                            || (v.immersive.header && y < HEADER)
                            || (v.immersive.drawer && x >= f32::from(size.width) - SIDE)
                        {
                            return;
                        }
                    }
                    send(
                        w,
                        if e.click_count == 2 {
                            "surface-double"
                        } else {
                            "surface-click"
                        },
                        "",
                    )
                }),
            );
        }
        if !self.video() {
            if !small {
                pane = pane.child(div().mb(px(9.)).child(icon(
                    if music { "audio" } else { "logo" },
                    74.,
                    ACCENT,
                )));
            }
            pane = pane
                .child(
                    div()
                        .truncate()
                        .max_w(relative(0.9))
                        .text_size(px(if music { 22. } else { 30. }))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(BRIGHT))
                        .child(title.to_owned()),
                )
                .child(
                    div()
                        .truncate()
                        .max_w(relative(0.9))
                        .mt(px(7.))
                        .text_size(px(14.))
                        .text_color(rgb(DIM))
                        .child(caption.to_owned()),
                );
            if idle {
                pane = pane
                    .child(
                        div()
                            .flex()
                            .mt(px(if small { 16. } else { 27. }))
                            .gap(px(11.))
                            .child(launch("ui:open", "folder", "打开文件", true))
                            .child(launch("ui:url", "link", "打开网址", false)),
                    )
                    .child(
                        div()
                            .id("recent-link")
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .mt(px(19.))
                            .cursor_pointer()
                            .text_color(rgb(DIM))
                            .hover(|s| s.text_color(rgb(BRIGHT)))
                            .child(icon("history", 14., DIM))
                            .child("最近播放")
                            .on_click(|_, w, _| send(w, "ui:menu:recent", "")),
                    );
            }
        }
        pane
    }
    fn sidebar(&self, cx: &mut Context<Self>) -> Div {
        let recent = self.state["recent_view"] == true;
        let count = self.count();
        let entries = if recent {
            uniform_list(
                "recent-queue",
                count,
                cx.processor(|v, range: std::ops::Range<usize>, _, cx| {
                    let current = v.picked;
                    edit(current, |p| {
                        range
                            .filter_map(|ix| {
                                let path = p.lib.recent.get(ix)?;
                                let playing = path == p.path() && (p.loaded || p.pending);
                                let (when, duration) =
                                    p.lib.watched.get(path).copied().unwrap_or_default();
                                let pos = if playing {
                                    v.state["time"].as_f64().unwrap_or_default()
                                } else {
                                    p.lib.positions.get(path).copied().unwrap_or_default()
                                };
                                let cover = v.covers.get(path, cx);
                                let fraction = if duration > 0. {
                                    (pos / duration).clamp(0., 1.) as f32
                                } else {
                                    0.
                                };
                                let target = path.clone();
                                let play = path.clone();
                                let forget = path.clone();
                                let mut meta = ago(when);
                                if pos > 0. {
                                    if !meta.is_empty() {
                                        meta.push_str("  ·  ")
                                    }
                                    meta.push_str(&clock(pos));
                                }
                                Some(
                                    div()
                                        .id(("recent", ix))
                                        .flex()
                                        .w_full()
                                        .h(px(64.))
                                        .px(px(7.))
                                        .items_center()
                                        .gap(px(9.))
                                        .rounded(px(6.))
                                        .cursor_pointer()
                                        .when(playing, |s| {
                                            s.bg(rgb(0x1d3856)).text_color(rgb(ACCENT_LIGHT))
                                        })
                                        .hover(|s| s.bg(rgb(0x343b45)))
                                        .child(
                                            div()
                                                .flex_none()
                                                .relative()
                                                .flex()
                                                .justify_center()
                                                .items_center()
                                                .w(px(72.))
                                                .h(px(41.))
                                                .rounded(px(5.))
                                                .overflow_hidden()
                                                .bg(rgb(0x121720))
                                                .child(if let Some(image) = cover {
                                                    img(image).size_full().into_any_element()
                                                } else {
                                                    icon(
                                                        if playing { "play" } else { "history" },
                                                        17.,
                                                        DIM,
                                                    )
                                                    .into_any_element()
                                                })
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .left_0()
                                                        .bottom_0()
                                                        .h(px(2.))
                                                        .w(px(72. * fraction))
                                                        .bg(rgb(ACCENT)),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .min_w_0()
                                                .flex_1()
                                                .flex()
                                                .flex_col()
                                                .gap(px(4.))
                                                .child(div().truncate().child(basename(path)))
                                                .when(!meta.is_empty(), |s| {
                                                    s.child(
                                                        div()
                                                            .text_size(px(11.))
                                                            .text_color(rgb(DIM))
                                                            .truncate()
                                                            .child(meta),
                                                    )
                                                }),
                                        )
                                        .child(
                                            div()
                                                .id(("forget", ix))
                                                .flex_none()
                                                .size(px(23.))
                                                .rounded(px(4.))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .hover(|s| s.bg(rgb(0x484c52)))
                                                .child(icon("close", 14., DIM))
                                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                    cx.stop_propagation()
                                                })
                                                .on_click(move |_, w, cx| {
                                                    send(w, "recent-remove", &forget);
                                                    cx.stop_propagation();
                                                }),
                                        )
                                        .on_mouse_down(
                                            MouseButton::Right,
                                            cx.listener(move |v, _, w, cx| {
                                                v.board.context_entry = None;
                                                v.board.context_path = Some(target.clone());
                                                send(w, "ui:menu:pane-row", "");
                                                cx.stop_propagation();
                                            }),
                                        )
                                        .on_mouse_down(MouseButton::Left, move |e, w, cx| {
                                            if e.click_count == 2 {
                                                send(w, "ui:recent-play", &play);
                                            }
                                            cx.stop_propagation();
                                        }),
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                }),
            )
            .w_full()
            .flex_1()
            .into_any_element()
        } else {
            uniform_list(
                "queue",
                count,
                cx.processor(|v, range: std::ops::Range<usize>, _, cx| {
                    let current = if v.state["viewing"] == v.state["playing_list"]
                        && matches!(
                            v.state["phase"].as_str(),
                            Some("video" | "music" | "loading")
                        ) {
                        v.active()
                    } else {
                        usize::MAX
                    };
                    edit(v.picked, |p| {
                        range
                            .map(|ix| {
                                let name = p
                                    .lib
                                    .viewed()
                                    .items
                                    .get(ix)
                                    .map_or_else(String::new, |s| basename(&s.path));
                                let number = if current == ix {
                                    "▶".to_string()
                                } else {
                                    format!("{:02}", ix + 1)
                                };
                                div()
                                    .id(("row", ix))
                                    .w_full()
                                    .h(px(36.))
                                    .flex()
                                    .items_center()
                                    .px(px(12.))
                                    .rounded(px(5.))
                                    .bg(rgb(if ix == v.selected { 0x1d3856 } else { 0x202228 }))
                                    .hover(|s| s.bg(rgb(0x383b43)))
                                    .cursor_pointer()
                                    .child(
                                        div()
                                            .w(px(32.))
                                            .text_size(px(11.))
                                            .text_color(rgb(if current == ix {
                                                ACCENT_LIGHT
                                            } else {
                                                DIM
                                            }))
                                            .child(number),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .truncate()
                                            .text_color(rgb(if current == ix {
                                                ACCENT_LIGHT
                                            } else {
                                                TEXT
                                            }))
                                            .child(name),
                                    )
                                    .when(v.row_drag.is_some_and(|(a, b)| a != b && b == ix), |s| {
                                        s.border_b_2().border_color(rgb(ACCENT))
                                    })
                                    .on_mouse_down(
                                        MouseButton::Right,
                                        cx.listener(move |v, _, w, cx| {
                                            v.selected = ix;
                                            if !v.target_row() {
                                                return;
                                            }
                                            send(w, "ui:menu:pane-row", "");
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                                            v.selected = ix;
                                            v.row_drag = Some((ix, ix));
                                            if e.click_count > 1 {
                                                send(w, "play", &ix.to_string());
                                            }
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    )
                                    .on_mouse_move(cx.listener(
                                        move |v, e: &MouseMoveEvent, _, cx| {
                                            if e.pressed_button == Some(MouseButton::Left)
                                                && let Some((from, last)) = v.row_drag
                                                && last != ix
                                            {
                                                v.row_drag = Some((from, ix));
                                                cx.notify();
                                            }
                                        },
                                    ))
                            })
                            .collect::<Vec<_>>()
                    })
                }),
            )
            .track_scroll(&self.list_scroll)
            .w_full()
            .flex_1()
            .into_any_element()
        };
        div()
            .w(px(SIDE))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(0x202228))
            .px(px(7.))
            .child(
                div()
                    .h(px(44.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .id("list-switcher")
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .h(px(32.))
                            .px(px(7.))
                            .items_center()
                            .rounded(px(5.))
                            .gap(px(6.))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(0x34363e)))
                            .child(icon(if recent { "history" } else { "list" }, 16., ACCENT))
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(
                                        self.state["list_title"]
                                            .as_str()
                                            .unwrap_or("播放列表")
                                            .to_owned(),
                                    ),
                            )
                            .child(div().text_color(rgb(DIM)).child(count.to_string()))
                            .child(icon("down", 12., DIM))
                            .on_click(|_, w, _| send(w, "ui:menu:lists", "")),
                    )
                    .child(board_button("ui:list-new", "listnew", "新建播放列表"))
                    .child(board_button("ui:menu:manage", "more", "管理当前列表"))
                    .child(tool("ui:closeList", "close", false)),
            )
            .child(div().flex_none().h(px(1.)).w_full().bg(rgb(0x31333c)))
            .when(count == 0, |s| {
                s.child(
                    div()
                        .pt(px(34.))
                        .text_center()
                        .text_color(rgb(DIM))
                        .child(if recent {
                            "暂无观看记录"
                        } else {
                            "拖入媒体，或点下方 ＋ 添加"
                        }),
                )
            })
            .child(entries)
            .when(!recent, |s| {
                s.child(
                    div()
                        .flex()
                        .flex_none()
                        .h(px(42.))
                        .items_center()
                        .border_t_1()
                        .border_color(rgb(0x31333c))
                        .child(tool("ui:append", "add", false))
                        .when(count > 0, |s| s.child(tool("ui:remove", "remove", false)))
                        .child(div().flex_1())
                        .child(list_button(
                            "ui:menu:sort",
                            &format!(
                                "{}  {}",
                                match self.state["sort"].as_str() {
                                    Some("episode") => "剧集自动排序",
                                    Some("name") => "文件名",
                                    Some("added") => "添加时间",
                                    _ => "手动排列",
                                },
                                if self.state["sort"] == "manual" {
                                    "⌄"
                                } else if self.state["descending"] == true {
                                    "↓"
                                } else {
                                    "↑"
                                }
                            ),
                        )),
                )
            })
    }
    fn timeline(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let d = self.duration();
        let t = self.state["time"].as_f64().unwrap_or_default();
        let cache = self.state["cache"].as_f64().unwrap_or_default();
        let ratio = |s: f64| {
            if d <= 0. {
                0.
            } else {
                (s / d).clamp(0., 1.) as f32
            }
        };
        let at = self.drag.unwrap_or_else(|| ratio(t));
        let span = (width - 2. * INSET).max(1.);
        let mut line = div()
            .relative()
            .h(px(4.))
            .w_full()
            .bg(rgb(0x424550))
            .rounded_full()
            .child(
                div()
                    .absolute()
                    .h_full()
                    .w(relative(ratio(t + cache)))
                    .bg(rgb(0x696e7b))
                    .rounded_full(),
            )
            .child(
                div()
                    .absolute()
                    .h_full()
                    .w(relative(at))
                    .bg(rgb(ACCENT))
                    .rounded_full(),
            );
        if d > 0. {
            for p in self.marks.iter().copied().chain(
                ["a", "b"]
                    .into_iter()
                    .filter_map(|k| self.state[k].as_f64()),
            ) {
                line = line.child(
                    div()
                        .absolute()
                        .top(px(-2.))
                        .left(px(span * ratio(p) - 1.))
                        .h(px(8.))
                        .w(px(2.))
                        .bg(rgb(BRIGHT)),
                );
            }
            line = line.child(
                div()
                    .absolute()
                    .left(px(span * at - 5.))
                    .top(px(-3.))
                    .size(px(10.))
                    .rounded_full()
                    .bg(rgb(ACCENT)),
            );
            if let Some(pos) = self.hover
                && !self.video()
            {
                line = line.child(
                    div()
                        .absolute()
                        .left(px((span * pos - 29.).clamp(0., span - 59.)))
                        .top(px(-22.))
                        .w(px(58.))
                        .text_center()
                        .text_size(px(11.))
                        .text_color(rgb(BRIGHT))
                        .bg(rgb(BAR))
                        .rounded_sm()
                        .child(clock(pos as f64 * d)),
                );
            }
        }
        div()
            .id("timeline")
            .flex_none()
            .w_full()
            .h(px(26.))
            .px(px(INSET))
            .flex()
            .items_center()
            .cursor_pointer()
            .child(line)
            .on_hover(cx.listener(|v, over: &bool, w, cx| {
                if !over && v.drag.is_none() {
                    v.hover = None;
                    send(w, "leave", "");
                    cx.notify()
                }
            }))
            .on_mouse_move(cx.listener(move |v, e: &MouseMoveEvent, w, cx| {
                if v.duration() > 0. {
                    let pos = fraction(e.position.x.into(), width);
                    if v.hover != Some(pos) {
                        v.hover = Some(pos);
                        send(w, "hover", "");
                        cx.notify();
                    }
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                    if v.duration() > 0. {
                        v.drag = Some(fraction(e.position.x.into(), width));
                        v.hover = v.drag;
                        send(w, "hover", "");
                        cx.notify();
                    }
                }),
            )
    }

    fn footer(&self, w: &Window, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let paused = self.state["pause"] != false;
        let muted = self.state["mute"] == true;
        let volume = self.state["volume"].as_f64().unwrap_or_default() as f32;
        let speed = self.state["speed"].as_f64().unwrap_or(1.);
        let mode = self.state["mode"].as_u64().unwrap_or(0) as usize;
        let elapsed = self.state["elapsed"].as_str().unwrap_or("00:00");
        let total = self.state["total"].as_str().unwrap_or("00:00");
        let mut row = div()
            .flex()
            .items_center()
            .flex_none()
            .w_full()
            .px(px(14.))
            .h(px(44.))
            .gap(px(4.))
            .child(tool("prev", "prev", false))
            .child(
                div()
                    .id("pause")
                    .flex_none()
                    .size(px(40.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .rounded_full()
                    .bg(rgb(ACCENT))
                    .hover(|s| s.bg(rgb(ACCENT_LIGHT)))
                    .child(icon(if paused { "play" } else { "pause" }, 20., ACCENT_INK))
                    .on_click(|_, w, _| send(w, "pause", "")),
            )
            .child(tool("next", "next", false));
        row = row.child(
            div()
                .ml(px(7.))
                .flex()
                .items_center()
                .gap(px(6.))
                .whitespace_nowrap()
                .text_size(px(12.))
                .child(
                    div()
                        .text_color(rgb(BRIGHT))
                        .font_weight(FontWeight::MEDIUM)
                        .child(elapsed.to_owned()),
                )
                .when(width >= 460., |s| {
                    s.child(div().text_color(rgb(DIM)).child(format!("/  {total}")))
                }),
        );
        row = row.child(div().flex_1());
        if width >= 640. {
            row = row.child(tool(
                "ui:menu:mode",
                ["once", "loop", "repeat", "shuffle"][mode % 4],
                false,
            ));
        }
        if width >= 500. {
            row = row.child(
                div()
                    .id("speed")
                    .cursor_pointer()
                    .w(px(48.))
                    .h(px(30.))
                    .flex()
                    .justify_center()
                    .items_center()
                    .rounded(px(5.))
                    .hover(|s| s.bg(rgb(0x34363e)))
                    .text_color(rgb(if speed == 1. { TEXT } else { ACCENT_LIGHT }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{speed}×"))
                    .on_click(|_, w, _| send(w, "ui:menu:speed", "")),
            );
        }
        if width >= 585. {
            row = row.child(tool("ui:menu:sub", "subs", false));
        }
        row = row.child(tool(
            "mute",
            if muted || volume == 0. {
                "mute"
            } else {
                "volume"
            },
            false,
        ));
        if width >= 640. {
            row = row.child(Self::volume_slider(width, volume, muted, cx));
        }
        row = row.child(tool(
            "ui:fullscreen",
            if full(w) { "exit" } else { "full" },
            false,
        ));
        div()
            .flex()
            .flex_col()
            .bg(rgb(BAR))
            .h(px(FOOT))
            .flex_none()
            .child(self.timeline(width, cx))
            .child(row)
    }
    fn moved(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        self.sync_fullscreen(w);
        self.last_motion = Instant::now();
        if self.board.outside {
            self.board.outside = false;
            send(w, "refresh", "");
            cx.notify()
        }
        if self.board.drag.is_some() {
            self.drag_board(e, w, cx);
            return;
        }
        if full(w) {
            let old = (
                self.immersive.header,
                self.immersive.drawer,
                self.immersive.over_controls,
            );
            let size = w.viewport_size();
            self.immersive.motion(
                e.position.x.into(),
                e.position.y.into(),
                size.width.into(),
                size.height.into(),
                e.pressed_button.is_some(),
            );
            if old
                != (
                    self.immersive.header,
                    self.immersive.drawer,
                    self.immersive.over_controls,
                )
            {
                cx.notify();
                send(w, "refresh", "");
            }
        }
        if self.hidden {
            self.hidden = false;
            cx.notify();
            send(w, "refresh", "")
        }
        let width = f32::from(w.viewport_size().width);
        if e.pressed_button == Some(MouseButton::Left) {
            if self.drag.is_some() {
                self.drag = Some(fraction(e.position.x.into(), width));
                self.hover = self.drag;
                cx.notify();
            }
            if self.volume_drag {
                volume_at(w, e.position.x.into(), width, self.panes.len() > 1)
            }
        } else {
            self.volume_drag = false;
        }
    }
    fn released(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((drag, x0, y0)) = self.board.drag.take() {
            let x = f32::from(e.position.x);
            let y = f32::from(e.position.y);
            if let Drag::Tile(id, toggle) = drag {
                let now = Instant::now();
                if self.board.motion.target().is_some() {
                    self.board
                        .motion
                        .follow(id, (x0, y0), (x, y), &self.board.areas, now);
                }
                if let Some(to) = self.board.motion.release(&self.board.areas, now) {
                    self.last_motion = now;
                    self.board.hot = Some(id);
                    if to != id
                        && x >= 0.
                        && y >= 0.
                        && x < f32::from(w.viewport_size().width)
                        && y < f32::from(w.viewport_size().height)
                        && let Some(from) = self.panes.iter().position(|p| p.id == id)
                        && let Some(dest) = self.panes.iter().position(|p| p.id == to)
                    {
                        let moved = self.panes.remove(from);
                        self.panes.insert(dest, moved);
                    }
                } else if toggle
                    && self.picked == id
                    && (x - x0).hypot(y - y0) < 5.
                    && self
                        .board
                        .areas
                        .iter()
                        .any(|(key, r)| *key == id && r.distance(x, y) == 0.)
                {
                    self.click = Some(Instant::now() + Duration::from_millis(260));
                }
            }
            if let Drag::Seek(id, x, width) = drag {
                session::post(
                    id,
                    "fraction",
                    &((f32::from(e.position.x) - x) / width)
                        .clamp(0., 1.)
                        .to_string(),
                );
            }
            send(w, "refresh", "");
            cx.notify()
        }
        // A drag can end outside the control without another mouse move.
        if self.drag.is_some() || self.volume_drag || self.row_drag.is_some() {
            self.last_motion = Instant::now();
            let size = w.viewport_size();
            self.immersive.motion(
                e.position.x.into(),
                e.position.y.into(),
                size.width.into(),
                size.height.into(),
                false,
            );
            send(w, "refresh", "");
        }
        self.volume_drag = false;
        if let Some((from, to)) = self.row_drag.take()
            && from != to
        {
            self.selected = to;
            send(w, "reorder", &format!("{from},{to}"));
        }
        if self.drag.take().is_some() {
            let value = fraction(e.position.x.into(), w.viewport_size().width.into());
            send(w, "fraction", &value.to_string());
            let y: f32 = e.position.y.into();
            let h: f32 = w.viewport_size().height.into();
            if !(h - FOOT..=h - FOOT + 26.).contains(&y) {
                send(w, "leave", "")
            }
        }
    }
}
impl Render for Viewer {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.panes.is_empty() {
            return div().id("closing");
        }
        self.sync_fullscreen(w);
        if self.immersive.tick(Instant::now()) {
            w.request_animation_frame();
        }
        let side = self.side_width(w);
        let header = self.top_visible(w);
        let footer = !self.hidden;
        let multi = self.panes.len() > 1;
        if self.board.title_hidden == header {
            self.board.title_hidden = !header;
            w.set_native_titlebar_visibility(header);
        }
        let height = f32::from(w.viewport_size().height);
        self.sync_layers(w);
        let width = f32::from(w.viewport_size().width);
        let notice = if self.state["buffering"] == true {
            "缓冲中…"
        } else if self.state["record"] == true {
            "● 正在录制"
        } else if self.state["exporting"] == true {
            "正在导出…"
        } else {
            self.state["notice"].as_str().unwrap_or("")
        };
        unsafe {
            xplayer_overlay(
                self.picked,
                c(notice).as_ptr(),
                c(self.state["detail"].as_str().unwrap_or("")).as_ptr(),
            );
        }
        let append_drop = self.list_open(w) && self.state["recent_view"] == false;
        let playing = multi || self.video() || self.state["phase"] == "music";
        div()
            .id("main")
            .track_focus(&self.focus)
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(rgb(DARK))
            .text_color(rgb(TEXT))
            .text_size(px(13.))
            .on_mouse_down(MouseButton::Right, |_, w, _| send(w, "ui:menu:root", ""))
            .on_mouse_move(cx.listener(Self::moved))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::released))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::released))
            .on_key_down(|e, w, cx| {
                let stroke = key_name(&e.keystroke);
                let op = edit(current(key(w)).unwrap(), |p| p.key(&stroke));
                if !op.is_empty() {
                    if !e.is_held
                        || op.starts_with("seek:")
                        || op.starts_with("gain:")
                        || op.starts_with("step:")
                        || op.starts_with("delta:")
                    {
                        send(w, &op, "")
                    }
                    cx.stop_propagation();
                }
            })
            .on_drop(move |paths: &ExternalPaths, w, _| {
                let paths = paths
                    .paths()
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect::<Vec<_>>();
                send(
                    w,
                    drop_action(&paths, playing, w.modifiers().alt || append_drop),
                    &json!(paths).to_string(),
                );
            })
            .relative()
            .map(|root| {
                if multi {
                    // The board always owns the full content area. Revealing
                    // controls never resizes a decoder's presentation surface.
                    root.child(self.board_view(width, height, w, cx))
                        .when(header, |s| {
                            s.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top_0()
                                    .w_full()
                                    .h(px(HEADER))
                                    .occlude()
                                    .child(self.header(w)),
                            )
                        })
                        .when(footer, |s| {
                            s.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .bottom_0()
                                    .w_full()
                                    .h(px(MULTI_FOOT))
                                    .occlude()
                                    .child(self.board_footer(width, cx)),
                            )
                        })
                        .when(side > 0., |s| {
                            s.child(
                                div()
                                    .absolute()
                                    .top(px(HEADER))
                                    .bottom(px(MULTI_FOOT))
                                    .right_0()
                                    .w(px(side))
                                    .occlude()
                                    .overflow_hidden()
                                    .child(self.sidebar(cx)),
                            )
                        })
                        .when(self.board.menu, |s| s.child(self.layout_picker()))
                } else {
                    root.when(header, |s| s.child(self.header(w)))
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_h_0()
                                .child(self.center(w, cx))
                                .when(side > 0., |s| {
                                    s.child(
                                        div()
                                            .flex()
                                            .flex_none()
                                            .h_full()
                                            .w(px(side))
                                            .overflow_hidden()
                                            .child(self.sidebar(cx)),
                                    )
                                }),
                        )
                        .when(footer, |s| s.child(self.footer(w, width, cx)))
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{INSET, drop_action, fraction};
    #[test]
    fn media_drop_separates_queue_and_new_panes() {
        let video = vec!["fhd.mp4".into()];
        assert_eq!(drop_action(&video, false, false), "open");
        assert_eq!(drop_action(&video, true, false), "add-panes");
        assert_eq!(drop_action(&video, true, true), "append");
        assert_eq!(
            drop_action(&["a.mp4".into(), "b.mov".into()], false, false),
            "add-panes"
        );
        for media in ["sub.srt", "folder", "series.m3u8"] {
            assert_eq!(drop_action(&[media.into()], true, false), "open");
        }
    }
    #[test]
    fn seek_uses_inner_track_and_clamps_drag() {
        assert_eq!(fraction(0., 1000.), 0.);
        assert_eq!(fraction(INSET, 1000.), 0.);
        assert_eq!(fraction(500., 1000.), 0.5);
        assert_eq!(fraction(1200., 1000.), 1.);
    }
}

fn rect(r: Rect) -> Div {
    div()
        .absolute()
        .left(px(r.x))
        .top(px(r.y))
        .w(px(r.w))
        .h(px(r.h))
}
fn pane_button(id: Id, cmd: &'static str, image: &'static str, lit: bool) -> impl IntoElement {
    div()
        .id(SharedString::from(format!("{id}-{cmd}")))
        .size(px(27.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .cursor_pointer()
        .hover(|s| s.bg(rgba(0xffffff28)))
        .child(icon(image, 16., if lit { 0x89caff } else { BRIGHT }))
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            session::post(id, cmd, "");
            cx.stop_propagation()
        })
}
struct Hint(&'static str);
impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(rgb(0x303540))
            .rounded(px(5.))
            .px(px(9.))
            .py(px(5.))
            .text_color(rgb(BRIGHT))
            .text_size(px(12.))
            .child(self.0)
    }
}
fn board_button(cmd: &'static str, image: &'static str, label: &'static str) -> impl IntoElement {
    let primary = cmd == "ui:all";
    div()
        .id(cmd)
        .size(px(32.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(7.))
        .when(primary, |s| s.bg(rgb(ACCENT)))
        .hover(move |s| s.bg(rgb(if primary { ACCENT_LIGHT } else { 0x34363e })))
        .cursor_pointer()
        .child(icon(image, 18., if primary { ACCENT_INK } else { TEXT }))
        .tooltip(move |_, cx| cx.new(|_| Hint(label)).into())
        .on_click(move |_, w, _| send(w, cmd, ""))
}
impl Viewer {
    fn volume_slider(
        width: f32,
        volume: f32,
        muted: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id("vol")
            .flex()
            .items_center()
            .h(px(30.))
            .w(px(86.))
            .cursor_pointer()
            .child(
                div()
                    .w_full()
                    .relative()
                    .h(px(4.))
                    .bg(rgb(0x474b56))
                    .rounded_full()
                    .child(
                        div()
                            .h_full()
                            .rounded_full()
                            .bg(rgb(if muted { DIM } else { ACCENT }))
                            .w(relative(volume / 200.)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(-3.))
                            .left(px(volume * 0.43 - 5.))
                            .size(px(10.))
                            .rounded_full()
                            .bg(rgb(BRIGHT)),
                    ),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &MouseDownEvent, w, _| {
                    v.volume_drag = true;
                    volume_at(w, e.position.x.into(), width, v.panes.len() > 1);
                }),
            )
    }
    fn layout_picker(&self) -> Div {
        let mut menu = div()
            .absolute()
            .bottom(px(MULTI_FOOT + 4.))
            .right(px(112.))
            .w(px(136.))
            .p(px(4.))
            .rounded(px(9.))
            .border_1()
            .border_color(rgb(0x40444f))
            .shadow_lg()
            .bg(rgb(0x20232b))
            .occlude()
            .flex()
            .flex_col();
        for (i, (mode, label)) in Mode::ALL.into_iter().enumerate() {
            let active = self.board.mode == mode;
            menu = menu.child(
                div()
                    .id(("layout", i))
                    .h(px(32.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .child(label)
                    .when(active, |s| {
                        s.bg(rgb(0x203954))
                            .text_color(rgb(ACCENT_LIGHT))
                            .child(icon("check", 15., ACCENT_LIGHT))
                    })
                    .hover(|s| s.bg(rgb(0x343b46)))
                    .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                        send(w, &format!("ui:layout:{i}"), "");
                        cx.stop_propagation();
                    }),
            );
        }
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, w, cx| {
                send(w, "ui:layout-menu", "");
                cx.stop_propagation()
            })
            .child(menu)
    }
    fn board_footer(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let sound = self.panes.iter().any(|p| p.state["mute"] == false);
        let volume = self.state["volume"].as_f64().unwrap_or(0.) as f32;
        let playing = self.panes.iter().any(|p| p.state["pause"] == false);
        let label = Mode::ALL
            .iter()
            .find(|(m, _)| *m == self.board.mode)
            .unwrap()
            .1;
        div()
            .flex()
            .w_full()
            .h(px(MULTI_FOOT))
            .flex_none()
            .px(px(9.))
            .items_center()
            .gap(px(3.))
            .bg(rgba(0x171a21ed))
            .child(board_button(
                "ui:all",
                if playing { "pause" } else { "play" },
                if playing {
                    "全部暂停"
                } else {
                    "全部播放"
                },
            ))
            .child(board_button(
                "ui:master",
                if sound { "volume" } else { "mute" },
                if sound {
                    "全部静音"
                } else {
                    "全部开启声音"
                },
            ))
            .when(width >= 480., |s| {
                s.child(
                    Self::volume_slider(width, volume, !sound, cx)
                        .ml(px(6.))
                        .mr(px(6.)),
                )
            })
            .when(width >= 560., |s| {
                s.child(
                    div()
                        .ml(px(8.))
                        .text_color(rgb(DIM))
                        .text_size(px(12.))
                        .child(format!("{} 个画面", self.panes.len())),
                )
            })
            .child(div().flex_1())
            .child(
                div()
                    .id("ui:layout-menu")
                    .w(px(88.))
                    .h(px(30.))
                    .flex_none()
                    .rounded(px(6.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .bg(rgb(0x273a51))
                    .text_color(rgb(ACCENT_LIGHT))
                    .hover(|s| s.bg(rgb(0x324965)))
                    .child(label)
                    .child(icon(
                        if self.board.menu { "up" } else { "down" },
                        14.,
                        ACCENT_LIGHT,
                    ))
                    .on_click(|_, w, _| send(w, "ui:layout-menu", "")),
            )
            .child(
                div()
                    .id("ui:reset")
                    .h(px(32.))
                    .px(px(7.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .rounded(px(6.))
                    .hover(|s| s.bg(rgb(0x34363e)))
                    .cursor_pointer()
                    .child(icon("gridreset", 16., TEXT))
                    .child("重置")
                    .tooltip(|_, cx| cx.new(|_| Hint("恢复当前布局的默认尺寸与位置")).into())
                    .on_click(|_, w, _| send(w, "ui:reset", "")),
            )
            .child(tool("ui:fullscreen", "full", false))
    }
    pub(super) fn drag_board(&mut self, e: &MouseMoveEvent, w: &Window, cx: &mut Context<Self>) {
        let Some((drag, x, y)) = self.board.drag else {
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            self.board.drag = None;
            self.board.motion.release(&self.board.areas, Instant::now());
            send(w, "refresh", "");
            cx.notify();
            return;
        }
        let (dx, dy) = (f32::from(e.position.x) - x, f32::from(e.position.y) - y);
        let (width, height) = (self.board.width.max(1.), self.board.height.max(1.));
        match drag {
            Drag::Free(id, size, rect) => {
                let mut r = rect.adjust(dx, dy, size, width, height);
                if !size {
                    let others = self
                        .board
                        .areas
                        .iter()
                        .filter(|(k, _)| *k != id)
                        .map(|(_, r)| Rect::new(r.x - layout::GAP, r.y - layout::GAP, r.w, r.h));
                    r = r.scaled(width, height).snap((width, height), others);
                }
                self.board.free.insert(id, r);
            }
            Drag::Split(axis, a, b) => {
                let mx = (175. / width).min(0.39);
                let my = (108. / height).min(0.39);
                self.board.cuts = Some((
                    if axis == Axis::Y {
                        a
                    } else {
                        (a + dx / width).clamp(mx, 1. - mx)
                    },
                    if axis == Axis::X {
                        b
                    } else {
                        (b + dy / height).clamp(my, 1. - my)
                    },
                ));
            }
            Drag::Tile(id, _) => {
                if self.board.motion.target().is_none() && dx.hypot(dy) < 5. {
                    return;
                }
                if self.board.mode == Mode::Free || self.board.zoom.is_some() {
                    self.board.drag = Some((Drag::Tile(id, false), x, y));
                    return;
                }
                if self.board.motion.target().is_none() {
                    self.hidden = false;
                    self.immersive.header = false;
                    self.immersive.over_controls = false;
                    self.immersive.reveal(false);
                }
                self.board.motion.follow(
                    id,
                    (x, y),
                    (x + dx, y + dy),
                    &self.board.areas,
                    Instant::now(),
                );
            }
            Drag::Seek(_, _, _) => {}
        }
        cx.notify();
    }
    pub(super) fn board_view(
        &mut self,
        width: f32,
        height: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let silent = self.hidden;
        let batching = self.next_open().is_some();
        let gap = if self.board.mode == Mode::Auto {
            layout::AUTO_GAP
        } else {
            layout::GAP
        };
        let edge = if full(w) && (self.board.mode != Mode::Free || self.board.zoom.is_some()) {
            0.
        } else {
            gap
        };
        let (bw, bh) = ((width - 2. * edge).max(1.), (height - 2. * edge).max(1.));
        if (self.board.width, self.board.height) != (bw, bh) && self.board.motion.front().is_some()
        {
            self.board.stop_motion();
        }
        self.board.width = bw;
        self.board.height = bh;
        let now = Instant::now();
        if self.board.motion.tick(now) {
            w.request_animation_frame()
        }
        let front = self.board.motion.front();
        let preview = self.board.motion.preview();
        let mut order: Vec<_> = (0..self.panes.len()).collect();
        if let Some((id, to)) = preview
            && id != to
            && let Some(from) = self.panes.iter().position(|p| p.id == id)
            && let Some(dest) = self.panes.iter().position(|p| p.id == to)
        {
            let moved = order.remove(from);
            order.insert(dest, moved);
        }
        self.board.areas.clear();
        let manual;
        let plan = if self.board.mode == Mode::Auto {
            self.board.packed.get(
                order.iter().map(|&i| self.panes[i].aspect()),
                bw,
                bh,
                full(w),
            )
        } else {
            manual = layout::plan(
                self.board.mode,
                self.panes.len(),
                bw,
                bh,
                self.board.cuts,
                gap,
            );
            &manual
        };
        let free = self.board.mode == Mode::Free && self.board.zoom.is_none();
        let mut board = div()
            .relative()
            .w_full()
            .min_w_0()
            .h_full()
            .bg(rgb(0x080a0e))
            .overflow_hidden();
        // Paint the lifted native view last. Keep the preview slot separate
        // from the pane index so moving a tile never transfers its decoder.
        let on_top = front.or_else(|| free.then_some(self.picked));
        let top = on_top.and_then(|id| order.iter().position(|&i| self.panes[i].id == id));
        if preview.is_some()
            && let Some(slot) = top
        {
            let mut hole = plan.tiles[slot];
            hole.x += edge;
            hole.y += edge;
            self.board.motion.set_placeholder(hole);
            board = board.child(
                rect(hole)
                    .bg(rgb(0x10243a))
                    .border_2()
                    .border_color(rgb(ACCENT))
                    .rounded(px(9.)),
            );
        }
        // A batch can change every tile's bounds several times per second.
        // Keep their existing surfaces until the final layout is known.
        let resizing = batching
            || matches!(
                self.board.drag,
                Some((Drag::Split(..) | Drag::Free(_, true, _), _, _))
            );
        for slot in (0..order.len()).filter(|k| Some(*k) != top).chain(top) {
            let i = order[slot];
            let p = &mut self.panes[i];
            let id = p.id;
            if !session::get(id).is_some_and(|s| s.window.get() == key(w)) {
                continue;
            }
            if p.host.is_none() {
                let Some(ptr) = std::ptr::NonNull::new(unsafe { xplayer_host(id) }) else {
                    continue;
                };
                // Only this NativeView owns its Canvas. The libmpv surface is a child
                // of that Canvas and remains attached to its playback session.
                p.host = unsafe { NativeView::new(ptr, w, cx) }.ok();
            }
            let Some(host) = p.host.clone() else { continue };
            if self.board.zoom.is_some_and(|z| z != id) {
                continue;
            }
            let mut r = plan.tiles[slot];
            if free {
                let saved = self
                    .board
                    .free
                    .entry(id)
                    .or_insert_with(|| r.scaled(bw.recip(), bh.recip()));
                r = saved.scaled(bw, bh);
            }
            if self.board.zoom == Some(id) {
                r = Rect::new(0., 0., bw, bh)
            }
            let area = r;
            r.x += edge;
            r.y += edge;
            r = self.board.motion.position(id, r, now);
            self.board.areas.push((id, r));
            let inset_top = (HEADER - r.y).max(0.);
            let inset_bottom = (r.y + r.h - height + MULTI_FOOT).max(0.);
            let state = &p.state;
            let video = state["phase"] == "video";
            let picked = id == self.picked;
            let title = state["title"].as_str().unwrap_or("").to_string();
            let paused = state["pause"] != false;
            let muted = state["mute"] == true;
            let show = !silent
                && front.is_none()
                && r.h - inset_bottom - inset_top >= 96.
                && r.w >= 104.
                && (self.board.hot.unwrap_or(self.picked) == id
                    || matches!(self.board.drag,Some((Drag::Seek(k,..),_,_)) if k==id));
            unsafe {
                xplayer_tile(
                    id,
                    r.w.into(),
                    r.h.into(),
                    video,
                    !paused,
                    resizing || front.is_some(),
                )
            }
            let mut pane = rect(r)
                .id(("pane", id as usize))
                .when(preview.is_some() && front == Some(id), |s| {
                    s.shadow_2xl().cursor(CursorStyle::ClosedHand)
                })
                .overflow_hidden()
                .bg(rgb(0x10141a))
                .child(host)
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .occlude()
                        .on_mouse_move(cx.listener(move |v, e: &MouseMoveEvent, w, cx| {
                            if v.board.motion.target().is_none() && v.board.hot != Some(id) {
                                v.board.hot = Some(id);
                                cx.notify()
                            }
                            v.moved(e, w, cx);
                        }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                                let toggle = v.picked == id
                                    && matches!(
                                        v.panes
                                            .iter()
                                            .find(|p| p.id == id)
                                            .and_then(|p| p.state["phase"].as_str()),
                                        Some("video" | "music")
                                    );
                                v.click = None;
                                v.select(id, w);
                                v.board.stop_motion();
                                if e.click_count == 2 {
                                    v.board.drag = None;
                                    session::post(id, "ui:zoom", "")
                                } else {
                                    v.board.drag = Some((
                                        Drag::Tile(id, toggle),
                                        e.position.x.into(),
                                        e.position.y.into(),
                                    ));
                                    session::post(id, "refresh", "")
                                }
                                cx.stop_propagation();
                                cx.notify()
                            }),
                        )
                        .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                            session::post(id, "ui:menu:root", "");
                            cx.stop_propagation()
                        }),
                );
            if !video {
                let text = match state["phase"].as_str() {
                    Some("failed") => state["error"].as_str().unwrap_or("无法播放"),
                    Some("music") => &title,
                    Some("loading") => "正在载入…",
                    _ => "等待播放",
                };
                pane = pane.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .flex()
                        .justify_center()
                        .items_center()
                        .child(text.to_owned()),
                );
            }
            if show {
                let left = if r.w > 330. { 92. } else { 32. };
                let right = if r.w > 330. { 92. } else { 33. };
                let sw = (r.w - left - right).max(1.);
                let mut pos = state["time"].as_f64().unwrap_or(0.);
                let len = state["duration"].as_f64().unwrap_or(0.);
                if let Some((Drag::Seek(target, x, sw), _, _)) = self.board.drag
                    && target == id
                {
                    pos = len * ((f32::from(w.mouse_position().x) - x) / sw).clamp(0., 1.) as f64;
                }
                let ratio = if len > 0. {
                    (pos / len).clamp(0., 1.) as f32
                } else {
                    0.
                };
                let mut titlebar = div()
                    .absolute()
                    .top(px(inset_top))
                    .left_0()
                    .w_full()
                    .h(px(34.))
                    .px(px(5.))
                    .flex()
                    .items_center()
                    .bg(rgba(0x08101ba6))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                            v.click = None;
                            v.select(id, w);
                            v.board.stop_motion();
                            v.board.drag = Some((
                                if free {
                                    Drag::Free(id, false, area)
                                } else {
                                    Drag::Tile(id, false)
                                },
                                e.position.x.into(),
                                e.position.y.into(),
                            ));
                            send(w, "refresh", "");
                            cx.notify();
                            cx.stop_propagation();
                        }),
                    )
                    .when(self.board.zoom.is_none(), |s| {
                        s.cursor(CursorStyle::OpenHand)
                    })
                    .child(
                        div()
                            .px(px(5.))
                            .rounded(px(4.))
                            .text_size(px(11.))
                            .bg(rgb(if picked { 0x2582e8 } else { 0x263445 }))
                            .child(format!("{:02}", slot + 1)),
                    )
                    .child(
                        div()
                            .ml(px(6.))
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .text_size(px(12.))
                            .child(title),
                    )
                    .child(pane_button(
                        id,
                        "mute",
                        if muted { "mute" } else { "volume" },
                        !muted,
                    ));
                if r.w >= 145. {
                    titlebar = titlebar.child(pane_button(id, "ui:detach", "detach", false))
                }
                pane = pane.child(titlebar.child(pane_button(id, "ui:close-pane", "close", false)));
                let start = r.x + left;
                let mut bottom = div()
                    .absolute()
                    .bottom(px(inset_bottom))
                    .left_0()
                    .h(px(33.))
                    .w_full()
                    .bg(rgba(0x060a11bd))
                    .flex()
                    .items_center()
                    .pl(px(3.))
                    .child(pane_button(
                        id,
                        "pause",
                        if paused { "play" } else { "pause" },
                        false,
                    ))
                    .when(r.w > 330., |s| {
                        s.child(div().ml(px(4.)).text_size(px(11.)).child(clock(pos)))
                    })
                    .child(
                        rect(Rect::new(left, 2., sw, 29.))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .child(
                                div()
                                    .w_full()
                                    .h(px(4.))
                                    .rounded(px(2.))
                                    .bg(rgba(0xffffff50))
                                    .child(
                                        div()
                                            .h_full()
                                            .rounded(px(2.))
                                            .w(relative(ratio))
                                            .bg(rgb(if picked { ACCENT } else { BRIGHT })),
                                    ),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                                    v.select(id, w);
                                    v.board.drag = Some((
                                        Drag::Seek(id, start, sw),
                                        e.position.x.into(),
                                        e.position.y.into(),
                                    ));
                                    cx.notify();
                                    cx.stop_propagation();
                                }),
                            ),
                    )
                    .child(div().flex_1());
                if r.w > 330. {
                    bottom = bottom
                        .child(
                            div()
                                .text_size(px(11.))
                                .cursor_pointer()
                                .px(px(4.))
                                .child(format!("{}×", state["speed"].as_f64().unwrap_or(1.)))
                                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                    session::post(id, "ui:menu:speed", "");
                                    cx.stop_propagation()
                                }),
                        )
                        .child(pane_button(id, "ui:fit", "fit", false))
                }
                pane = pane.child(
                    bottom
                        .child(pane_button(
                            id,
                            "ui:zoom",
                            if self.board.zoom.is_some() {
                                "restore"
                            } else {
                                "focus"
                            },
                            false,
                        ))
                        .when(free, |s| s.mr(px(14.)).pr(px(15.))),
                );
            }
            if !silent && picked {
                pane = pane.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .border_2()
                        .border_color(rgb(ACCENT)),
                );
            }
            if free && !silent {
                pane = pane.child(
                    div()
                        .absolute()
                        .right_0()
                        .bottom(px(inset_bottom))
                        .size(px(17.))
                        .cursor(CursorStyle::ResizeUpLeftDownRight)
                        .child(icon("resize", 16., TEXT))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                                v.select(id, w);
                                v.board.drag = Some((
                                    Drag::Free(id, true, area),
                                    e.position.x.into(),
                                    e.position.y.into(),
                                ));
                                cx.notify();
                                cx.stop_propagation();
                            }),
                        ),
                );
            }
            board = board.child(pane);
        }
        if !silent && self.board.zoom.is_none() && front.is_none() {
            // A divider spans the other axis. Its extent cannot be used
            // as a cut when rotating the window from landscape to portrait.
            let (a, b) = self.board.cuts.unwrap_or_else(|| {
                let mut cuts = (0.5, 0.5);
                for (axis, r) in &plan.handles {
                    if *axis != Axis::Y {
                        cuts.0 = (r.x + r.w / 2.) / bw
                    }
                    if *axis != Axis::X {
                        cuts.1 = (r.y + r.h / 2.) / bh
                    }
                }
                cuts
            });
            for (axis, mut r) in plan.handles.iter().copied() {
                r.x += edge;
                r.y += edge;
                board = board.child(
                    rect(r)
                        .flex()
                        .justify_center()
                        .items_center()
                        .cursor(match axis {
                            Axis::X => CursorStyle::ResizeLeftRight,
                            Axis::Y => CursorStyle::ResizeUpDown,
                            Axis::Both => CursorStyle::OpenHand,
                        })
                        .child(
                            div()
                                .rounded_full()
                                .w(px(match axis {
                                    Axis::X => 3.,
                                    Axis::Y => 32.,
                                    _ => 15.,
                                }))
                                .h(px(match axis {
                                    Axis::X => 32.,
                                    Axis::Y => 3.,
                                    _ => 15.,
                                }))
                                .bg(rgb(if axis == Axis::Both { ACCENT } else { 0x637083 })),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                                if e.click_count > 1 {
                                    v.board.cuts = None;
                                    v.board.drag = None
                                } else {
                                    v.board.drag = Some((
                                        Drag::Split(axis, a, b),
                                        e.position.x.into(),
                                        e.position.y.into(),
                                    ))
                                }
                                cx.notify();
                                cx.stop_propagation();
                            }),
                        ),
                );
            }
        }
        board
    }
}
