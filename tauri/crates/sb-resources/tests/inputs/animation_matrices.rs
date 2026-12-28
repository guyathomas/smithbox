//! Compare an entire sequence with one C# recording. Both programs use the
//! system's trigonometry, which can round differently across glibc releases.

use sb_io::Matrix4x4;

pub struct AnimationMatrices {
    recordings: Vec<Vec<u8>>,
    at: usize,
    tolerance: f32,
}

impl AnimationMatrices {
    pub fn new(original: Vec<u8>, glibc241: Vec<u8>, non_linux_tolerance: f32) -> Self {
        assert_eq!(original.len(), glibc241.len());
        assert_eq!(original.len() % 64, 0);
        let (recordings, tolerance) = if cfg!(target_os = "linux") {
            (vec![original, glibc241], 0.0)
        } else {
            (vec![original], non_linux_tolerance)
        };
        Self { recordings, at: 0, tolerance }
    }

    pub fn check(&mut self, matrix: &Matrix4x4, what: impl Fn() -> String) {
        for actual in matrix.rows().iter().flat_map(|row| [row.x, row.y, row.z, row.w]) {
            let at = self.at;
            let expected = |recording: &[u8]| f32::from_le_bytes(recording[at..at + 4].try_into().unwrap());
            let first = expected(&self.recordings[0]);
            // A rejected recording stays rejected, even at the next pose or playback step.
            self.recordings.retain(|recording| {
                let value = expected(recording);
                actual.to_bits() == value.to_bits()
                    || actual.is_nan() && value.is_nan()
                    || (actual - value).abs() <= self.tolerance * value.abs().max(1.0)
            });
            assert!(!self.recordings.is_empty(), "{} at byte {at}, got {actual}, expected {first}", what());
            self.at += 4;
        }
    }

    pub fn finish(self) {
        assert_eq!(self.at, self.recordings[0].len(), "Not everything was compared.");
    }
}
