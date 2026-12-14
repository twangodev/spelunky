//! Opt-in CPU frame diagnostics. Submission time is not GPU execution time.
use serde::Serialize;
use std::{collections::VecDeque, fmt::Write};

const WINDOW: usize = 240;

#[derive(Clone, Copy, Default, Serialize)]
pub struct RenderSample {
    pub acquire_ms: f64,
    pub prepare_upload_ms: f64,
    pub encode_present_ms: f64,
    pub draw_calls: usize,
    pub upload_bytes: usize,
}

#[derive(Clone, Copy, Default, Serialize)]
pub struct FrameSample {
    pub interval_ms: f64,
    pub update_ms: f64,
    pub scene_ms: f64,
    pub quads: usize,
    pub render: RenderSample,
}

#[derive(Clone, Copy, Default, Serialize)]
pub struct Distribution {
    pub mean: f64,
    pub p95: f64,
    pub p99: f64,
    pub max: f64,
}

impl Distribution {
    fn of(values: &mut [f64]) -> Self {
        if values.is_empty() {
            return Self::default();
        }
        values.sort_by(f64::total_cmp);
        let percentile = |p: f64| values[(values.len() as f64 * p).ceil() as usize - 1];
        Self {
            mean: values.iter().sum::<f64>() / values.len() as f64,
            p95: percentile(0.95),
            p99: percentile(0.99),
            max: *values.last().unwrap(),
        }
    }
}

#[derive(Default, Serialize)]
pub struct Report {
    pub samples: usize,
    pub interval_ms: Distribution,
    pub update_ms: Distribution,
    pub scene_ms: Distribution,
    pub acquire_ms: Distribution,
    pub prepare_upload_ms: Distribution,
    pub encode_present_ms: Distribution,
    pub last: FrameSample,
}

#[derive(Default)]
pub struct Profiler {
    pub enabled: bool,
    samples: VecDeque<FrameSample>,
    previous: Option<f64>,
    next_report: f64,
    pub report: Report,
    pub overlay: String,
}

impl Profiler {
    pub fn toggle(&mut self) {
        self.enabled = !self.enabled;
        self.samples.clear();
        self.previous = None;
        self.next_report = 0.0;
        self.report = Report::default();
        self.overlay.clear();
        #[cfg(target_arch = "wasm32")]
        if let Some(window) = web_sys::window() {
            let _ = js_sys::Reflect::set(
                &window,
                &"__spelunkyPerformance".into(),
                &wasm_bindgen::JsValue::NULL,
            );
        }
    }

    pub fn record(&mut self, started: f64, mut sample: FrameSample) {
        if !self.enabled || !started.is_finite() {
            return;
        }
        let Some(previous) = self.previous.replace(started) else {
            return;
        };
        if started <= previous {
            return;
        }
        sample.interval_ms = (started - previous) * 1000.0;
        if self.samples.len() == WINDOW {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
        if started < self.next_report {
            return;
        }
        self.next_report = started + 0.5;
        self.overlay.clear();
        let _ = writeln!(self.overlay, "CPU MS          AVG   P95   P99");
        let mut values = [0.0; WINDOW];
        let values = &mut values[..self.samples.len()];
        let mut write_row = |label: &str, select: fn(&FrameSample) -> f64| {
            for (value, sample) in values.iter_mut().zip(&self.samples) {
                *value = select(sample);
            }
            let row = Distribution::of(values);
            let _ = writeln!(
                self.overlay,
                "{label:<14} {:5.1} {:5.1} {:5.1}",
                row.mean, row.p95, row.p99
            );
            row
        };
        self.report = Report {
            samples: self.samples.len(),
            interval_ms: write_row("FRAME", |s| s.interval_ms),
            update_ms: write_row("UPDATE", |s| s.update_ms),
            scene_ms: write_row("SCENE", |s| s.scene_ms),
            acquire_ms: write_row("ACQUIRE", |s| s.render.acquire_ms),
            prepare_upload_ms: write_row("PREP/UPLOAD", |s| s.render.prepare_upload_ms),
            encode_present_ms: write_row("ENCODE/PRESENT", |s| s.render.encode_present_ms),
            last: sample,
        };
        let _ = write!(
            self.overlay,
            "{} QUADS  {} DRAWS  {} KB  F7 CLOSE",
            sample.quads,
            sample.render.draw_calls,
            sample.render.upload_bytes / 1024
        );
        #[cfg(target_arch = "wasm32")]
        if let Some(window) = web_sys::window()
            && let Ok(json) = serde_json::to_string(&self.report)
            && let Ok(value) = js_sys::JSON::parse(&json)
        {
            let _ = js_sys::Reflect::set(&window, &"__spelunkyPerformance".into(), &value);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn start_timer(enabled: bool) -> impl FnOnce() -> f64 {
    let start = enabled.then(std::time::Instant::now);
    move || start.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0)
}

#[cfg(target_arch = "wasm32")]
pub fn start_timer(enabled: bool) -> impl FnOnce() -> f64 {
    let now = || {
        web_sys::window()
            .and_then(|w| w.performance())
            .map_or(0.0, |p| p.now())
    };
    let start = enabled.then(now);
    move || start.map_or(0.0, |t| (now() - t).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_include_spikes_without_averaging_them_away() {
        let mut values = [1.0; 100];
        values[0] = 100.0;
        values[1] = 10.0;
        let d = Distribution::of(&mut values);
        assert_eq!((d.p95, d.p99, d.max), (1.0, 10.0, 100.0));
        assert_eq!(d.mean, 2.08);
        assert_eq!(Distribution::of(&mut []).mean, 0.0);
    }

    #[test]
    fn profiling_is_opt_in_bounded_and_resets_after_toggle() {
        let mut p = Profiler::default();
        p.record(1.0, FrameSample::default());
        assert!(p.samples.is_empty());
        p.toggle();
        for i in 0..500 {
            p.record(i as f64 / 240.0, FrameSample::default());
        }
        assert_eq!(p.samples.len(), WINDOW);
        assert!((p.report.interval_ms.mean - 1000.0 / 240.0).abs() < 1e-9);
        assert!(!p.overlay.is_empty());
        p.toggle();
        assert!(!p.enabled);
        assert!(p.samples.is_empty());
        assert!(p.overlay.is_empty());
        assert!(p.previous.is_none());
    }
}
