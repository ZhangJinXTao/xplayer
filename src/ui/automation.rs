//! Isolated regression runner. Mouse and keyboard tests enter through GPUI's event dispatch.
use super::*;
// Background tests only exercise the fullscreen UI state. Never ask macOS
// to enter a Space, move a window, or change keyboard focus.
thread_local! {
    pub(super) static FULL:Cell<Option<Id>>=const{Cell::new(None)};
}
thread_local! {
    static POPUP:RefCell<Value>=const{RefCell::new(Value::Null)};
}
// Collect the actual menu model and route without asking AppKit to present it.
pub(super) fn record_popup(id: Id, cmd: &str) {
    let items = cmd
        .strip_prefix("ui:menu:")
        .map(|name| edit(id, |p| p.menu(name)));
    POPUP.with_borrow_mut(|v| *v = json!({"pane":id,"cmd":cmd,"items":items}));
}
pub(super) struct Script {
    dir: PathBuf,
    steps: Vec<Value>,
}
impl Script {
    pub fn load() -> Option<Self> {
        std::env::var_os("XPLAYER_DATA")?;
        let dir = PathBuf::from(std::env::var_os("XPLAYER_SMOKE_DIR")?);
        let steps = serde_json::from_slice(&std::fs::read(dir.join("steps.json")).ok()?).ok()?;
        Some(Self { dir, steps })
    }
    pub fn start(self, window: WindowHandle<Viewer>, cx: &AsyncApp) {
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(Duration::from_millis(700))
                .await;
            for step in self.steps {
                let cmd = step["cmd"].as_str().unwrap_or_default();
                let arg = step["arg"].as_str().unwrap_or_default();
                let handles = cx.update(|cx| cx.windows());
                let window = step["pane"]
                    .as_u64()
                    .and_then(session::get)
                    .and_then(|s| {
                        handles
                            .iter()
                            .find(|h| h.window_id().as_u64() == s.window.get())?
                            .downcast::<Viewer>()
                    })
                    .unwrap_or(window);
                if background() {
                    for handle in &handles {
                        let _ = handle.update(cx, |_, w, cx| {
                            w.refresh();
                            w.draw(cx).clear(cx);
                        });
                    }
                }
                match cmd {
                    "counters" => {
                        let mut rows = vec![];
                        for h in handles {
                            let Some(win) = h.downcast::<Viewer>() else {
                                continue;
                            };
                            let _ = win.update(cx, |v, w, _| {
                                for pane in &v.panes {
                                    let mut row: Value = unsafe {
                                        serde_json::from_slice(
                                            CStr::from_ptr(xplayer_probe(pane.id, c"".as_ptr()))
                                                .to_bytes(),
                                        )
                                        .unwrap()
                                    };
                                    edit(pane.id, |p| {
                                        row["skipGaps"] = json!(p.lib.skip_gaps);
                                        for k in [
                                            "time-pos",
                                            "duration",
                                            "volume",
                                            "width",
                                            "height",
                                            "video-out-params/rotate",
                                            "panscan",
                                            "container-fps",
                                            "mute",
                                            "pause",
                                            "speed",
                                            "frame-drop-count",
                                            "decoder-frame-drop-count",
                                            "hwdec-current",
                                            "video-format",
                                            "filename",
                                            "demuxer-cache-state/total-bytes",
                                        ] {
                                            row[k] = json!(p.mp.get(k))
                                        }
                                    });
                                    row["popup"] = POPUP.with_borrow(Clone::clone);
                                    row["covers"] = json!(v.covers.count());
                                    row["id"] = json!(pane.id);
                                    row["window"] = json!(key(w));
                                    row["selected"] = json!(v.picked == pane.id);
                                    row["hidden"] = json!(v.hidden);
                                    row["drag"] = json!(v.board.drag.is_some());
                                    row["free"] = json!(
                                        v.board.free.get(&pane.id).map(|r| [r.x, r.y, r.w, r.h])
                                    );
                                    row["cuts"] = json!(v.board.cuts);
                                    row["hot"] = json!(v.board.hot);
                                    row["layout"] = json!(format!("{:?}", v.board.mode));
                                    row["zoom"] = json!(v.board.zoom);
                                    row["attached"] = json!(pane.host.is_some());
                                    row["area"] = json!(
                                        v.board
                                            .areas
                                            .iter()
                                            .find(|(id, _)| *id == pane.id)
                                            .map(|(_, r)| [r.x, r.y, r.w, r.h])
                                    );
                                    row["snap"] = json!(v.board.motion.target());
                                    row["moving"] = json!(v.board.motion.front());
                                    row["dropdown"] = json!(v.board.menu);
                                    edit(pane.id, |p| {
                                        row["history"] = json!(p.lib.is_recent().then(|| {
                                            p.lib
                                                .recent
                                                .iter()
                                                .map(|p| basename(p))
                                                .collect::<Vec<_>>()
                                        }));
                                        row["listTitle"] = json!(p.lib.sidebar_title());
                                        row["listCount"] = json!(p.lib.sidebar_count());
                                    });
                                    row["full"] = json!(full(w));
                                    row["sidebar"] = json!(v.list_open(w));
                                    row["context"] = json!(v.board.context_path);
                                    row["size"] = json!([
                                        f32::from(w.viewport_size().width),
                                        f32::from(w.viewport_size().height)
                                    ]);
                                    rows.push(row);
                                }
                            });
                        }
                        std::fs::write(
                            self.dir.join(format!("{arg}.json")),
                            json!(rows).to_string(),
                        )
                        .unwrap();
                    }
                    "target" => {
                        if let Some(id) = step["pane"].as_u64() {
                            session::post(id, arg, step["value"].as_str().unwrap_or(""));
                        }
                    }
                    "close-window" => {
                        let _ = window.update(cx, |_, w, _| w.remove_window());
                    }
                    "native-fullscreen" if background() => continue,
                    "probe" => {
                        let snap = !background() && step["snapshot"] == true;
                        // A covered macOS window may have skipped its display-link tick.
                        // Render the current GPUI scene before reading the test texture.
                        #[cfg(feature = "ui-snapshots")]
                        if snap {
                            let _ = AnyWindowHandle::from(window).update(cx, |_, w, cx| {
                                w.refresh();
                                w.draw(cx).clear(cx);
                            });
                        }
                        let _ = window.update(cx, |v, w, _| {
                            let mut d = edit(v.picked, |p| crate::dispatch(p, "probe", ""));
                            let path = if snap {
                                self.dir
                                    .join(format!("{arg}-gl.png"))
                                    .to_string_lossy()
                                    .into_owned()
                            } else {
                                String::new()
                            };
                            let extra: Value = unsafe {
                                serde_json::from_slice(
                                    CStr::from_ptr(xplayer_probe(v.picked, c(&path).as_ptr()))
                                        .to_bytes(),
                                )
                                .unwrap()
                            };
                            d.as_object_mut()
                                .unwrap()
                                .extend(extra.as_object().unwrap().clone());
                            d["list"] = json!(v.list_open(w));
                            d["header"] = json!(v.top_visible(w));
                            d["side"] = json!(v.side_width(w));
                            d["full"] = json!(full(w));
                            d["footer"] = json!(!v.hidden);
                            d["displayed_time"] = v.state["time"].clone();
                            d["menus"] =
                                json!(edit(v.picked, |p| p.menu("root").as_array().unwrap().len()));
                            #[cfg(feature = "ui-snapshots")]
                            if snap {
                                w.render_to_image()
                                    .unwrap()
                                    .save(self.dir.join(format!("{arg}-ui.png")))
                                    .unwrap();
                            }
                            std::fs::write(self.dir.join(format!("{arg}.json")), d.to_string())
                                .unwrap();
                        });
                    }
                    "miss-frame" => {
                        let _ = window.update(cx, |v, _, _| {
                            edit(v.picked, |p| p.mp.simulate_missed_frame())
                        });
                    }
                    "native-fullscreen" => {
                        let _ = window.update(cx, |_, w, _| w.toggle_fullscreen());
                    }
                    "right" | "key" | "button" | "scrub" | "motion" | "press" | "release"
                    | "drag" => {
                        let _ = AnyWindowHandle::from(window).update(cx, |_, w, cx| {
                            if cmd == "key" {
                                let key = match arg {
                                    "return" => "enter",
                                    "esc" => "escape",
                                    s => s,
                                };
                                w.dispatch_event(
                                    PlatformInput::KeyDown(KeyDownEvent {
                                        keystroke: Keystroke {
                                            key: key.into(),
                                            ..Default::default()
                                        },
                                        is_held: false,
                                        prefer_character_input: false,
                                    }),
                                    cx,
                                );
                                return;
                            }
                            let sz = w.viewport_size();
                            let width = f32::from(sz.width);
                            let height = f32::from(sz.height);
                            let (x, y) = if let Some((x, y)) = arg.split_once(',') {
                                let resolve = |s: &str, length: f32| {
                                    let n = s.parse::<f32>().unwrap();
                                    if n < 0. { length + n } else { n }
                                };
                                (resolve(x, width), resolve(y, height))
                            } else if cmd == "scrub" {
                                (
                                    INSET + (width - 2. * INSET) * arg.parse::<f32>().unwrap(),
                                    height - FOOT + 13.,
                                )
                            } else {
                                match arg {
                                    "pause" => (70., height - FOOT + 48.),
                                    "next" => (110., height - FOOT + 48.),
                                    "mode" => (width - 280., height - FOOT + 48.),
                                    "speed" => (width - 236., height - FOOT + 48.),
                                    "sub" => (width - 192., height - FOOT + 48.),
                                    "mute" => (width - 156., height - FOOT + 48.),
                                    "more" => (width - 25., 20.),
                                    "open" => (width - 89., 20.),
                                    "ui:list" => (width - 57., 20.),
                                    _ => panic!("unknown button {arg}"),
                                }
                            };
                            let position = point(px(x), px(y));
                            w.dispatch_event(
                                PlatformInput::MouseMove(MouseMoveEvent {
                                    position,
                                    pressed_button: matches!(cmd, "drag" | "release")
                                        .then_some(MouseButton::Left),
                                    ..Default::default()
                                }),
                                cx,
                            );
                            if matches!(cmd, "motion" | "drag") {
                                return;
                            }
                            if cmd != "release" {
                                w.dispatch_event(
                                    PlatformInput::MouseDown(MouseDownEvent {
                                        position,
                                        button: if cmd == "right" {
                                            MouseButton::Right
                                        } else {
                                            MouseButton::Left
                                        },
                                        click_count: step["clicks"].as_u64().unwrap_or(1) as usize,
                                        modifiers: Default::default(),
                                        first_mouse: false,
                                    }),
                                    cx,
                                );
                            }
                            if cmd == "press" {
                                return;
                            }
                            w.dispatch_event(
                                PlatformInput::MouseUp(MouseUpEvent {
                                    position,
                                    button: if cmd == "right" {
                                        MouseButton::Right
                                    } else {
                                        MouseButton::Left
                                    },
                                    click_count: step["clicks"].as_u64().unwrap_or(1) as usize,
                                    modifiers: Default::default(),
                                }),
                                cx,
                            );
                        });
                    }
                    _ => {
                        let _ = window.update(cx, |_, w, _| send(w, cmd, arg));
                    }
                }
                let wait = step["wait"].as_f64().unwrap_or(0.15);
                cx.background_executor()
                    .timer(Duration::from_secs_f64(wait))
                    .await;
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    }
}
