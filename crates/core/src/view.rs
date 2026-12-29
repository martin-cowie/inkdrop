//! What a user interface needs to show about each printer: the discovered
//! details and the latest status, joined.

use std::collections::HashMap;

use crate::discovery::Printer;
use crate::status::PrinterStatus;

/// One printer as a user interface shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrinterView {
    /// The printer's [`Printer::id`].
    pub id: String,
    /// Display name.
    pub name: String,
    /// IPP URI, as text.
    pub uri: String,
    /// Model, if known.
    pub model: Option<String>,
    /// Display labels of the formats the printer accepts.
    pub formats: Vec<&'static str>,
    /// The latest status, or `None` before the first one arrives.
    pub status: Option<PrinterStatus>,
}

/// Join `printers` with their `statuses`, sorted by name.
pub fn views(
    printers: &HashMap<String, Printer>,
    statuses: &HashMap<String, PrinterStatus>,
) -> Vec<PrinterView> {
    let mut result: Vec<PrinterView> = printers
        .values()
        .map(|p| PrinterView {
            id: p.id.clone(),
            name: p.name.clone(),
            uri: p.uri.to_string(),
            model: p.model.clone(),
            formats: p.formats.clone(),
            status: statuses.get(&p.id).cloned(),
        })
        .collect();
    result.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    result
}

/// The printer URIs in a comma-separated list such as the value of
/// `INKDROP_PRINTERS`, ignoring blanks.
pub fn configured_printers(list: &str) -> Vec<String> {
    list.split(',')
        .map(str::trim)
        .filter(|uri| !uri.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn printer(id: &str, name: &str, uri: &str, formats: Vec<&'static str>) -> Printer {
        Printer {
            id: id.to_owned(),
            name: name.to_owned(),
            uri: uri.parse().unwrap(),
            model: Some("Model".to_owned()),
            formats,
        }
    }

    #[test]
    fn configured_printers_are_comma_separated() {
        assert_eq!(
            configured_printers(" ipp://a/ipp/print, ,ipp://b:1631/x,"),
            ["ipp://a/ipp/print", "ipp://b:1631/x"]
        );
        assert!(configured_printers("").is_empty());
    }

    #[test]
    fn views_are_sorted_by_name() {
        let printers = HashMap::from([
            (
                "2".to_owned(),
                printer("2", "Zebra", "ipp://z/ipp/print", vec!["PDF"]),
            ),
            (
                "1".to_owned(),
                printer("1", "Alpha", "ipp://a/ipp/print", vec!["URF", "PWG-Raster"]),
            ),
        ]);
        let result = views(&printers, &HashMap::new());
        let names: Vec<_> = result.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Zebra"]);
        assert_eq!(result[0].uri, "ipp://a/ipp/print");
        assert_eq!(result[0].formats, ["URF", "PWG-Raster"]);
        assert_eq!(result[0].status, None);
    }

    #[test]
    fn views_carry_each_printers_status() {
        let printers = HashMap::from([(
            "p".to_owned(),
            printer("p", "Office", "ipp://o/ipp/print", vec!["PDF"]),
        )]);
        let status = PrinterStatus {
            state: "idle",
            reasons: vec![],
            message: None,
            queued: 0,
            jobs: vec![],
            finished: vec![],
        };
        let statuses = HashMap::from([("p".to_owned(), status.clone())]);
        assert_eq!(views(&printers, &statuses)[0].status, Some(status));
    }
}
