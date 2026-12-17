// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Background work: runs a closure on a thread with progress and cancel.

use sayfix_core::{Error, Job};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

pub struct Task<T> {
    pub job: Job,
    rx: Receiver<Result<T, Error>>,
}

impl<T: Send + 'static> Task<T> {
    pub fn spawn(
        _label: &str,
        ctx: &egui::Context,
        work: impl FnOnce(&Job) -> Result<T, Error> + Send + 'static,
    ) -> Self {
        let job = Job::new();
        let (tx, rx) = channel();
        let worker_job = job.clone();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("sayfix-task".into())
            .spawn(move || {
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&worker_job)))
                        .unwrap_or_else(|_| {
                            Err(Error::Other(
                                "internal error while processing; the file may be damaged".into(),
                            ))
                        });
                let _ = tx.send(result);
                ctx.request_repaint();
            });
        if let Err(e) = spawned {
            let (tx2, rx2) = channel();
            let _ = tx2.send(Err(Error::Other(format!(
                "could not start a worker thread: {e}"
            ))));
            return Task { job, rx: rx2 };
        }
        Task { job, rx }
    }

    /// Returns the result once finished.
    pub fn poll(&self) -> Option<Result<T, Error>> {
        match self.rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Err(Error::Other("the worker stopped unexpectedly".into())))
            }
        }
    }
}
