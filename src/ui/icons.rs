use super::*;
use std::borrow::Cow;
pub(super) struct Symbols;
impl AssetSource for Symbols {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let (fill, d) = match path {
            "play" => (true, "M6 4Q6 2 8 3L21 11Q22.5 12 21 13L8 21Q6 22 6 20Z"),
            "pause" => (true, "M5 4H10V20H5ZM14 4H19V20H14Z"),
            "stop" => (true, "M5 5H19V19H5Z"),
            "prev" => (true, "M4 4H6.5V20H4ZM20 4V20L8 12Z"),
            "next" => (true, "M17.5 4H20V20H17.5ZM4 4L16 12L4 20Z"),
            "more" => (true, "M3 10H7V14H3ZM10 10H14V14H10ZM17 10H21V14H17Z"),
            "folder" => (
                false,
                "M2 19V5Q2 4 3 4H9L12 7H20Q22 7 22 9V18Q22 20 20 20H4Q2 20 2 19ZM3 10H21",
            ),
            "link" => (
                false,
                "M10 7L13 4A5 5 0 0 1 20 11L17 14M7 10L4 13A5 5 0 0 0 11 20L14 17M8 16L16 8",
            ),
            "list" => (false, "M4 6H5M4 12H5M4 18H5M9 6H21M9 12H21M9 18H21"),
            "full" => (false, "M4 9V4H9M15 4H20V9M20 15V20H15M9 20H4V15"),
            "exit" => (false, "M9 4V9H4M15 4V9H20M15 20V15H20M9 20V15H4"),
            "audio" => (false, "M3 10V14M7.5 6V18M12 3V21M16.5 8V16M21 10V14"),
            "volume" => (
                false,
                "M3 9H7L12 5V19L7 15H3ZM16 9Q18 12 16 15M19 6Q24 12 19 18",
            ),
            "mute" => (false, "M3 9H7L12 5V19L7 15H3ZM16 10L21 15M21 10L16 15"),
            "once" => (
                false,
                "M3 7H19L16 4M19 7L16 10M3 12V17H19M16 14L19 17L16 20",
            ),
            "loop" => (
                false,
                "M3 11V9Q3 6 6 6H20L17 3M20 6L17 9M21 13V15Q21 18 18 18H4L7 21M4 18L7 15",
            ),
            "repeat" => (
                false,
                "M3 11V9Q3 6 6 6H20L17 3M21 13V15Q21 18 18 18H4L7 21M10 11L12 9V15",
            ),
            "shuffle" => (
                false,
                "M3 6H5C11 6 13 18 18 18H21L18 15M21 18L18 21M3 18H5Q8 18 10 14M14 10Q16 6 18 6H21L18 3M21 6L18 9",
            ),
            "subs" => (
                false,
                "M2 7Q2 5 4 5H20Q22 5 22 7V17Q22 19 20 19H4Q2 19 2 17ZM6 11H9M13 11H18M6 15H12M16 15H18",
            ),
            "camera" => (
                false,
                "M3 8H7L9 5H15L17 8H21V20H3ZM16 13.5A4 4 0 1 1 8 13.5A4 4 0 1 1 16 13.5Z",
            ),
            "prefs" => (false, "M4 5H20M4 12H20M4 19H20M8 3V7M16 10V14M10 17V21"),
            "pane" => (false, "M3 4h18v16H3ZM11 4v16M14 12h5m-2.5-2.5v5"),
            "win" => (false, "M14 5H3v15h17v-8M16 5h7M19.5 1.5v7M3 10h9"),
            "detach" => (false, "M12 5H4v15h15v-8M12 12 21 3M14 3h7v7"),
            "fit" => (false, "M3 5h18v14H3ZM9 12H4m3-3-3 3 3 3m8-3h5m-3-3 3 3-3 3"),
            "resize" => (false, "M6 20L20 6M13 20L20 13"),
            "add" => (false, "M5 12H19M12 5V19"),
            "remove" => (false, "M5 12H19"),
            "up" => (false, "M5 15L12 8L19 15"),
            "down" => (false, "M5 9L12 16L19 9"),
            "save" => (false, "M12 3V15M7 10L12 15L17 10M4 15V20H20V15"),
            "close" => (false, "M6 6L18 18M18 6L6 18"),
            "listnew" => (false, "M4 6H20M4 12H12M4 18H10M18 12V20M14 16H22"),
            "gridreset" => (
                false,
                "M4 4H10V10H4ZM14 4H20V10H14ZM4 14H10V20H4ZM14 14H20V20H14Z",
            ),
            "restore" => (false, "M3 4H21V20H3ZM12 4V20M12 12H21"),
            "focus" => (
                false,
                "M5 4H19Q21 4 21 6V18Q21 20 19 20H5Q3 20 3 18V6Q3 4 5 4ZM8 15L16 9M11 9H16V13M8 11V15H13",
            ),
            "check" => (false, "M4 12L10 18L20 6"),
            "history" => (false, "M3 4V10H9M3 10A9 9 0 1 1 4 17M12 7V12L16 14"),
            "pin" => (false, "M10 3H20L18 5V11L21 14H6L10 11V5ZM13 14V21"),
            "logo" => (
                true,
                "M2 3H7.5L13 11L7 21H2L8 12ZM11 3H16L22 12L16 21H11L17 12Z",
            ),
            _ => return Ok(None),
        };
        let style = if fill {
            "fill='white'"
        } else {
            "fill='none' stroke='white' stroke-width='1.85' stroke-linecap='round' stroke-linejoin='round'"
        };
        let svg = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='24' height='24' viewBox='0 0 24 24'><path {style} d='{d}'/></svg>"
        );
        Ok(Some(Cow::Owned(svg.into_bytes())))
    }
    fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(vec![])
    }
}
pub(super) fn icon(name: &'static str, size: f32, ink: u32) -> impl IntoElement {
    svg().path(name).size(px(size)).text_color(rgb(ink))
}
