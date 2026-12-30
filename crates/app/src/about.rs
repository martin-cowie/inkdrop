//! The About window: icon, name, version, build date and copyright.

use std::sync::Arc;

use gpui_kit::*;

use crate::palette::Palette;

const LIGHT_LOGO: &[u8] = include_bytes!("../../../assets/logo.png");
const DARK_LOGO: &[u8] = include_bytes!("../../../assets/logo-dark.png");
const VERSION: &str = env!("CARGO_PKG_VERSION");
const BUILD_DATE: &str = env!("INKDROP_BUILD_DATE");
const COPYRIGHT: &str = "© 2026 Martin Cowie";

struct OpenAbout(AnyWindowHandle);

impl Global for OpenAbout {}

struct About {
    light_logo: Arc<Image>,
    dark_logo: Arc<Image>,
}

/// Opens the About window, or brings it to the front if it is already open.
///
/// The work is deferred because this is called from an action dispatched
/// inside an update of the active window, which cannot be updated again until
/// that update finishes.
pub fn show(cx: &mut App) {
    cx.defer(open_or_raise);
}

fn open_or_raise(cx: &mut App) {
    let existing = cx.try_global::<OpenAbout>().map(|open| open.0);
    if let Some(window) = existing
        && window
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(320.0), px(380.0)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("About Inkdrop".into()),
            ..TitlebarOptions::default()
        }),
        is_resizable: false,
        is_minimizable: false,
        ..WindowOptions::default()
    };
    let opened = gpui_kit::open_window(options, cx, |_, cx| {
        cx.new(|_| About {
            light_logo: png(LIGHT_LOGO),
            dark_logo: png(DARK_LOGO),
        })
    });
    cx.spawn(async move |cx| match opened.await {
        Ok((window, _)) => {
            let _ = cx.update(|cx| cx.set_global(OpenAbout(window)));
        }
        Err(err) => tracing::error!(%err, "cannot open the About window"),
    })
    .detach();
}

fn png(bytes: &[u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))
}

impl About {
    fn logo(&self, appearance: WindowAppearance) -> Arc<Image> {
        let result = match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => &self.dark_logo,
            WindowAppearance::Light | WindowAppearance::VibrantLight => &self.light_logo,
        };
        result.clone()
    }
}

impl Render for About {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::for_appearance(window.appearance());
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .size_full()
            .gap_2()
            .bg(palette.background)
            .text_color(palette.text)
            .child(img(self.logo(window.appearance())).size(px(128.0)))
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.heading)
                    .child("Inkdrop"),
            )
            .child(div().child(format!("Version {VERSION}")))
            .child(div().child(format!("Built {BUILD_DATE}")))
            .child(div().mt_2().text_size(px(11.0)).child(COPYRIGHT))
    }
}
