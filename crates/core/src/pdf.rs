//! Rasterises PDF pages with PDFium, loaded at runtime from
//! `PDFIUM_DYNAMIC_LIB_PATH`, the app bundle, the directory `build.rs`
//! downloaded it to, or a system-wide install.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use pdfium_render::prelude::*;
use tracing::info;

/// One rasterized PDF page, ready for raster encoding.
pub struct RenderedPage {
    /// Width of the bitmap, in pixels.
    pub width_px: u32,
    /// Height of the bitmap, in pixels.
    pub height_px: u32,
    /// Width of the PDF page, in points (1/72 inch).
    pub width_pts: f32,
    /// Height of the PDF page, in points (1/72 inch).
    pub height_pts: f32,
    /// Packed RGB8, row-major, 3 bytes per pixel, no row padding.
    pub rgb: Vec<u8>,
}

/// Why a PDF couldn't be rendered.
#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    /// PDFium couldn't load the document or render a page.
    #[error("PDFium error: {0}")]
    Pdfium(#[from] PdfiumError),
}

static INSTANCE: OnceLock<Pdfium> = OnceLock::new();

/// PDFium can only be bound once per process, so concurrent first calls to
/// `ensure_available` are serialised rather than racing to bind.
static BINDING: Mutex<()> = Mutex::new(());

fn pdfium() -> &'static Pdfium {
    if let Some(instance) = INSTANCE.get() {
        return instance;
    }
    ensure_available().expect(
        "PDFium was verified available at startup via ensure_available(); this should not fail",
    );
    INSTANCE
        .get()
        .expect("ensure_available() caches the instance")
}

/// Binds the first of `candidates` that loads, or else a system-wide install.
fn bind_first(candidates: &[PathBuf]) -> Result<Pdfium, PdfiumError> {
    let bindings = candidates
        .iter()
        .find_map(|library| Pdfium::bind_to_library(library).ok())
        .map_or_else(Pdfium::bind_to_system_library, Ok)?;
    Ok(Pdfium::new(bindings))
}

/// Verifies PDFium can be loaded and caches the bound instance, so a missing
/// or blocked library (e.g. macOS Gatekeeper quarantining `libpdfium.dylib`)
/// is reported clearly at startup instead of surfacing mid-print.
///
/// # Errors
///
/// [`PdfiumError`] if the library can't be loaded from
/// `PDFIUM_DYNAMIC_LIB_PATH`, the app bundle, the directory `build.rs`
/// downloaded it to, or a system-wide install.
pub fn ensure_available() -> Result<(), PdfiumError> {
    let _guard = BINDING.lock().unwrap_or_else(PoisonError::into_inner);
    if INSTANCE.get().is_none() {
        let _ = INSTANCE.set(bind_first(&pdfium_library_candidates())?);
    }
    Ok(())
}

fn pdfium_library_candidates() -> Vec<PathBuf> {
    library_candidates(
        std::env::var("PDFIUM_DYNAMIC_LIB_PATH").ok(),
        std::env::current_exe().ok().as_deref(),
        option_env!("INKDROP_PDFIUM_LIB_DIR"),
    )
}

/// Where to look for the PDFium library, best first. A `configured` directory
/// (`PDFIUM_DYNAMIC_LIB_PATH`) is the only one, so that a mistake in it is not
/// hidden by another copy. Otherwise: the `Frameworks` directory of the app
/// bundle holding `executable`, then `downloaded`, where `build.rs` put it.
fn library_candidates(
    configured: Option<String>,
    executable: Option<&Path>,
    downloaded: Option<&str>,
) -> Vec<PathBuf> {
    let dirs = match configured {
        Some(dir) => vec![dir],
        None => {
            let bundled = executable
                .and_then(bundle_frameworks)
                .and_then(|dir| dir.to_str().map(str::to_owned));
            bundled
                .into_iter()
                .chain(downloaded.map(str::to_owned))
                .collect()
        }
    };
    dirs.into_iter()
        .map(|dir| Pdfium::pdfium_platform_library_name_at_path(&dir))
        .collect()
}

/// `Contents/Frameworks` of the macOS app bundle whose `Contents/MacOS` holds
/// `executable`, if it is in one.
fn bundle_frameworks(executable: &Path) -> Option<PathBuf> {
    let contents = executable
        .parent()
        .filter(|dir| dir.ends_with("Contents/MacOS"))?
        .parent()?;
    Some(contents.join("Frameworks"))
}

/// Render every page of `pdf_bytes` to an RGB8 bitmap at `dpi` dots per inch,
/// returning the pages in order. Progress is logged per page; the caller's
/// tracing span identifies the job.
///
/// # Errors
///
/// [`RenderError::Pdfium`] if `pdf_bytes` isn't a readable PDF or a page
/// fails to render.
///
/// # Panics
///
/// If PDFium can't be loaded; call [`ensure_available`] first to report that
/// as an error instead.
pub fn render_pages(pdf_bytes: &[u8], dpi: f32) -> Result<Vec<RenderedPage>, RenderError> {
    let document = pdfium().load_pdf_from_byte_slice(pdf_bytes, None)?;
    let total_pages = document.pages().len();

    document
        .pages()
        .iter()
        .enumerate()
        .map(|(index, page)| {
            let width_pts = page.width().value;
            let height_pts = page.height().value;
            let width_px = ((width_pts / 72.0) * dpi).round().max(1.0) as i32;
            let height_px = ((height_pts / 72.0) * dpi).round().max(1.0) as i32;

            info!(
                page = index + 1,
                total_pages, width_px, height_px, "rendering page"
            );

            let bitmap = page.render_with_config(
                &PdfRenderConfig::new()
                    .set_fixed_size(width_px, height_px)
                    .use_print_quality(true)
                    .clear_before_rendering(true)
                    .set_clear_color(PdfColor::WHITE),
            )?;

            let rgba = bitmap.as_rgba_bytes();
            let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
            for pixel in rgba.as_chunks::<4>().0 {
                rgb.extend_from_slice(&pixel[..3]);
            }

            Ok(RenderedPage {
                width_px: width_px as u32,
                height_px: height_px as u32,
                width_pts,
                height_pts,
                rgb,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{self, A4};

    fn library_in(dir: &str) -> PathBuf {
        Pdfium::pdfium_platform_library_name_at_path(dir)
    }

    const BUNDLED: &str = "/Applications/Inkdrop.app/Contents/MacOS/Inkdrop";

    #[test]
    fn pdfium_is_sought_in_the_bundle_then_the_download_directory() {
        let candidates = library_candidates(None, Some(Path::new(BUNDLED)), Some("/downloaded"));

        assert_eq!(
            candidates,
            [
                library_in("/Applications/Inkdrop.app/Contents/Frameworks"),
                library_in("/downloaded"),
            ]
        );
    }

    #[test]
    fn a_configured_directory_replaces_the_bundled_and_downloaded_ones() {
        let candidates = library_candidates(
            Some("/opt/pdfium".to_owned()),
            Some(Path::new(BUNDLED)),
            Some("/downloaded"),
        );

        assert_eq!(candidates, [library_in("/opt/pdfium")]);
    }

    #[test]
    fn an_executable_outside_an_app_bundle_has_no_bundled_pdfium() {
        let candidates =
            library_candidates(None, Some(Path::new("/target/debug/Inkdrop")), Some("/d"));

        assert_eq!(candidates, [library_in("/d")]);
        assert!(library_candidates(None, None, None).is_empty());
    }

    #[test]
    fn the_downloaded_library_is_available() {
        assert!(
            option_env!("INKDROP_PDFIUM_LIB_DIR").is_some(),
            "build.rs should have downloaded PDFium"
        );
        ensure_available().expect("PDFium should load");
    }

    #[test]
    fn binding_a_missing_library_fails() {
        // Other tests in this process may already have bound PDFium, which
        // makes every later binding fail regardless of the library, so the
        // assertions run in a fresh copy of this test binary.
        const ISOLATED: &str = "INKDROP_ISOLATED_TEST";
        if std::env::var_os(ISOLATED).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "pdf::tests::binding_a_missing_library_fails",
                    "--test-threads=1",
                ])
                .env(ISOLATED, "1")
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success(),
                "{stdout}{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(
                stdout.contains("1 passed"),
                "the isolated test did not run: {stdout}"
            );
            return;
        }

        // Falls back to a system-wide PDFium, which the test machines lack.
        let missing = [PathBuf::from("/nonexistent/libpdfium.so")];
        assert!(matches!(
            bind_first(&missing),
            Err(PdfiumError::LoadLibraryError(_))
        ));
        assert!(matches!(
            bind_first(&[]),
            Err(PdfiumError::LoadLibraryError(_))
        ));
    }

    #[test]
    fn renders_each_page_at_the_requested_resolution() {
        test_support::init_tracing();
        let pdf = test_support::pdf(&[A4, (612.0, 792.0)]);

        let pages = render_pages(&pdf, 72.0).unwrap();

        assert_eq!(pages.len(), 2);
        let a4 = &pages[0];
        assert_eq!((a4.width_px, a4.height_px), (595, 842));
        assert_eq!((a4.width_pts, a4.height_pts), A4);
        assert_eq!(a4.rgb.len(), 595 * 842 * 3);
        assert_eq!((pages[1].width_px, pages[1].height_px), (612, 792));

        // The red square spans 10-30pt from the bottom-left; rows run top down.
        let pixel = |x: usize, y_from_bottom: usize| {
            let offset = ((842 - 1 - y_from_bottom) * 595 + x) * 3;
            &a4.rgb[offset..offset + 3]
        };
        assert_eq!(pixel(20, 20), [255, 0, 0]);
        assert_eq!(pixel(300, 400), [255, 255, 255]);

        let doubled = render_pages(&pdf, 144.0).unwrap();
        assert_eq!((doubled[0].width_px, doubled[0].height_px), (1190, 1684));
    }

    #[test]
    fn tiny_pages_render_at_least_one_pixel() {
        let pages = render_pages(&test_support::pdf(&[(1.0, 1.0)]), 10.0).unwrap();
        assert_eq!((pages[0].width_px, pages[0].height_px), (1, 1));
    }

    #[test]
    fn rejects_bytes_that_are_not_a_pdf() {
        let err = render_pages(b"not a pdf", 72.0).err().expect("should fail");
        assert!(err.to_string().starts_with("PDFium error: "), "{err}");
    }
}
