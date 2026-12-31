//! Named playlists persist separately from the temporary open-file queue.
use crate::library::{Library, basename};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    #[default]
    Manual,
    Episode,
    Name,
    Added,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    pub path: String,
    pub(crate) added: u64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Playlist {
    pub id: u64,
    pub name: String,
    pub items: Vec<Entry>,
    pub index: usize,
    pub order: Order,
    pub descending: bool,
    pub positions: BTreeMap<String, f64>,
}

impl Playlist {
    pub fn title(&self) -> &str {
        if self.id == 0 {
            "临时列表"
        } else if self.name == RECENT {
            "最近观看（自建）"
        } else {
            &self.name
        }
    }
    pub fn paths(&self) -> Vec<String> {
        self.items.iter().map(|v| v.path.clone()).collect()
    }
    pub fn add(&mut self, files: Vec<String>) {
        let seq = self.items.iter().map(|e| e.added).max().unwrap_or(0);
        let empty = self.items.is_empty();
        self.items
            .extend(files.into_iter().enumerate().map(|(i, path)| Entry {
                path,
                added: seq + 1 + i as u64,
            }));
        self.sort();
        if empty {
            self.index = 0;
        }
    }
    pub fn sort(&mut self) {
        let active = self.items.get(self.index).map(|e| e.added);
        match self.order {
            Order::Manual => return,
            Order::Episode => self
                .items
                .sort_by_cached_key(|e| (episode_key(&basename(&e.path)), e.added)),
            Order::Name => self
                .items
                .sort_by_cached_key(|e| (basename(&e.path).to_lowercase(), e.added)),
            Order::Added => self.items.sort_by_key(|e| e.added),
        }
        if self.descending {
            self.items.reverse()
        }
        self.index = active
            .and_then(|id| self.items.iter().position(|e| e.added == id))
            .unwrap_or(0);
    }
    pub fn move_row(&mut self, from: usize, to: usize) {
        if from == to || from >= self.items.len() || to >= self.items.len() {
            return;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        if self.index == from {
            self.index = to;
        } else if from < self.index && self.index <= to {
            self.index -= 1;
        } else if to <= self.index && self.index < from {
            self.index += 1;
        }
        self.order = Order::Manual;
        self.descending = false;
    }
    pub fn remove(&mut self, i: usize) {
        let removed = self.items.remove(i);
        if !self.items.iter().any(|e| e.path == removed.path) {
            self.positions.remove(&removed.path);
        }
        if i < self.index {
            self.index -= 1
        }
        self.index = self.index.min(self.items.len().saturating_sub(1));
    }
}

pub const RECENT: &str = "最近观看";
impl Library {
    pub fn is_recent(&self) -> bool {
        self.viewing == 0 && !self.show_queue
    }
    pub fn sidebar_title(&self) -> &str {
        if self.is_recent() {
            RECENT
        } else {
            self.viewed().title()
        }
    }
    pub fn sidebar_count(&self) -> usize {
        if self.is_recent() {
            self.recent.len()
        } else {
            self.viewed().items.len()
        }
    }
    pub fn sidebar_paths(&self) -> Vec<String> {
        if self.is_recent() {
            self.recent.clone()
        } else {
            self.viewed().paths()
        }
    }
    pub fn select_list(&mut self, id: u64) {
        self.viewing = id;
        self.show_queue = false;
    }
    // Keep the decoder and timestamp alive when its named list goes away.
    pub fn detach_current(&mut self, path: String) {
        if !path.is_empty() {
            if let Some(idx) = self.temporary.items.iter().position(|v| v.path == path) {
                self.temporary.index = idx;
            } else {
                self.temporary.add(vec![path.clone()]);
                // add() can re-sort the queue, so the new entry need not be last.
                self.temporary.index = self
                    .temporary
                    .items
                    .iter()
                    .position(|v| v.path == path)
                    .expect("just inserted");
            }
        }
        self.playing = 0;
    }

    pub fn has_list(&self, id: u64) -> bool {
        id == 0 || self.playlists.iter().any(|p| p.id == id)
    }
    pub fn list(&self, id: u64) -> &Playlist {
        if id == 0 {
            return &self.temporary;
        }
        self.playlists
            .iter()
            .find(|v| v.id == id)
            .expect("validated playlist id")
    }
    pub fn list_mut(&mut self, id: u64) -> &mut Playlist {
        if id == 0 {
            return &mut self.temporary;
        }
        self.playlists
            .iter_mut()
            .find(|v| v.id == id)
            .expect("validated playlist id")
    }
    pub fn current(&self) -> &Playlist {
        self.list(self.playing)
    }
    pub fn viewed(&self) -> &Playlist {
        self.list(self.viewing)
    }
    pub fn positions_for_playback(&self) -> &BTreeMap<String, f64> {
        if self.playing == 0 {
            &self.positions
        } else {
            &self.current().positions
        }
    }
    pub fn playback_progress(&mut self) -> &mut BTreeMap<String, f64> {
        if self.playing == 0 {
            &mut self.positions
        } else {
            &mut self.list_mut(self.playing).positions
        }
    }
    pub fn clear_progress(&mut self) {
        self.positions.clear();
        self.position_order.clear();
        for p in &mut self.playlists {
            p.positions.clear();
        }
    }
    pub fn validate_lists(&mut self) {
        self.next_list = self.next_list.max(1);
        if !self.has_list(self.playing) {
            self.playing = 0;
        }
        if !self.has_list(self.viewing) {
            self.viewing = 0;
        }
        for list in &mut self.playlists {
            list.index = list.index.min(list.items.len().saturating_sub(1));
            self.next_list = self.next_list.max(list.id.saturating_add(1));
        }
    }
    pub fn name_list(&mut self, name: &str, create: bool, copy: bool) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() || name.chars().any(char::is_control) || name.chars().count() > 80 {
            return Err("请输入 1 至 80 个字符的列表名称".into());
        }
        if name == RECENT
            || name == "临时列表"
            || self
                .playlists
                .iter()
                .any(|p| p.name == name && (create || p.id != self.viewing))
        {
            return Err("列表名称已存在".into());
        }
        if create {
            let id = self.next_list;
            self.next_list = id.checked_add(1).ok_or("无法创建列表")?;
            let mut list = Playlist {
                id,
                name: name.into(),
                order: Order::Episode,
                ..Default::default()
            };
            if copy && self.is_recent() {
                list.order = Order::Manual;
                list.add(self.recent.clone());
            } else if copy {
                list.items = self.viewed().items.clone();
                list.index = self.viewed().index;
                list.sort();
            }
            self.playlists.push(list);
            self.select_list(id);
        } else {
            if self.viewing == 0 {
                return Err("内置列表不能重命名".into());
            }
            self.list_mut(self.viewing).name = name.into();
        }
        Ok(())
    }
}

fn number(c: char) -> Option<u64> {
    match c {
        '零' | '〇' => Some(0),
        '一' => Some(1),
        '二' | '两' => Some(2),
        '三' => Some(3),
        '四' => Some(4),
        '五' => Some(5),
        '六' => Some(6),
        '七' => Some(7),
        '八' => Some(8),
        '九' => Some(9),
        '０'..='９' => Some((c as u32 - '０' as u32) as u64),
        _ => c.to_digit(10).map(u64::from),
    }
}
fn unit(c: char) -> Option<u64> {
    match c {
        '十' => Some(10),
        '百' => Some(100),
        '千' => Some(1000),
        '万' => Some(10000),
        _ => None,
    }
}

// Parse both grouped numerals (一百零二) and digit strings (零一、02, S01E03).
pub fn episode_key(name: &str) -> String {
    use std::fmt::Write;
    let mut key = String::new();
    let mut chars = name.chars().peekable();
    while let Some(&c) = chars.peek() {
        if number(c).is_none() && unit(c).is_none() {
            key.extend(c.to_lowercase());
            chars.next();
            continue;
        }
        let (mut acc, mut group, mut digits) = (0u64, 0u64, 0u64);
        while let Some(&c) = chars.peek() {
            if let Some(d) = number(c) {
                digits = digits.saturating_mul(10).saturating_add(d);
            } else if let Some(u) = unit(c) {
                if u == 10000 {
                    acc = acc.saturating_add(group.saturating_add(digits).max(1).saturating_mul(u));
                    group = 0;
                } else {
                    group = group.saturating_add(digits.max(1).saturating_mul(u));
                }
                digits = 0;
            } else {
                break;
            }
            chars.next();
        }
        let _ = write!(
            key,
            "{:020}",
            acc.saturating_add(group).saturating_add(digits)
        );
    }
    key
}

// Preserve hand-authored playlist order and unrelated multi-file selections.
pub fn sort_series(files: &mut [String]) {
    if files.len() < 2 {
        return;
    }
    let family = |s: &str| episode_key(&basename(s)).replace(|c: char| c.is_ascii_digit(), "");
    let first = family(&files[0]);
    if files.iter().all(|p| family(p) == first) {
        files.sort_by_cached_key(|p| episode_key(&basename(p)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detached_media_follows_sorted_queue() {
        for (desc, prior) in [(false, "Z.mp4"), (true, "A.mp4")] {
            let mut l = Library::default();
            l.temporary.order = Order::Name;
            l.temporary.descending = desc;
            l.temporary.add(vec![prior.into()]);
            l.detach_current("M.mp4".into());
            assert_eq!(l.current().items[l.current().index].path, "M.mp4");
            l.detach_current("M.mp4".into());
            assert_eq!(l.current().items.len(), 2);
        }
    }

    #[test]
    fn episodes() {
        for (a, b) in [
            ("第九集", "第十集"),
            ("第十集", "第十一集"),
            ("二十", "一百零二"),
            ("S01E09", "S01E10"),
            ("S01E10", "S02E01"),
            ("第二季 第十二集", "第十季 第一集"),
            ("第2集", "第十一集"),
            ("009", "10"),
            ("第一百集", "第一百零一集"),
        ] {
            assert!(episode_key(a) < episode_key(b), "{a} < {b}");
        }
        assert_eq!(episode_key("第０２集"), episode_key("第二集"));
    }
    #[test]
    fn order_and_identity() {
        let mut l = Library::default();
        l.name_list("剧集", true, false).unwrap();
        let id = l.viewing;
        assert!(l.name_list("剧集", true, false).is_err());
        let p = l.list_mut(id);
        p.add(vec!["第十集".into(), "第二集".into(), "第一集".into()]);
        assert_eq!(p.paths(), ["第一集", "第二集", "第十集"]);
        p.index = 1;
        p.move_row(0, 2);
        assert_eq!(p.index, 0);
        p.add(vec!["第四集".into()]);
        assert_eq!(p.paths(), ["第二集", "第十集", "第一集", "第四集"]);
        p.order = Order::Added;
        p.sort();
        assert_eq!(p.index, 1);
        p.order = Order::Episode;
        p.descending = true;
        p.sort();
        assert_eq!(p.paths(), ["第十集", "第四集", "第二集", "第一集"]);
        assert_eq!(p.index, 2);
    }
}
