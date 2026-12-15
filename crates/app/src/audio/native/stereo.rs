//! Live stereo pan for Rodio sources, including mono and multichannel input.

use super::super::mix::source_pan_gains;
use rodio::Source;
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

pub(super) struct PanGains {
    channels: [AtomicU32; 2],
}
impl PanGains {
    pub(super) fn new(position: f32) -> Arc<Self> {
        Arc::new(Self {
            channels: source_pan_gains(position).map(|gain| AtomicU32::new(gain.to_bits())),
        })
    }
    pub(super) fn set(&self, position: f32) {
        for (channel, gain) in self.channels.iter().zip(source_pan_gains(position)) {
            channel.store(gain.to_bits(), Ordering::Relaxed);
        }
    }
    pub(super) fn get(&self, channel: usize) -> f32 {
        f32::from_bits(self.channels[channel].load(Ordering::Relaxed))
    }
}

pub(super) struct PanSource<S: Source> {
    input: S,
    gains: Arc<PanGains>,
    pending_right: Option<f32>,
}
impl<S: Source> PanSource<S> {
    pub(super) fn new(input: S, gains: Arc<PanGains>) -> Self {
        Self {
            input,
            gains,
            pending_right: None,
        }
    }
}
impl<S: Source<Item = f32>> Iterator for PanSource<S> {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(right) = self.pending_right.take() {
            return Some(right * self.gains.get(1));
        }
        let [left, right] = match self.input.channels() {
            0 => return None,
            1 => [self.input.next()?; 2],
            2 => [self.input.next()?, self.input.next()?],
            channels => {
                let mut sum = 0.0;
                let mut count = 0;
                for sample in self.input.by_ref().take(usize::from(channels)) {
                    sum += sample;
                    count += 1;
                }
                if count == 0 {
                    return None;
                }
                [sum / count as f32; 2]
            }
        };
        self.pending_right = Some(right);
        Some(left * self.gains.get(0))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let (lower, upper) = self.input.size_hint();
        let input_channels = usize::from(self.input.channels()).max(1);
        let pending = usize::from(self.pending_right.is_some());
        (
            (lower / input_channels).saturating_mul(2) + pending,
            upper.map(|samples| (samples / input_channels).saturating_mul(2) + pending),
        )
    }
}
impl<S: Source<Item = f32>> Source for PanSource<S> {
    fn current_span_len(&self) -> Option<usize> {
        let channels = usize::from(self.input.channels()).max(1);
        let pending = usize::from(self.pending_right.is_some());
        self.input
            .current_span_len()
            .map(|samples| (samples / channels).saturating_mul(2) + pending)
    }
    fn channels(&self) -> rodio::ChannelCount {
        2
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.input.sample_rate()
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        self.input.total_duration()
    }
    fn try_seek(&mut self, pos: std::time::Duration) -> Result<(), rodio::source::SeekError> {
        self.input.try_seek(pos)?;
        self.pending_right = None;
        Ok(())
    }
}
