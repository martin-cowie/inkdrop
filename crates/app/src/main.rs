//! inkdrop: drag a PDF onto a printer's tile and it prints, via IPP.

mod backend;
mod palette;
mod pdf_check;
mod wall;

use gpui_kit::*;
use inkdrop_core::{pdf, view};
use tracing_subscriber::EnvFilter;

use crate::backend::Backend;
use crate::wall::Wall;

actions!(inkdrop, [Quit]);

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("inkdrop=info,inkdrop_core=info")),
        )
        .init();

    if let Err(err) = pdf::ensure_available() {
        tracing::error!(%err, "PDFium is unavailable; cannot start");
        std::process::exit(1);
    }

    let configured =
        view::configured_printers(&std::env::var("INKDROP_PRINTERS").unwrap_or_default());
    let (backend, updates) = match Backend::start(configured) {
        Ok(started) => started,
        Err(err) => {
            tracing::error!(%err, "cannot start the printing runtime");
            std::process::exit(1);
        }
    };

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(920.0), px(640.0)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("inkdrop".into()),
                    ..TitlebarOptions::default()
                }),
                ..WindowOptions::default()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| Wall::new(backend, updates, window, cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
