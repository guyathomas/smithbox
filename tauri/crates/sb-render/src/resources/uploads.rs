use std::collections::VecDeque;
use std::time::Duration;

use sb_core::app_host::crash::guarded;
use wgpu::{PollError, PollType};

use super::manager::Shared;
use super::queue::Taken;

/// How soon the thread notices that it is to end while the card is busy
const LOOK_UP: Duration = Duration::from_millis(50);

/// Gives back the budget of textures once the graphics card has them.
///
/// wgpu frees the memory that a texture is copied from when it finds that the submission is done, and it only looks for that when
/// something is submitted or the device is polled. While a viewport draws that happens all the time, but textures are
/// loaded without one too, so this thread waits for the card itself. That holds nobody up: others can submit meanwhile.
pub(super) fn run(shared: &Shared) {
    while let Taken::Item(first) = shared.uploads.take(0, None) {
        let mut shares = VecDeque::from([first]);
        // Those that came while it waited for the last ones
        shares.append(&mut shared.uploads.take_all());
        guarded(|| wait_for_uploads(shared));
        drop(shares);
    }
}

/// Waits until everything is done that was submitted so far. An empty submission says what that is, because uploads don't tell
/// their number.
fn wait_for_uploads(shared: &Shared) {
    let gpu = &shared.gpu;
    let Some(submission) = gpu.queue.submit([]) else { return };
    loop {
        let wait = PollType::Wait { submission_index: Some(submission.clone()), timeout: Some(LOOK_UP) };
        let is_waiting = matches!(gpu.device.poll(wait), Err(PollError::Timeout));
        if !is_waiting || gpu.lost().is_some() || shared.is_closing() {
            return;
        }
    }
}
