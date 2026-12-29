//! The printing machinery, on a tokio runtime of its own: GPUI's executors
//! have no tokio reactor, which the IPP, HTTP and mDNS code needs.

use std::collections::HashMap;
use std::io;
use std::sync::Arc;

use bytes::Bytes;
use futures::channel::mpsc::{self, UnboundedReceiver};
use inkdrop_core::discovery::{self, Registry};
use inkdrop_core::printing::{self, PrintError};
use inkdrop_core::status::{Monitor, Timings};
use inkdrop_core::view::{PrinterView, views};
use tokio::runtime::Runtime;
use tokio::sync::watch;

/// Discovery, status monitoring and printing, running in the background.
/// Cloning gives another handle to the same machinery; the runtime stops when
/// the last handle is dropped.
#[derive(Clone)]
pub struct Backend {
    runtime: Arc<Runtime>,
    registry: Registry,
    monitor: Monitor,
}

impl Backend {
    /// Start browsing for printers over mDNS, and also list the printers at
    /// the `configured` IPP URIs while they answer.
    ///
    /// Returns the backend and a stream of the printer list, which carries
    /// the current list first and then every change to it.
    ///
    /// # Errors
    ///
    /// If the tokio runtime can't be created.
    pub fn start(
        configured: Vec<String>,
    ) -> io::Result<(Backend, UnboundedReceiver<Vec<PrinterView>>)> {
        let runtime = Runtime::new()?;
        let (registry, _) = watch::channel(HashMap::new());
        let monitor = {
            let _entered = runtime.enter();
            discovery::spawn(registry.clone());
            discovery::spawn_configured(configured, registry.clone());
            Monitor::spawn(&registry, Timings::default())
        };
        Ok(Backend::from_parts(runtime, registry, monitor))
    }

    fn from_parts(
        runtime: Runtime,
        registry: Registry,
        monitor: Monitor,
    ) -> (Backend, UnboundedReceiver<Vec<PrinterView>>) {
        let (sender, receiver) = mpsc::unbounded();
        let mut printers = registry.subscribe();
        let mut statuses = monitor.statuses().subscribe();
        runtime.spawn(async move {
            let mut last = None;
            loop {
                let current = views(&printers.borrow_and_update(), &statuses.borrow_and_update());
                if last.as_ref() != Some(&current) {
                    if sender.unbounded_send(current.clone()).is_err() {
                        break;
                    }
                    last = Some(current);
                }
                tokio::select! {
                    changed = printers.changed() => if changed.is_err() { break },
                    changed = statuses.changed() => if changed.is_err() { break },
                }
            }
        });
        (
            Backend {
                runtime: Arc::new(runtime),
                registry,
                monitor,
            },
            receiver,
        )
    }

    /// Print the PDF `document` on the printer `printer_id`, as a job titled
    /// `title`.
    ///
    /// Resolves to the printer's `job-id`, if it gave one, or text fit
    /// to show the user explaining the failure. The returned future needs no
    /// tokio context, so any executor can poll it.
    pub fn print(
        &self,
        printer_id: String,
        title: String,
        document: Bytes,
    ) -> impl Future<Output = Result<Option<i32>, String>> + use<> {
        let registry = self.registry.clone();
        let monitor = self.monitor.clone();
        let job = self.runtime.spawn(async move {
            let printer = registry
                .borrow()
                .get(&printer_id)
                .cloned()
                .ok_or("Printer not found")?;
            match printing::print_pdf(&printer, &title, document).await {
                Ok(submitted) => {
                    if let Some(job_id) = submitted.job_id {
                        monitor.job_submitted(&printer_id, job_id);
                    }
                    Ok(submitted.job_id)
                }
                Err(PrintError::UnsupportedFormat) => {
                    Err("Printer no longer supports PDF".to_owned())
                }
                Err(err) => {
                    tracing::error!(%title, error = %err, "print job failed");
                    Err("Printer rejected the job".to_owned())
                }
            }
        });
        async move {
            job.await
                .unwrap_or_else(|_| Err("Printing failed".to_owned()))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use futures::StreamExt;
    use inkdrop_core::discovery::Printer;

    use super::*;

    fn offline_printer(id: &str, name: &str) -> Printer {
        Printer {
            id: id.to_owned(),
            name: name.to_owned(),
            uri: "ipp://127.0.0.1:1/ipp/print".parse().unwrap(),
            model: None,
            formats: vec!["PDF"],
        }
    }

    /// Run `test` on a fresh backend's own runtime, which is then dropped
    /// outside any async context, as a runtime must be.
    fn with_backend<F: Future<Output = ()>>(
        test: impl FnOnce(Backend, UnboundedReceiver<Vec<PrinterView>>) -> F,
    ) {
        let runtime = Runtime::new().unwrap();
        let registry = watch::channel(HashMap::new()).0;
        let monitor = {
            let _entered = runtime.enter();
            Monitor::spawn(&registry, Timings::default())
        };
        let (backend, updates) = Backend::from_parts(runtime, registry, monitor);
        let runtime = backend.runtime.clone();
        runtime.block_on(test(backend, updates));
    }

    async fn next(updates: &mut UnboundedReceiver<Vec<PrinterView>>) -> Vec<PrinterView> {
        tokio::time::timeout(Duration::from_secs(5), updates.next())
            .await
            .expect("timed out waiting for an update")
            .expect("updates ended")
    }

    fn list(backend: &Backend, printer: Printer) {
        backend.registry.send_modify(|map| {
            map.insert(printer.id.clone(), printer);
        });
    }

    #[test]
    fn updates_start_empty_then_follow_the_registry() {
        with_backend(async |backend, mut updates| {
            assert!(next(&mut updates).await.is_empty());

            list(&backend, offline_printer("p", "Office"));
            let listed = next(&mut updates).await;
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].name, "Office");

            backend.registry.send_modify(|map| map.clear());
            while !next(&mut updates).await.is_empty() {}
        });
    }

    #[test]
    fn a_printer_that_does_not_answer_is_reported_unreachable() {
        with_backend(async |backend, mut updates| {
            list(&backend, offline_printer("p", "Office"));
            loop {
                let listed = next(&mut updates).await;
                if listed
                    .first()
                    .and_then(|view| view.status.as_ref())
                    .is_some_and(|status| status.state == "unreachable")
                {
                    break;
                }
            }
        });
    }

    #[test]
    fn printing_to_an_unknown_printer_fails_with_a_message() {
        with_backend(async |backend, _updates| {
            let result = backend
                .print("nobody".to_owned(), "a.pdf".to_owned(), Bytes::new())
                .await;
            assert_eq!(result, Err("Printer not found".to_owned()));
        });
    }

    #[test]
    fn printing_to_a_printer_that_does_not_answer_fails_with_a_message() {
        with_backend(async |backend, _updates| {
            list(&backend, offline_printer("p", "Office"));
            let result = backend
                .print("p".to_owned(), "a.pdf".to_owned(), Bytes::new())
                .await;
            assert_eq!(result, Err("Printer rejected the job".to_owned()));
        });
    }
}
