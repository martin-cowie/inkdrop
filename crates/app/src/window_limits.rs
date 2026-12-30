//! Limits on how large the user may drag a window, which GPUI cannot express.

use gpui_kit::{Pixels, Size, Window};

/// Stops the user making `window`'s content area larger than `limit`, and
/// shrinks the window to it if it is already larger.
///
/// Does nothing where the platform's window cannot be reached, which leaves the
/// window unlimited.
#[cfg(target_os = "macos")]
pub fn limit_content_size(window: &Window, limit: Size<Pixels>) {
    use objc2_app_kit::NSView;
    use objc2_foundation::NSSize;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return;
    };
    // SAFETY: GPUI documents the AppKit handle as a pointer to the window's
    // NSView, which lives as long as the window; this runs on the main thread,
    // during rendering.
    let view = unsafe { appkit.ns_view.cast::<NSView>().as_ref() };
    if let Some(native) = view.window() {
        native.setContentMaxSize(NSSize::new(limit.width.to_f64(), limit.height.to_f64()));
    }
}

/// See the macOS version.
#[cfg(not(target_os = "macos"))]
pub fn limit_content_size(_window: &Window, _limit: Size<Pixels>) {}
