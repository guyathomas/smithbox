//! The C# graphics device's WaitAfterEachSubmit. Normally the render thread
//! keeps recording while the previous frame and resource uploads are in flight.

use std::cell::OnceCell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::ReentrantMutex;
use sb_core::app_host::crash::guarded;
use wgpu::{CommandBuffer, PollError, PollType, SubmissionIndex};

use super::Gpu;

/// How soon a wait notices a shutdown or the diagnostic being switched off.
const LOOK_UP: Duration = Duration::from_millis(50);

thread_local! {
    // A dedicated worker belongs to one viewport or resource manager for its
    // whole lifetime. The card can serve several of them at the same time.
    static CLOSING: OnceCell<Arc<AtomicBool>> = const { OnceCell::new() };
}

pub(crate) fn stop_waits_on_close(closing: &Arc<AtomicBool>) {
    CLOSING.with(|flag| flag.set(closing.clone()).expect("one owner per GPU worker"));
}

fn closing() -> bool {
    CLOSING.with(|flag| flag.get().is_some_and(|flag| flag.load(Relaxed)))
}

#[derive(Clone, Copy)]
enum Wait {
    Required,
    Diagnostic,
}

#[derive(Default)]
pub(super) struct Submissions {
    diagnose: AtomicBool,
    // Only diagnostic submissions take this lock. No card, settings or
    // problem lock is held for the wait. Poll may run callbacks on this thread.
    serial: ReentrantMutex<()>,
}

impl Gpu {
    pub(crate) fn set_wait_after_submit(&self, enabled: bool) {
        self.submissions.diagnose.store(enabled, Relaxed);
    }

    /// GPU Crash Diagnostics in viewport preferences.
    pub fn wait_after_submit(&self) -> bool {
        self.submissions.diagnose.load(Relaxed)
    }

    /// Submit one named step. With diagnostics on, wait before any other
    /// renderer thread can submit, so a driver failure still has that name.
    pub(crate) fn submit(&self, step: &'static str, commands: CommandBuffer) -> Option<SubmissionIndex> {
        if !self.wait_after_submit() {
            return self.queue.submit([commands]);
        }
        self.submit_and_wait(step, [commands], Wait::Diagnostic)
    }

    /// An empty submission marks all outstanding writes. The budget worker
    /// must wait even outside diagnostic mode, unless its project is closing.
    pub(crate) fn wait_for_uploads(&self) {
        self.submit_and_wait("finishing texture uploads", [], Wait::Required);
    }

    fn submit_and_wait(
        &self,
        step: &'static str,
        commands: impl IntoIterator<Item = CommandBuffer>,
        wait: Wait,
    ) -> Option<SubmissionIndex> {
        let mut serial = None;
        while self.wait_after_submit() && serial.is_none() {
            if closing() {
                return None;
            }
            serial = self.submissions.serial.try_lock_for(LOOK_UP);
        }
        if closing() || self.lost().is_some() {
            return None;
        }
        let Some(submitted) = guarded(|| self.queue.submit(commands)) else {
            self.submission_failed(step, "the driver failed during submission");
            return None;
        };
        let Some(submission) = submitted else {
            // A failed submit may only report a lost device when polled.
            let _ = guarded(|| self.device.poll(PollType::Poll));
            self.submission_failed(step, "the graphics card refused the commands");
            return None;
        };
        self.finish(Some(step), wait, || self.poll_once(Some(submission.clone()))).then_some(submission)
    }

    pub(super) fn wait_complete(&self, submission: Option<SubmissionIndex>) -> bool {
        self.finish(None, Wait::Required, || self.poll_once(submission.clone()))
    }

    fn poll_once(&self, submission_index: Option<SubmissionIndex>) -> Result<wgpu::PollStatus, PollError> {
        self.device.poll(PollType::Wait { submission_index, timeout: Some(LOOK_UP) })
    }

    fn finish(
        &self,
        step: Option<&str>,
        wait: Wait,
        mut poll: impl FnMut() -> Result<wgpu::PollStatus, PollError>,
    ) -> bool {
        while !closing() {
            if matches!(wait, Wait::Diagnostic) && !self.wait_after_submit() {
                return true;
            }
            let result = guarded(&mut poll);
            if closing() {
                break;
            }
            let reason = match result {
                _ if self.lost().is_some() => "the graphics card stopped answering".to_owned(),
                Some(Ok(_)) => return true,
                Some(Err(PollError::Timeout)) => continue,
                Some(Err(error)) => error.to_string(),
                None => "the driver failed during the wait".to_owned(),
            };
            if let Some(step) = step {
                self.submission_failed(step, &reason);
            }
            break;
        }
        false
    }

    fn submission_failed(&self, step: &str, reason: &str) {
        // The usual error list stops accepting entries as soon as a card is lost.
        if let Some(lost) = self.lost() {
            tracing::error!("3D view stopped while {step}: {lost}");
        } else {
            self.report(format!("GPU submission failed while {step}: {reason}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;
    use crate::gpu_core::memory_tests::gpu;

    #[test]
    fn diagnostic_submissions_complete_before_returning() {
        let Some((_alone, gpu)) = gpu() else { return };
        assert!(!gpu.wait_after_submit());
        for _ in 0..2 {
            gpu.set_wait_after_submit(true);
            let finished = Arc::new(AtomicBool::new(false));
            let done = finished.clone();
            let commands = gpu.device.create_command_encoder(&Default::default()).finish();
            commands.on_submitted_work_done(move || done.store(true, Relaxed));
            assert!(gpu.submit("drawing a test frame", commands).is_some());
            assert!(finished.load(Relaxed));
            gpu.set_wait_after_submit(false);
            assert!(!gpu.wait_after_submit());
        }
        assert!(gpu.errors().is_empty());
    }

    #[test]
    fn a_refused_submission_names_the_step() {
        let Some((_alone, gpu)) = gpu() else { return };
        gpu.set_wait_after_submit(true);
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test"),
            size: 4,
            usage: wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.clear_buffer(&buffer, 0, None);
        let commands = encoder.finish();
        // A buffer that went away after recording makes the queue reject the
        // submission without needing an actual device loss.
        buffer.destroy();
        assert!(gpu.submit("clearing a test buffer", commands).is_none());
        assert!(gpu.errors().iter().any(|error| error.contains("clearing a test buffer")));
    }

    #[test]
    fn a_failed_wait_reports_the_submission_and_the_backend_error() {
        let Some((_alone, gpu)) = gpu() else { return };
        gpu.set_wait_after_submit(true);
        assert!(!gpu.finish(Some("reading test data"), Wait::Diagnostic, || Err(PollError::CantWait)));
        assert!(gpu
            .errors()
            .iter()
            .any(|error| { error.contains("reading test data") && error.contains(&PollError::CantWait.to_string()) }));
    }

    #[test]
    fn closing_an_upload_worker_can_interrupt_a_diagnostic_wait() {
        let Some((_alone, gpu)) = gpu() else { return };
        gpu.set_wait_after_submit(true);
        // Act as a busy renderer. The worker must notice shutdown even before
        // it has been able to submit its marker.
        let busy = gpu.submissions.serial.lock();
        let worker = gpu.clone();
        let closing = Arc::new(AtomicBool::new(false));
        let flag = closing.clone();
        let (ready, started) = mpsc::channel();
        let (sent, done) = mpsc::channel();
        let upload = std::thread::spawn(move || {
            stop_waits_on_close(&flag);
            ready.send(()).unwrap();
            worker.wait_for_uploads();
            sent.send(()).unwrap();
        });
        started.recv_timeout(Duration::from_secs(5)).unwrap();
        closing.store(true, Relaxed);
        let stopped = done.recv_timeout(Duration::from_secs(5));
        drop(busy);
        upload.join().unwrap();
        stopped.unwrap();
        gpu.wait_for_uploads();
        assert!(gpu.errors().is_empty());
    }

    #[test]
    fn a_viewport_can_stop_waiting_for_a_stalled_driver_without_stopping_its_neighbors() {
        let Some((_alone, gpu)) = gpu() else { return };
        gpu.set_wait_after_submit(true);
        for wait in [Wait::Diagnostic, Wait::Required] {
            let worker = gpu.clone();
            let closed = Arc::new(AtomicBool::new(false));
            let flag = closed.clone();
            let (ready, stalled) = mpsc::channel();
            let (resumed, resume) = mpsc::channel();
            let draw = std::thread::spawn(move || {
                stop_waits_on_close(&flag);
                let mut polls = 0;
                let done = worker.finish(Some("drawing a test frame"), wait, || {
                    polls += 1;
                    assert!(polls <= 2, "continued to wait after viewport shutdown");
                    if polls == 2 {
                        ready.send(()).unwrap();
                        resume.recv_timeout(Duration::from_secs(5)).unwrap();
                    }
                    Err(PollError::Timeout)
                });
                (done, polls)
            });
            stalled.recv_timeout(Duration::from_secs(5)).unwrap();
            closed.store(true, Relaxed);
            resumed.send(()).unwrap();
            assert_eq!(draw.join().unwrap(), (false, 2));
        }
        let commands = gpu.device.create_command_encoder(&Default::default()).finish();
        assert!(gpu.submit("drawing a neighboring viewport", commands).is_some());
        assert!(gpu.wait_after_submit() && gpu.errors().is_empty());
    }
}
