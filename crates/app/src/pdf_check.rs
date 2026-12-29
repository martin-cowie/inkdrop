//! Whether a drag is something inkdrop can print: exactly one PDF, judged by
//! the file's contents rather than its name.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use gpui_kit::{App, ExternalPaths, Global};

/// Enough of a file's start for `infer` to recognise any type it knows.
const HEADER_BYTES: u64 = 8192;

const PDF_MIME_TYPE: &str = "application/pdf";

/// Whether `paths` is exactly one file whose contents are a PDF.
pub fn is_single_pdf(paths: &[PathBuf]) -> bool {
    match paths {
        [path] => is_pdf(path),
        _ => false,
    }
}

fn is_pdf(path: &Path) -> bool {
    let mut header = Vec::new();
    let read = File::open(path).and_then(|file| file.take(HEADER_BYTES).read_to_end(&mut header));
    read.is_ok() && infer::get(&header).is_some_and(|kind| kind.mime_type() == PDF_MIME_TYPE)
}

/// The most recent verdict, so that a drag is inspected once and not on every
/// frame it is drawn.
#[derive(Default)]
struct LastVerdict(Option<(Vec<PathBuf>, bool)>);

impl Global for LastVerdict {}

/// Whether the drag `paths` is exactly one PDF. The files are read on the
/// first ask about a drag, and the answer is remembered while the same files
/// are dragged.
pub fn verdict(paths: &ExternalPaths, cx: &mut App) -> bool {
    let last = cx.default_global::<LastVerdict>();
    if let Some((remembered, answer)) = &last.0
        && remembered.as_slice() == paths.paths()
    {
        return *answer;
    }
    let answer = is_single_pdf(paths.paths());
    last.0 = Some((paths.paths().to_vec(), answer));
    answer
}

/// Whether the drag most recently judged by [`verdict`] was refused.
pub fn last_was_refused(cx: &App) -> bool {
    cx.try_global::<LastVerdict>()
        .and_then(|last| last.0.as_ref())
        .is_some_and(|(_, accepted)| !accepted)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("inkdrop-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }

        fn file(&self, name: &str, contents: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, contents).unwrap();
            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const PDF: &[u8] = b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n";
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    #[test]
    fn a_pdf_is_recognised_by_its_contents_not_its_name() {
        let dir = Scratch::new("pdf-by-contents");
        assert!(is_single_pdf(&[dir.file("report.pdf", PDF)]));
        assert!(is_single_pdf(&[dir.file("report.txt", PDF)]));
        assert!(!is_single_pdf(&[dir.file("report.pdf", PNG)]));
    }

    #[test]
    fn text_and_empty_files_are_not_pdfs() {
        let dir = Scratch::new("not-pdf");
        assert!(!is_single_pdf(&[dir.file("notes.txt", b"hello")]));
        assert!(!is_single_pdf(&[dir.file("empty.pdf", b"")]));
    }

    #[test]
    fn missing_files_and_directories_are_not_pdfs() {
        let dir = Scratch::new("missing");
        assert!(!is_single_pdf(&[dir.0.join("absent.pdf")]));
        assert!(!is_single_pdf(std::slice::from_ref(&dir.0)));
    }

    #[test]
    fn only_a_single_file_qualifies() {
        let dir = Scratch::new("single");
        let one = dir.file("one.pdf", PDF);
        let two = dir.file("two.pdf", PDF);
        assert!(!is_single_pdf(&[]));
        assert!(!is_single_pdf(&[one.clone(), two]));
        assert!(!is_single_pdf(&[one, dir.file("image.png", PNG)]));
    }
}
