use std::collections::VecDeque;

use sb_core::app_host::crash::guarded;

use super::manager::Shared;
use super::queue::Taken;

/// Gives back the budget of textures once the graphics card has them.
///
/// wgpu frees the memory that a texture is copied from when it finds that the submission is done, and it only looks for that when
/// something is submitted or the device is polled. While a viewport draws that happens all the time, but textures are
/// loaded without one too, so this thread waits for the card itself. Others can submit meanwhile unless GPU diagnostics are on.
pub(super) fn run(shared: &Shared) {
    while let Taken::Item(first) = shared.uploads.take(0, None) {
        let mut shares = VecDeque::from([first]);
        // Those that came while it waited for the last ones
        shares.append(&mut shared.uploads.take_all());
        guarded(|| shared.gpu.wait_for_uploads());
        drop(shares);
    }
}
