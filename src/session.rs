//! Main-thread registry. Decoder callbacks only carry an immutable pane id.
//! There is one persistent library, including when several panes save on the same tick.
use crate::{Player, library::Library, preview::Preview};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

pub type Id = u64;
pub type Request = (Id, String, String);
pub type Queue = async_channel::Sender<Request>;
pub struct Session {
    pub id: Id,
    pub window: Cell<Id>,
    pub tx: RefCell<Queue>,
    pub player: RefCell<Player>,
    pub preview: RefCell<Preview>,
    cursor: RefCell<Option<Cursor>>,
}
struct Cursor {
    list: u64,
    entry: u64,
    index: usize,
    path: String,
}
thread_local! {
    static NEXT:Cell<Id>=const{Cell::new(1)};
    static MAP:RefCell<BTreeMap<Id,Rc<Session>>>=const{RefCell::new(BTreeMap::new())};
    static PROFILE:RefCell<Library>=RefCell::new(Library::load());
}
pub fn get(id: Id) -> Option<Rc<Session>> {
    MAP.with_borrow(|m| m.get(&id).cloned())
}
pub fn all() -> Vec<Rc<Session>> {
    MAP.with_borrow(|m| m.values().cloned().collect())
}
pub fn post(id: Id, cmd: &str, arg: &str) {
    if let Some(s) = get(id) {
        let _ = s.tx.borrow().try_send((id, cmd.into(), arg.into()));
    }
}
pub fn refresh_all() {
    let mut windows = BTreeSet::new();
    for s in all() {
        if windows.insert(s.window.get()) {
            post(s.id, "refresh", "")
        }
    }
}
pub fn fallback_sound() {
    let sessions = all();
    let active = |p: &Player| p.loaded || p.pending;
    if !sessions.iter().any(|s| {
        let p = s.player.borrow();
        active(&p) && !p.mp.status.muted.get()
    }) {
        // Only restore a stream muted by startup policy. Never undo an
        // explicit mute or silence another stream the user enabled.
        if let Some(next) = sessions
            .iter()
            .find(|s| {
                let p = s.player.borrow();
                active(&p) && p.automatic_mute
            })
            .or_else(|| sessions.iter().find(|s| s.player.borrow().automatic_mute))
        {
            let mut p = next.player.borrow_mut();
            if p.mp.set("mute", "no").is_ok() {
                p.automatic_mute = false;
            }
        }
    }
    refresh_all()
}
fn reconcile_sound() {
    let sessions = all();
    if !sessions.iter().any(|s| {
        let p = s.player.borrow();
        (p.loaded || p.pending) && p.automatic_mute
    }) {
        return;
    }
    let mut transfer = false;
    for s in sessions {
        let mut p = s.player.borrow_mut();
        if !p.loaded && !p.pending && !p.mp.status.muted.get() && p.mp.set("mute", "yes").is_ok() {
            p.automatic_mute = true;
            transfer = true;
        }
    }
    if transfer {
        fallback_sound()
    }
}
pub fn count() -> usize {
    MAP.with_borrow(|m| m.len())
}
fn primary(id: Id) -> bool {
    MAP.with_borrow(|m| m.keys().next() == Some(&id))
}
pub fn create(window: Id, tx: Queue) -> Result<Id, String> {
    let id = NEXT.with(|n| n.replace(n.get() + 1));
    let first = count() == 0;
    let lib = PROFILE.with_borrow_mut(|p| {
        let mut l = Library::default();
        local_defaults(&mut l, p);
        if first {
            l.temporary = std::mem::take(&mut p.temporary);

            l.playing = p.playing;
        }
        l
    });
    let mut player = Player::new(id, lib)?;
    if !first {
        player.mp.set("mute", "yes")?;
        player.automatic_mute = true;
    }
    let s = Rc::new(Session {
        id,
        player: RefCell::new(player),
        window: Cell::new(window),
        tx: RefCell::new(tx),
        preview: Default::default(),
        cursor: Default::default(),
    });
    MAP.with_borrow_mut(|map| map.insert(id, s));
    Ok(id)
}
pub fn close(id: Id) {
    if get(id).is_none() {
        return;
    }
    edit_inner(id, true, Player::shutdown);
    // Stop routing all requests (including audio handoff and frame callbacks)
    // before transferring the raw mpv handle to the cleanup queue.
    let slot = MAP.with_borrow_mut(|m| m.remove(&id)).unwrap();
    if count() > 0 {
        slot.player.borrow_mut().mp.retire()
    } else {
        slot.player.borrow_mut().mp.release_video()
    }
    unsafe { crate::ui::xplayer_shutdown(id) }
}
fn local_defaults(to: &mut Library, from: &Library) {
    to.volume = from.volume;
    to.speed = from.speed;
    to.mode = from.mode;
    to.sub_size = from.sub_size;
    to.hardware = from.hardware;
    to.eq = from.eq;
    to.audio_lang.clone_from(&from.audio_lang);
    to.sub_lang.clone_from(&from.sub_lang);
}
// Move shared collections instead of cloning a large playlist per frame.
// The live queue, playback settings and selected track stay local.
fn exchange(a: &mut Library, b: &mut Library) {
    macro_rules! swap { ($($field:ident),*) => {$(std::mem::swap(&mut a.$field,&mut b.$field);)*} }
    swap!(
        recent,
        watched,
        recent_cleared,
        list_cleared,
        position_order,
        opened,
        cleared_at,
        positions,
        marks,
        favorites,
        playlists,
        next_list,
        custom_keys,
        remember,
        resume,
        auto_folder,
        hide_bar,
        skip_gaps,
        auto_play,
        interval,
        capture,
        last,
        index
    );
}
fn restore_cursor(l: &mut Library, c: &mut Option<Cursor>) -> bool {
    let mut changed = false;
    if !l.has_list(l.viewing) {
        l.viewing = 0;
        changed = true;
    }
    if let Some(cur) = c.as_ref().filter(|cur| cur.list == l.playing) {
        let idx = l
            .has_list(cur.list)
            .then(|| {
                let list = l.current();
                if list
                    .items
                    .get(cur.index)
                    .is_some_and(|e| e.added == cur.entry && e.path == cur.path)
                {
                    Some(cur.index)
                } else {
                    list.items
                        .iter()
                        .position(|e| e.added == cur.entry && e.path == cur.path)
                }
            })
            .flatten();
        if let Some(idx) = idx {
            changed |= idx != cur.index;
            l.list_mut(cur.list).index = idx;
        } else {
            // A different window removed the playing entry. Keep its stream alive.
            l.detach_current(cur.path.clone());
            *c = None;
            changed = true;
        }
    }
    if !l.has_list(l.playing) {
        l.playing = 0;
        changed = true;
    }
    changed
}
fn remember_cursor(l: &Library, c: &mut Option<Cursor>) {
    if l.playing != 0 {
        let index = l.current().index;
        if let Some(e) = l.current().items.get(index) {
            if !c.as_ref().is_some_and(|v| {
                v.list == l.playing && v.index == index && v.entry == e.added && v.path == e.path
            }) {
                *c = Some(Cursor {
                    list: l.playing,
                    index,
                    entry: e.added,
                    path: e.path.clone(),
                });
            }
            return;
        }
    }
    *c = None;
}
pub fn edit<T>(id: Id, f: impl FnOnce(&mut Player) -> T) -> T {
    edit_inner(id, false, f)
}
fn edit_inner<T>(id: Id, closing: bool, f: impl FnOnce(&mut Player) -> T) -> T {
    let s = get(id).expect("live session");
    let mut player = s.player.borrow_mut();
    let playing = player.loaded || player.pending;
    let result = PROFILE.with_borrow_mut(|shared| {
        let p = &mut *player;
        p.primary = primary(id);
        exchange(&mut p.lib, shared);
        let mut cursor = s.cursor.borrow_mut();
        if restore_cursor(&mut p.lib, &mut cursor) {
            p.revision += 1;
        }
        let result = f(p);
        remember_cursor(&p.lib, &mut cursor);
        let save = std::mem::take(&mut p.needs_save);
        if save && primary(id) {
            local_defaults(shared, &p.lib);
            shared.playing = p.lib.playing;
            shared.viewing = p.lib.viewing;
        }
        exchange(&mut p.lib, shared);
        if save {
            shared.validate_lists();
            if let Err(e) = shared.save() {
                p.say(format!("存储设置失败 · {e}"))
            }
        }
        result
    });
    let changed = playing != (player.loaded || player.pending);
    let edited = std::mem::take(&mut player.lists_changed);
    drop(player);
    if !closing && count() > 1 {
        if changed {
            reconcile_sound()
        }
        if edited {
            for other in all().into_iter().filter(|s| s.id != id) {
                other.player.borrow_mut().revision += 1;
            }
            refresh_all()
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn temporary_queue_and_settings_are_private() {
        let (mut profile, mut a, mut b) =
            (Library::default(), Library::default(), Library::default());
        exchange(&mut profile, &mut a);
        a.temporary.add(vec!["A".into()]);
        a.speed = 1.25;
        a.name_list("Shared", true, false).unwrap();
        exchange(&mut profile, &mut a);
        exchange(&mut profile, &mut b);
        assert!(b.temporary.items.is_empty());
        assert_eq!(b.speed, 1.);
        assert_eq!(b.playlists[0].name, "Shared");
        b.temporary.add(vec!["B".into()]);
        exchange(&mut profile, &mut b);
        exchange(&mut profile, &mut a);
        assert_eq!(a.temporary.paths(), ["A"]);
        assert_eq!(a.speed, 1.25);
    }
    #[test]
    fn playing_entry_follows_edits_in_another_window() {
        let mut l = Library::default();
        l.temporary.add(vec!["keep.mp4".into()]);
        l.name_list("Drama", true, false).unwrap();
        l.playing = l.viewing;
        l.list_mut(l.playing)
            .add(vec!["3.mp4".into(), "2.mp4".into()]);
        let mut cursor = None;
        remember_cursor(&l, &mut cursor);
        l.list_mut(l.playing).add(vec!["1.mp4".into()]);
        l.list_mut(l.playing).index = 0;
        assert!(restore_cursor(&mut l, &mut cursor));
        assert_eq!(l.current().index, 1);
        remember_cursor(&l, &mut cursor);
        l.playlists.clear();
        assert!(restore_cursor(&mut l, &mut cursor));
        assert_eq!((l.playing, l.viewing), (0, 0));
        assert_eq!(l.temporary.paths(), ["keep.mp4", "2.mp4"]);
        assert_eq!(l.current().index, 1);
    }
}
