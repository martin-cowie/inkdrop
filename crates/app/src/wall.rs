//! The window's one view: a tile for each printer, or an explanation that
//! there are none.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use bytes::Bytes;
use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui_kit::component::alert::Alert as HintAlert;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use inkdrop_core::describe::{Alert, Outcome, describe_job, describe_queue, describe_state};
use inkdrop_core::view::PrinterView;

use crate::backend::Backend;
use crate::palette::Palette;
use crate::pdf_check::{last_was_refused, verdict};
use crate::window_limits::limit_content_size;

const TILE_WIDTH: f32 = 260.0;
const TILE_HEIGHT: f32 = 292.0;
const TILE_GAP: f32 = 16.0;
const PAGE_PADDING: f32 = 24.0;
const HINT_HEIGHT: f32 = 42.0;
const MAX_COLUMNS: usize = 4;
const SCREEN_SHARE: f32 = 0.9;
const SENT_LINGER: Duration = Duration::from_secs(3);
const FINISHED_LINGER: Duration = Duration::from_secs(5);
const REFUSED_LINGER: Duration = Duration::from_millis(1300);

/// A message on a tile.
#[derive(Clone)]
struct Notice {
    text: String,
    outcome: Outcome,
}

/// What a tile is saying about the user's last job.
#[derive(Default)]
struct TileState {
    notice: Option<Notice>,
    followed_job: Option<i32>,
    clearing: Option<Task<()>>,
}

/// The window's content.
pub struct Wall {
    backend: Backend,
    printers: Vec<PrinterView>,
    tiles: HashMap<String, TileState>,
    hint_dismissed: bool,
    fitted_for: usize,
    content_limit: Option<Size<Pixels>>,
    _updates: Task<()>,
}

impl Wall {
    /// A wall that shows the printers `updates` reports, and prints on
    /// `backend`.
    pub fn new(
        backend: Backend,
        mut updates: UnboundedReceiver<Vec<PrinterView>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();
        let updates = cx.spawn(async move |this, cx| {
            while let Some(printers) = updates.next().await {
                if this
                    .update(cx, |wall, cx| wall.set_printers(printers, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        Wall {
            backend,
            printers: Vec::new(),
            tiles: HashMap::new(),
            hint_dismissed: false,
            fitted_for: 0,
            content_limit: None,
            _updates: updates,
        }
    }

    fn set_printers(&mut self, printers: Vec<PrinterView>, cx: &mut Context<Self>) {
        self.printers = printers;
        self.tiles
            .retain(|id, _| self.printers.iter().any(|printer| &printer.id == id));
        let followed: Vec<String> = self
            .tiles
            .iter()
            .filter(|(_, tile)| tile.followed_job.is_some())
            .map(|(id, _)| id.clone())
            .collect();
        for id in followed {
            self.follow_job(&id, cx);
        }
        cx.notify();
    }

    fn tile_state(&mut self, printer_id: &str) -> &mut TileState {
        self.tiles.entry(printer_id.to_owned()).or_default()
    }

    fn show(
        &mut self,
        printer_id: &str,
        text: &str,
        outcome: Outcome,
        clear_after: Option<Duration>,
        cx: &mut Context<Self>,
    ) {
        let tile = self.tile_state(printer_id);
        tile.notice = Some(Notice {
            text: text.to_owned(),
            outcome,
        });
        tile.clearing = clear_after.map(|delay| {
            let id = printer_id.to_owned();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                this.update(cx, |wall, cx| {
                    wall.tile_state(&id).notice = None;
                    cx.notify();
                })
                .ok();
            })
        });
        cx.notify();
    }

    fn follow_job(&mut self, printer_id: &str, cx: &mut Context<Self>) {
        let Some(job_id) = self
            .tiles
            .get(printer_id)
            .and_then(|tile| tile.followed_job)
        else {
            return;
        };
        let status = self
            .printers
            .iter()
            .find(|printer| printer.id == printer_id)
            .and_then(|printer| printer.status.as_ref());
        let Some(progress) = describe_job(status, job_id) else {
            return;
        };
        if progress.finished {
            self.tile_state(printer_id).followed_job = None;
            self.show(
                printer_id,
                &progress.text,
                progress.outcome,
                Some(FINISHED_LINGER),
                cx,
            );
        } else {
            self.show(printer_id, &progress.text, progress.outcome, None, cx);
        }
    }

    fn dropped(&mut self, printer_id: &str, paths: &ExternalPaths, cx: &mut Context<Self>) {
        self.tile_state(printer_id).followed_job = None;
        let acceptable = verdict(paths, cx);
        let Some(path) = paths.paths().first().filter(|_| acceptable).cloned() else {
            self.show(
                printer_id,
                "Not a PDF",
                Outcome::Invalid,
                Some(REFUSED_LINGER),
                cx,
            );
            return;
        };

        self.show(printer_id, "Sending…", Outcome::Sending, None, cx);
        let title = path.file_name().map_or_else(
            || "document.pdf".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let backend = self.backend.clone();
        let id = printer_id.to_owned();
        cx.spawn(async move |this, cx| {
            let result = print_file(&backend, &id, title, &path, cx).await;
            this.update(cx, |wall, cx| wall.printed(&id, result, cx))
                .ok();
        })
        .detach();
    }

    fn printed(
        &mut self,
        printer_id: &str,
        result: Result<Option<i32>, String>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Err(message) => self.show(
                printer_id,
                &message,
                Outcome::Failure,
                Some(SENT_LINGER),
                cx,
            ),
            Ok(None) => self.show(
                printer_id,
                "Sent to printer",
                Outcome::Success,
                Some(SENT_LINGER),
                cx,
            ),
            Ok(Some(job_id)) => {
                self.show(printer_id, "Sent to printer", Outcome::Success, None, cx);
                self.tile_state(printer_id).followed_job = Some(job_id);
                self.follow_job(printer_id, cx);
            }
        }
    }

    fn tile(
        &self,
        printer: &PrinterView,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let state = describe_state(printer.status.as_ref());
        let queue = describe_queue(printer.status.as_ref());
        let notice = self
            .tiles
            .get(&printer.id)
            .and_then(|tile| tile.notice.clone());
        let border = match state.alert {
            Some(Alert::Stopped) => palette.warn,
            Some(Alert::Unreachable) => palette.bad,
            None => palette.border,
        };
        let id = printer.id.clone();

        div()
            .id(SharedString::from(printer.id.clone()))
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .w(px(TILE_WIDTH))
            .h(px(TILE_HEIGHT))
            .p_4()
            .rounded(px(16.0))
            .border_2()
            .border_color(border)
            .bg(palette.tile)
            .text_color(palette.text)
            .text_size(px(13.0))
            .text_center()
            .drag_over::<ExternalPaths>(move |style, paths, _, cx| {
                if verdict(paths, cx) {
                    style.bg(palette.good_tint).border_color(palette.good)
                } else {
                    style.bg(palette.bad_tint).border_color(palette.bad)
                }
            })
            .on_drop(
                cx.listener(move |wall, paths: &ExternalPaths, _, cx| wall.dropped(&id, paths, cx)),
            )
            .child(refusal_cursor())
            .child(div().text_size(px(64.0)).child("🖨️"))
            .child(
                div()
                    .text_size(px(17.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.heading)
                    .child(printer.name.clone()),
            )
            .child(div().text_size(px(11.0)).child(printer.uri.clone()))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap_1()
                    .children(printer.model.clone().map(|model| div().child(model)))
                    .children(printer.formats.iter().map(|format| badge(format, palette))),
            )
            .child(div().text_color(palette.heading).child(state.text))
            .child(div().child(queue))
            .children(notice.map(|notice| {
                let colour = match notice.outcome {
                    Outcome::Sending => palette.accent,
                    Outcome::Success => palette.good,
                    Outcome::Waiting => palette.warn,
                    Outcome::Failure | Outcome::Invalid => palette.bad,
                };
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colour)
                    .child(notice.text)
            }))
    }

    fn empty(palette: Palette) -> impl IntoElement {
        div()
            .p_6()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_4()
            .child(div().text_size(px(128.0)).child("🤔"))
            .child(div().text_size(px(16.0)).child(
                "No printers that handle supported formats have been found on the network yet.",
            ))
            .text_color(palette.text)
    }
}

async fn print_file(
    backend: &Backend,
    printer_id: &str,
    title: String,
    path: &Path,
    cx: &mut AsyncApp,
) -> Result<Option<i32>, String> {
    let path = path.to_owned();
    let document = cx
        .background_spawn(async move { std::fs::read(path) })
        .await
        .map_err(|err| format!("Couldn't read the file: {err}"))?;
    backend
        .print(printer_id.to_owned(), title, Bytes::from(document))
        .await
}

fn badge(format: &'static str, palette: Palette) -> impl IntoElement {
    div()
        .px_2()
        .rounded_full()
        .bg(palette.accent_tint)
        .text_color(palette.accent)
        .text_size(px(11.0))
        .child(format)
}

/// While files are dragged over a tile that would refuse them, ask for the
/// "not allowed" cursor.
///
/// This may have no effect: the drag belongs to the operating system, which
/// chooses the cursor from the drag operation GPUI reports for the window.
fn refusal_cursor() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds, (), window, cx| {
            if !cx.has_active_drag() || !bounds.contains(&window.mouse_position()) {
                return;
            }
            if last_was_refused(cx) {
                window.set_window_cursor_style(CursorStyle::OperationNotAllowed);
            }
        },
    )
    .absolute()
    .size_full()
}

/// The smallest content size that shows `tiles` tiles, in at most
/// [`MAX_COLUMNS`] columns, with the hint banner beneath them if `hinting`.
fn size_to_fit(tiles: usize, hinting: bool) -> Size<Pixels> {
    let columns = tiles.clamp(1, MAX_COLUMNS) as f32;
    let rows = tiles.div_ceil(MAX_COLUMNS).max(1) as f32;
    let width = 2.0 * PAGE_PADDING + columns * TILE_WIDTH + (columns - 1.0) * TILE_GAP;
    let height = 2.0 * PAGE_PADDING
        + rows * TILE_HEIGHT
        + (rows - 1.0) * TILE_GAP
        + if hinting { HINT_HEIGHT } else { 0.0 };
    size(px(width), px(height))
}

impl Wall {
    /// Stops the window being made larger than its tiles (and hint) need.
    fn limit_window(&mut self, window: &mut Window) {
        let limit = size_to_fit(self.printers.len(), !self.hint_dismissed);
        if self.content_limit != Some(limit) {
            limit_content_size(window, limit);
            self.content_limit = Some(limit);
        }
    }

    /// Grows the window to show every tile, whenever there are more printers
    /// than it has been fitted for. It never shrinks the window, so a window
    /// the user has made smaller stays as they left it unless more tiles arrive.
    fn fit_window(&mut self, window: &mut Window, cx: &App) {
        let count = self.printers.len();
        if count <= self.fitted_for {
            return;
        }
        self.fitted_for = count;
        let wanted = size_to_fit(count, !self.hint_dismissed);
        let fitted = match window.display(cx) {
            Some(display) => {
                let screen = display.bounds().size;
                size(
                    wanted.width.min(screen.width * SCREEN_SHARE),
                    wanted.height.min(screen.height * SCREEN_SHARE),
                )
            }
            None => wanted,
        };
        window.resize(fitted);
    }
}

impl Render for Wall {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::for_appearance(window.appearance());
        let page = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(palette.background)
            .text_color(palette.text);

        if self.printers.is_empty() {
            return page.child(Self::empty(palette));
        }
        self.limit_window(window);
        self.fit_window(window, cx);
        let printers = self.printers.clone();
        page.child(
            div()
                .id("tiles")
                .flex()
                .flex_wrap()
                .content_start()
                .flex_1()
                .p_6()
                .gap_4()
                .overflow_y_scroll()
                .children(
                    printers
                        .iter()
                        .map(|printer| self.tile(printer, palette, cx)),
                ),
        )
        .when(!self.hint_dismissed, |page| {
            page.child(
                HintAlert::info("drop-hint", "Drop a PDF on a printer to print.")
                    .banner()
                    .border_0()
                    .on_close(cx.listener(|wall, _, _, cx| {
                        wall.hint_dismissed = true;
                        cx.notify();
                    })),
            )
        })
    }
}
