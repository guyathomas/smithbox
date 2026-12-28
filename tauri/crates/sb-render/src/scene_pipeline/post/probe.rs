//! Asynchronous 16-byte readback for the rendering tool. The GPU keeps metering when the
//! preceding readback is in flight. A late callback cannot republish a disabled meter.
use parking_lot::Mutex;
use std::sync::Arc;
use wgpu::{Buffer, BufferUsages, CommandEncoder};

use crate::scene_core::SceneResources;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExposureReading {
    pub ev: f32,
    pub target_ev: f32,
    pub mean_log: f32,
}

impl ExposureReading {
    /// The precision used by ViewportCapture and the model snapshot tool.
    pub fn settled(self) -> bool {
        (self.ev - self.target_ev).abs() < 0.02
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let [ev, target_ev, mean_log, valid] =
            std::array::from_fn(|i| f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
        (valid > 0.5 && [ev, target_ev, mean_log].iter().all(|n| n.is_finite())).then_some(Self {
            ev,
            target_ev,
            mean_log,
        })
    }
}

#[derive(Default)]
struct Report {
    reading: Option<ExposureReading>,
    pending: bool,
    epoch: u64,
    light_speed: f32,
    dark_speed: f32,
}

#[derive(Default, Clone)]
pub(crate) struct Probe(Arc<Mutex<Report>>);

impl Probe {
    pub fn reading(&self) -> Option<ExposureReading> {
        self.0.lock().reading
    }

    pub fn adapting(&self) -> bool {
        let report = self.0.lock();
        let Some(reading) = report.reading else { return report.pending };
        let speed = if reading.ev > reading.target_ev { report.light_speed } else { report.dark_speed };
        // Keep redrawing a live view to half of the rendering tool's last displayed EV digit.
        (reading.ev - reading.target_ev).abs() > 0.005 && speed > 0.0
    }

    pub fn clear(&self) {
        let mut report = self.0.lock();
        report.epoch = report.epoch.wrapping_add(1);
        report.reading = None;
    }

    pub fn publish(
        &self,
        encoder: &mut CommandEncoder,
        src: &Buffer,
        target: &Buffer,
        light_speed: f32,
        dark_speed: f32,
    ) {
        let epoch = {
            let mut report = self.0.lock();
            if report.pending {
                return;
            }
            report.pending = true;
            report.light_speed = light_speed;
            report.dark_speed = dark_speed;
            report.epoch
        };
        let shared = self.clone();
        let mapped = target.clone();
        encoder.copy_buffer_to_buffer(src, 0, target, 0, 16);
        encoder.map_buffer_on_submit(target, wgpu::MapMode::Read, .., move |result| {
            let reading = if result.is_ok() {
                let reading = mapped.get_mapped_range(..).ok().and_then(|bytes| ExposureReading::decode(&bytes));
                mapped.unmap();
                reading
            } else {
                None
            };
            let mut report = shared.0.lock();
            report.pending = false;
            if report.epoch == epoch {
                report.reading = reading;
            }
        });
    }
}

pub fn staging(resources: &SceneResources) -> Option<Buffer> {
    resources.gpu.create_buffer(&wgpu::BufferDescriptor {
        label: Some("exposure readback"),
        size: 16,
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    })
}

#[test]
fn live_meter_continues_past_capture_precision_when_the_speed_allows_it() {
    let probe = Probe::default();
    for (target_ev, light_speed, dark_speed, moving) in [
        (-0.015, 0.1, 0.0, true),
        (-0.015, 0.0, 0.1, false),
        (0.015, 0.0, 0.1, true),
        (0.015, 0.1, 0.0, false),
        (0.005, 0.1, 0.1, false),
    ] {
        let reading = ExposureReading { ev: 0.0, target_ev, mean_log: -3.0 };
        assert!(reading.settled());
        *probe.0.lock() = Report { reading: Some(reading), light_speed, dark_speed, ..Default::default() };
        assert_eq!(probe.adapting(), moving);
    }
}
