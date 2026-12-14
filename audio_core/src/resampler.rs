//! Sample-rate conversion with clock-drift compensation between an input device
//! and an output device.
//!
//! Every input device runs on its own hardware clock, possibly at a different
//! nominal rate from the output device (e.g. a 16 kHz Bluetooth hands-free mic
//! feeding a 48 kHz VB-Cable). Each output stream owns one [`DriftResampler`] per
//! channel. It pulls interleaved stereo frames from that channel's ring buffer,
//! converts them to the output rate with 4-point Hermite interpolation, and nudges
//! the conversion ratio so the ring-buffer fill level stays near a small target.
//!
//! As a result:
//! * pitch and speed are correct regardless of the input/output rates,
//! * latency stays bounded instead of creeping up as the clocks drift apart,
//! * an underrun is followed by a short re-prime (with a slightly larger safety
//!   margin) instead of a continuous crackle.

use ringbuf::HeapConsumer;
use std::sync::atomic::AtomicU32;

/// Per-channel metadata shared between the input side and the output callbacks.
pub(crate) struct FeedInfo {
    /// Nominal sample rate of the frames currently being pushed into the ring.
    pub sample_rate: AtomicU32,
    /// Bumped whenever the ring buffer is replaced; tells consumers to reset state.
    pub generation: AtomicU32,
}

impl FeedInfo {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: AtomicU32::new(sample_rate),
            generation: AtomicU32::new(0),
        }
    }
}

/// Initial buffered-latency target. It's enough to absorb a typical 10 ms WASAPI period.
const INITIAL_TARGET_MS: f64 = 30.0;
/// Upper bound on the target after repeated underruns (e.g. Bluetooth jitter).
const MAX_TARGET_MS: f64 = 120.0;
/// Maximum ratio correction applied for drift (±0.5 % ≈ ±9 cents, inaudible in practice).
const MAX_CORRECTION: f64 = 0.005;
/// Smoothing of the fill-level estimate per callback (~0.5 s time constant at 10 ms periods).
const FILL_SMOOTHING: f64 = 0.02;

pub(crate) struct DriftResampler {
    generation: u32,
    primed: bool,
    /// Last four input frames: interpolation happens between `hist[1]` and `hist[2]`.
    hist: [(f32, f32); 4],
    /// Fractional read position between `hist[1]` and `hist[2]`.
    frac: f64,
    fill_ema: f64,
    target_ms: f64,
}

impl DriftResampler {
    pub fn new() -> Self {
        Self {
            generation: 0,
            primed: false,
            hist: [(0.0, 0.0); 4],
            frac: 0.0,
            fill_ema: 0.0,
            target_ms: INITIAL_TARGET_MS,
        }
    }

    /// Clears all state; called when the underlying ring buffer was replaced.
    pub fn reset(&mut self, generation: u32) {
        *self = Self::new();
        self.generation = generation;
    }

    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// Resamples frames from `cons` and **adds** them into `out` (one entry per output frame).
    ///
    /// Real-time safe: no allocation, no locking.
    pub fn mix_into(
        &mut self,
        cons: &mut HeapConsumer<f32>,
        in_rate: u32,
        out_rate: u32,
        out: &mut [(f32, f32)],
    ) {
        let in_rate = in_rate.max(1) as f64;
        let out_rate = out_rate.max(1) as f64;
        let base_step = in_rate / out_rate;

        let target = (self.target_ms / 1000.0 * in_rate).max(32.0);
        let mut avail = (cons.len() / 2) as f64;

        if !self.primed {
            // Wait (outputting silence) until a safety margin has accumulated.
            if avail < target {
                return;
            }
            self.primed = true;
            self.hist = [(0.0, 0.0); 4];
            self.frac = 0.0;
            self.fill_ema = avail;
        }

        // A stall (e.g. output device hiccup) left too much audio queued: drop the
        // excess so latency snaps back to the target instead of staying high.
        let block_in_frames = out.len() as f64 * base_step;
        let max_fill = target * 3.0 + block_in_frames;
        if avail > max_fill {
            let excess_frames = (avail - target) as usize;
            cons.skip(excess_frames * 2);
            avail = (cons.len() / 2) as f64;
            self.fill_ema = avail;
        }

        self.fill_ema += FILL_SMOOTHING * (avail - self.fill_ema);
        let err = ((self.fill_ema - target) / target).clamp(-1.0, 1.0);
        // Fuller than the target → read slightly faster, and vice versa.
        let step = base_step * (1.0 + err * MAX_CORRECTION);

        for o in out.iter_mut() {
            while self.frac >= 1.0 {
                if cons.len() < 2 {
                    // Underrun: go back to priming with a larger margin.
                    self.primed = false;
                    self.target_ms = (self.target_ms * 1.5).min(MAX_TARGET_MS);
                    return;
                }
                let l = cons.pop().unwrap_or(0.0);
                let r = cons.pop().unwrap_or(0.0);
                self.hist = [self.hist[1], self.hist[2], self.hist[3], (l, r)];
                self.frac -= 1.0;
            }

            let t = self.frac as f32;
            let [p0, p1, p2, p3] = self.hist;
            o.0 += hermite(p0.0, p1.0, p2.0, p3.0, t);
            o.1 += hermite(p0.1, p1.1, p2.1, p3.1, t);
            self.frac += step;
        }
    }
}

/// 4-point, 3rd-order Hermite (Catmull-Rom) interpolation between `p1` and `p2`.
#[inline]
fn hermite(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let c1 = 0.5 * (p2 - p0);
    let c2 = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3;
    let c3 = 0.5 * (p3 - p0) + 1.5 * (p1 - p2);
    ((c3 * t + c2) * t + c1) * t + p1
}

#[cfg(test)]
mod tests {
    use super::*;
    use ringbuf::HeapRb;

    fn push_frames(prod: &mut ringbuf::HeapProducer<f32>, n: usize, value: f32) {
        for _ in 0..n {
            prod.push(value).unwrap();
            prod.push(value).unwrap();
        }
    }

    #[test]
    fn outputs_silence_until_primed() {
        let (mut prod, mut cons) = HeapRb::<f32>::new(65536).split();
        let mut rs = DriftResampler::new();
        push_frames(&mut prod, 100, 0.5); // < 30 ms at 48 kHz
        let mut out = vec![(0.0, 0.0); 64];
        rs.mix_into(&mut cons, 48_000, 48_000, &mut out);
        assert!(out.iter().all(|&(l, r)| l == 0.0 && r == 0.0));
        assert_eq!(cons.len(), 200, "nothing consumed while priming");
    }

    #[test]
    fn converts_rate_without_losing_level() {
        // 16 kHz in → 48 kHz out: each input frame should yield ~3 output frames.
        let (mut prod, mut cons) = HeapRb::<f32>::new(65536).split();
        let mut rs = DriftResampler::new();
        push_frames(&mut prod, 1000, 0.25); // above the 480-frame target, below the drop cap
        let before = cons.len() / 2;
        let mut out = vec![(0.0, 0.0); 960];
        rs.mix_into(&mut cons, 16_000, 48_000, &mut out);
        let consumed = before - cons.len() / 2;
        assert!((318..=324).contains(&consumed), "consumed {consumed} frames");
        // After the 4-frame history warm-up (~12 output frames), a DC input stays DC.
        assert!(out[15..].iter().all(|&(l, r)| (l - 0.25).abs() < 1e-4 && (r - 0.25).abs() < 1e-4));
    }

    #[test]
    fn drops_excess_latency() {
        let (mut prod, mut cons) = HeapRb::<f32>::new(65536).split();
        let mut rs = DriftResampler::new();
        push_frames(&mut prod, 1500, 0.1);
        let mut out = vec![(0.0, 0.0); 480];
        rs.mix_into(&mut cons, 48_000, 48_000, &mut out); // primes
        push_frames(&mut prod, 20_000, 0.1); // simulate a long output stall
        rs.mix_into(&mut cons, 48_000, 48_000, &mut out);
        let target = (INITIAL_TARGET_MS / 1000.0 * 48_000.0) as usize;
        assert!(cons.len() / 2 <= target, "fill {} should be back near {target}", cons.len() / 2);
    }

    #[test]
    fn underrun_reprimes_with_larger_margin() {
        let (mut prod, mut cons) = HeapRb::<f32>::new(65536).split();
        let mut rs = DriftResampler::new();
        push_frames(&mut prod, 1500, 0.1);
        let mut out = vec![(0.0, 0.0); 4000]; // ask for more than is buffered
        rs.mix_into(&mut cons, 48_000, 48_000, &mut out);
        assert!(!rs.primed);
        assert!(rs.target_ms > INITIAL_TARGET_MS);
    }

    #[test]
    fn drift_correction_speeds_up_when_overfull() {
        let (mut prod, mut cons) = HeapRb::<f32>::new(65536).split();
        let mut rs = DriftResampler::new();
        // Well over the 1440-frame target but under the drop cap (3x target + one block).
        push_frames(&mut prod, 9000, 0.1);
        rs.fill_ema = 9000.0;
        rs.primed = true;
        let before = cons.len() / 2;
        let mut out = vec![(0.0, 0.0); 4800];
        rs.mix_into(&mut cons, 48_000, 48_000, &mut out);
        let consumed = before - cons.len() / 2;
        assert!(consumed > 4800, "consumed {consumed}, expected a slight speed-up");
    }
}
