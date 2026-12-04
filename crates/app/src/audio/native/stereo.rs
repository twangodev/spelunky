//! Live stereo pan for Rodio sources, including mono and multichannel input.

use super::super::mix::source_pan_gains;
use rodio::Source;
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

pub(super) struct PanGains {
    left: AtomicU32,
    right: AtomicU32,
}
impl PanGains {
    pub(super) fn new(position: f32) -> Arc<Self> {
        let gains = source_pan_gains(position);
        Arc::new(Self {
            left: AtomicU32::new(gains[0].to_bits()),
            right: AtomicU32::new(gains[1].to_bits()),
        })
    }
    pub(super) fn set(&self, position: f32) {
        let [left, right] = source_pan_gains(position);
        self.left.store(left.to_bits(), Ordering::Relaxed);
        self.right.store(right.to_bits(), Ordering::Relaxed);
    }
    pub(super) fn get(&self, channel: usize) -> f32 {
        let bits = match channel {
            0 => self.left.load(Ordering::Relaxed),
            1 => self.right.load(Ordering::Relaxed),
            _ => unreachable!("stereo panner only has two channels"),
        };
        f32::from_bits(bits)
    }
}

pub(super) struct PanSource<S: Source> {
    input: S,
    gains: Arc<PanGains>,
    current_frame: [f32; 2],
    output_channel: usize,
}
impl<S: Source> PanSource<S> {
    pub(super) fn new(input: S, gains: Arc<PanGains>) -> Self {
        Self {
            input,
            gains,
            current_frame: [0.0; 2],
            output_channel: 2,
        }
    }
}
impl<S: Source<Item = f32>> Iterator for PanSource<S> {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if self.output_channel >= 2 {
            let channels = usize::from(self.input.channels());
            if channels == 0 {
                return None;
            }
            self.current_frame = match channels {
                1 => {
                    let sample = self.input.next()?;
                    [sample, sample]
                }
                2 => [self.input.next()?, self.input.next()?],
                _ => {
                    let mut sum = 0.0;
                    let mut count = 0;
                    for _ in 0..channels {
                        let Some(sample) = self.input.next() else {
                            break;
                        };
                        sum += sample;
                        count += 1;
                    }
                    if count == 0 {
                        return None;
                    }
                    let mono = sum / count as f32;
                    [mono, mono]
                }
            };
            self.output_channel = 0;
        }

        let result = self.current_frame[self.output_channel] * self.gains.get(self.output_channel);
        self.output_channel += 1;
        Some(result)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let (lower, upper) = self.input.size_hint();
        let input_channels = usize::from(self.input.channels()).max(1);
        let pending = 2usize.saturating_sub(self.output_channel);
        (
            (lower / input_channels).saturating_mul(2) + pending,
            upper.map(|samples| (samples / input_channels).saturating_mul(2) + pending),
        )
    }
}
impl<S: Source<Item = f32>> Source for PanSource<S> {
    fn current_span_len(&self) -> Option<usize> {
        let channels = usize::from(self.input.channels()).max(1);
        let pending = 2usize.saturating_sub(self.output_channel);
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
        self.current_frame = [0.0; 2];
        self.output_channel = 2;
        Ok(())
    }
}
