//! Bundled asset source for the desktop shell. `gpui-component`'s own `Icon` element ships
//! no SVG files by default (its README: "you can add any icons you need to your project"),
//! so this registers the app's bundled Lucide icons
//! (`crates/bins/bin-desktop/assets/icons/`, see that directory's own `LICENSE`) as `gpui`'s
//! `AssetSource` -- resolving the icon sourcing question `docs/ux/desktop-mockups/README.md` left
//! open.

pub(crate) mod icon;

use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

/// Embeds one bundled icon at `path` (relative to `assets/icons/`) under the asset path
/// `crate::assets::icon::DesktopIcon::path` hands to `gpui_component::Icon::path`.
macro_rules! icon {
    ($name:literal) => {
        (
            concat!("icons/", $name, ".svg"),
            include_bytes!(concat!("../../assets/icons/", $name, ".svg")) as &[u8],
        )
    };
}

/// Every bundled icon. A plain match table rather than `rust-embed`: a few dozen small SVGs don't need
/// a build-time directory scan.
const ICONS: &[(&str, &[u8])] = &[
    icon!("layout-dashboard"),
    icon!("align-justify"),
    icon!("wallet"),
    icon!("gauge"),
    icon!("trending-up"),
    icon!("tag"),
    icon!("tags"),
    icon!("receipt"),
    icon!("circle-user"),
    icon!("settings"),
    // The new rail nouns (#420) -- Notifications is not in the handoff's own table.
    icon!("files"),
    icon!("bell"),
    icon!("banknote"),
    icon!("package"),
    icon!("landmark"),
    icon!("credit-card"),
    icon!("chart-candlestick"),
    icon!("panel-left"),
    icon!("search"),
    icon!("plus"),
    icon!("flag"),
    // TopBar window controls (issue #162) -- not in the handoff's own "Assets" table (it lists
    // only the 10 nav icons), sourced separately from the same bundled Lucide set.
    icon!("minus"),
    icon!("square"),
    icon!("x"),
    // The top bar's Back/Forward and Undo, from the same bundled Lucide set.
    icon!("chevron-left"),
    icon!("chevron-right"),
    icon!("undo-2"),
    icon!("chevron-down"),
    // A select's open caret and the number field's up arrow.
    icon!("chevron-up"),
    // The "1e" file explorer's row icons (issue #165) -- not in the handoff's own "Assets"
    // table either (its markup embeds hand-drawn 16x16 paths, not Lucide names); these are the
    // genuine Lucide `folder`/`file` icons, stroke-normalized the same as every other bundled
    // icon here.
    icon!("folder"),
    icon!("file"),
    // The Medium Settings index page's rows (DESKTOP-119), for the pages no rail noun already
    // gives an icon. Lucide's nearest to the mockup's hand-drawn glyphs.
    icon!("sliders-horizontal"),
    icon!("monitor"),
    icon!("circle-dollar-sign"),
    icon!("refresh-cw"),
    icon!("database"),
    icon!("square-terminal"),
    icon!("info"),
    // The API key box's eye, which shows or hides the typed key (#1477).
    icon!("eye"),
    icon!("eye-off"),
];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}
