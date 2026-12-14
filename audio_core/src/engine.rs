use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};
use ringbuf::{HeapConsumer, HeapProducer, HeapRb};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use std::f32::consts::FRAC_PI_4;

use crate::config::{ChannelConfig, EngineConfig, MAX_AUX_CHANNELS, MIN_AUX_CHANNELS};
use crate::effects::{AudioEffect, EffectConfig};
use crate::resampler::{DriftResampler, FeedInfo};

/// A thread-safe atomic f32 implementation using AtomicU32 bit representation.
pub struct AtomicF32 {
    bits: AtomicU32,
}

impl AtomicF32 {
    pub fn new(value: f32) -> Self {
        Self {
            bits: AtomicU32::new(value.to_bits()),
        }
    }

    pub fn load(&self, ordering: Ordering) -> f32 {
        f32::from_bits(self.bits.load(ordering))
    }

    pub fn store(&self, value: f32, ordering: Ordering) {
        self.bits.store(value.to_bits(), ordering);
    }
}

type EffectChain = Vec<Box<dyn AudioEffect>>;
type SampleConsumerSlot = Arc<Mutex<Option<HeapConsumer<f32>>>>;

/// Default sample rate assumed for a strip until a device is attached.
const DEFAULT_SAMPLE_RATE: u32 = 44100;
/// Effect slots reserved up front on the audio side so `Push` normally never allocates.
const CHAIN_CAPACITY: usize = 64;
const COMMAND_QUEUE_CAPACITY: usize = 256;
const RETIRE_QUEUE_CAPACITY: usize = 256;
/// Per-channel input → output ring size, in interleaved stereo samples.
const CHANNEL_RING_SAMPLES: usize = 32768;
const VIZ_RING_SAMPLES: usize = 4096;
/// Pre-reserved output mix buffer (frames). Larger device periods reallocate once.
const MIX_BUFFER_FRAMES: usize = 16384;

/// Recovers the guard from a poisoned mutex instead of silently skipping work.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn f32_frame_to_stereo(frame: &[f32]) -> (f32, f32) {
    match frame.len() {
        0 => (0.0, 0.0),
        1 => {
            let s = if frame[0].is_finite() { frame[0] } else { 0.0 };
            (s, s)
        }
        _ => {
            let l = if frame[0].is_finite() { frame[0] } else { 0.0 };
            let r = if frame[1].is_finite() { frame[1] } else { 0.0 };
            (l, r)
        }
    }
}

fn i16_frame_to_stereo(frame: &[i16]) -> (f32, f32) {
    let scale = 1.0_f32 / (i16::MAX as f32);
    match frame.len() {
        0 => (0.0, 0.0),
        1 => {
            let s = frame[0] as f32 * scale;
            let s = if s.is_finite() { s } else { 0.0 };
            (s, s)
        }
        _ => {
            let l = frame[0] as f32 * scale;
            let r = frame[1] as f32 * scale;
            (
                if l.is_finite() { l } else { 0.0 },
                if r.is_finite() { r } else { 0.0 },
            )
        }
    }
}

// ---------------------------------------------------------------------------
// Effect chain plumbing
// ---------------------------------------------------------------------------
//
// Each strip keeps two copies of its effect chain:
//
// * a control-side mirror (`effects_control`) that the UI/CLI list, edit and
//   serialise, and
// * the audio-side chain inside `EffectRunner`, which owns the live DSP state
//   (delay lines, filter memory, LFO phases).
//
// Edits made to the mirror are forwarded to the audio side through a lock-free
// SPSC command queue. Parameter tweaks travel as `Update(index, config)` and
// are applied in place via `AudioEffect::apply_config`, so DSP state survives
// a dial drag. Effects removed on the audio thread go back through a second
// queue so their memory is freed on a control thread, never in the callback.

enum EffectCommand {
    Push(Box<dyn AudioEffect>),
    Replace(usize, Box<dyn AudioEffect>),
    Remove(usize),
    Update(usize, EffectConfig),
    ReplaceAll(EffectChain),
}

/// Items handed back from the audio thread purely so they are dropped elsewhere.
#[allow(dead_code)]
enum Retired {
    Effect(Box<dyn AudioEffect>),
    Chain(EffectChain),
}

struct EffectRunner {
    chain: EffectChain,
    commands: HeapConsumer<EffectCommand>,
    retired: HeapProducer<Retired>,
}

impl EffectRunner {
    fn apply_pending(&mut self) {
        while let Some(cmd) = self.commands.pop() {
            self.apply(cmd);
        }
    }

    fn apply(&mut self, cmd: EffectCommand) {
        match cmd {
            // Capacity is reserved, so this only reallocates beyond CHAIN_CAPACITY effects.
            EffectCommand::Push(fx) => self.chain.push(fx),
            EffectCommand::Replace(index, fx) => match self.chain.get_mut(index) {
                Some(slot) => {
                    let old = std::mem::replace(slot, fx);
                    self.retire(Retired::Effect(old));
                }
                None => self.retire(Retired::Effect(fx)),
            },
            EffectCommand::Remove(index) => {
                if index < self.chain.len() {
                    let old = self.chain.remove(index);
                    self.retire(Retired::Effect(old));
                }
            }
            EffectCommand::Update(index, config) => {
                if let Some(fx) = self.chain.get_mut(index) {
                    fx.apply_config(&config);
                }
            }
            EffectCommand::ReplaceAll(mut new_chain) => {
                std::mem::swap(&mut self.chain, &mut new_chain);
                self.retire(Retired::Chain(new_chain));
            }
        }
    }

    fn retire(&mut self, item: Retired) {
        // The control side drains this queue after every edit, so it is never full in
        // practice. If it somehow is, the item is dropped here as a last resort.
        let _ = self.retired.push(item);
    }

    #[inline]
    fn process(&mut self, mut stereo: (f32, f32)) -> (f32, f32) {
        for fx in self.chain.iter_mut() {
            stereo = fx.process_stereo(stereo);
        }
        stereo
    }
}

/// Control-side stand-in for a custom effect that has no `EffectConfig`.
/// The real instance lives (and runs) on the audio thread.
struct OpaqueEffect {
    name: &'static str,
}

impl AudioEffect for OpaqueEffect {
    fn process_stereo(&mut self, stereo: (f32, f32)) -> (f32, f32) {
        stereo
    }
    fn reset(&mut self) {}
    fn name(&self) -> &'static str {
        self.name
    }
}

/// Represents an individual audio channel strip (Volume, Mute, Enabled state, and Effects Chain).
pub struct ChannelStrip {
    pub name: Mutex<Arc<str>>,
    pub volume: Arc<AtomicF32>,
    pub pan: AtomicU32,
    pub muted: Arc<AtomicBool>,
    pub enabled: Arc<AtomicBool>,
    pub send_to_master: Arc<AtomicBool>,
    pub send_to_monitor: Arc<AtomicBool>,
    /// Sample rate of the attached input device; new effects are built for this rate.
    sample_rate: AtomicU32,
    /// Control-side mirror of the chain (what the UI lists, edits and serialises).
    effects_control: Mutex<EffectChain>,
    /// Sends chain edits to the audio thread.
    command_tx: Mutex<HeapProducer<EffectCommand>>,
    /// Audio-side chain. While a stream runs only its callback locks this (with
    /// `try_lock`), so the lock is uncontended. Control code takes it only when no
    /// stream is draining the command queue (no device, queue full, rate change).
    runner: Mutex<EffectRunner>,
    /// Effects removed by the audio thread, dropped on a control thread.
    retired_rx: Mutex<HeapConsumer<Retired>>,
}

impl ChannelStrip {
    pub fn new(name: impl Into<Arc<str>>, volume: f32, enabled: bool) -> Self {
        let (command_tx, commands) = HeapRb::<EffectCommand>::new(COMMAND_QUEUE_CAPACITY).split();
        let (retired, retired_rx) = HeapRb::<Retired>::new(RETIRE_QUEUE_CAPACITY).split();

        Self {
            name: Mutex::new(name.into()),
            volume: Arc::new(AtomicF32::new(volume)),
            pan: AtomicU32::new(0.0_f32.to_bits()),
            muted: Arc::new(AtomicBool::new(false)),
            enabled: Arc::new(AtomicBool::new(enabled)),
            send_to_master: Arc::new(AtomicBool::new(true)),
            send_to_monitor: Arc::new(AtomicBool::new(false)),
            sample_rate: AtomicU32::new(DEFAULT_SAMPLE_RATE),
            effects_control: Mutex::new(Vec::new()),
            command_tx: Mutex::new(command_tx),
            runner: Mutex::new(EffectRunner {
                chain: Vec::with_capacity(CHAIN_CAPACITY),
                commands,
                retired,
            }),
            retired_rx: Mutex::new(retired_rx),
        }
    }

    fn sanitize_pan(val: f32) -> f32 {
        if val.is_finite() {
            val.clamp(-1.0, 1.0)
        } else {
            0.0
        }
    }

    pub fn set_pan(&self, val: f32) {
        self.pan
            .store(Self::sanitize_pan(val).to_bits(), Ordering::Relaxed);
    }

    pub fn get_pan(&self) -> f32 {
        Self::sanitize_pan(f32::from_bits(self.pan.load(Ordering::Relaxed)))
    }

    /// Constant-power stereo gains `(left_gain, right_gain)` for `pan` in `-1.0..=1.0`.
    pub fn pan_gains(&self) -> (f32, f32) {
        let p = self.get_pan();
        // Map [-1.0, 1.0] -> [0.0, PI/2]
        let angle = (p + 1.0) * FRAC_PI_4;
        (angle.cos(), angle.sin())
    }

    /// Runs a block of frames through effects, volume and pan, handing each result to `sink`.
    ///
    /// This is what the audio callback uses: pending chain edits are applied once per
    /// block and the chain is locked once (uncontended), not per frame.
    pub fn process_frames<I, F>(&self, frames: I, mut sink: F)
    where
        I: Iterator<Item = (f32, f32)>,
        F: FnMut((f32, f32)),
    {
        // If control code holds the runner (rare, see `runner` docs), pass the block dry.
        let mut runner = self.runner.try_lock().ok();
        if let Some(r) = runner.as_mut() {
            r.apply_pending();
        }

        let active = self.is_enabled() && !self.muted.load(Ordering::Relaxed);
        let vol = self.volume.load(Ordering::Relaxed);
        let (pan_l, pan_r) = self.pan_gains();

        for frame in frames {
            if !active {
                sink((0.0, 0.0));
                continue;
            }
            let (l, r) = match runner.as_mut() {
                Some(run) => run.process(frame),
                None => frame,
            };
            sink((l * vol * pan_l, r * vol * pan_r));
        }
    }

    /// Processes a single stereo frame. Prefer [`Self::process_frames`] for blocks.
    pub fn process_stereo(&self, stereo: (f32, f32)) -> (f32, f32) {
        let mut out = (0.0, 0.0);
        self.process_frames(std::iter::once(stereo), |o| out = o);
        out
    }

    /// Sample rate effects on this strip are currently running at.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate.load(Ordering::Acquire)
    }

    /// Updates the strip's sample rate and re-tunes every live effect for it.
    ///
    /// Intended to be called while no input stream is running for this strip
    /// (the engine does so when a device is (re)attached). Called on a live
    /// stream it briefly bypasses effects for one block.
    pub fn set_sample_rate(&self, sample_rate: u32) {
        let sample_rate = sample_rate.max(1);
        {
            // Serialise with chain edits so no effect is built for the old rate mid-change.
            let _mirror = lock(&self.effects_control);
            if self.sample_rate.swap(sample_rate, Ordering::AcqRel) == sample_rate {
                return;
            }
            let mut runner = lock(&self.runner);
            runner.apply_pending();
            for fx in runner.chain.iter_mut() {
                fx.set_sample_rate(sample_rate as f32);
            }
        }
        self.flush_retired_effects();
    }

    /// Queues a chain edit for the audio thread.
    fn send(&self, cmd: EffectCommand) {
        let mut tx = lock(&self.command_tx);
        if let Err(cmd) = tx.push(cmd) {
            // Queue full: no audio callback is draining it (e.g. no device on this
            // channel yet). Apply directly; the runner is uncontended in that case.
            let mut runner = lock(&self.runner);
            runner.apply_pending();
            runner.apply(cmd);
        }
    }

    /// Splits a user-supplied effect into (control mirror, audio instance).
    ///
    /// Built-in effects are rebuilt from their config at the strip's real sample
    /// rate. Custom effects without a config run as-is on the audio thread and get
    /// an `OpaqueEffect` placeholder in the mirror.
    fn split_effect(&self, effect: Box<dyn AudioEffect>) -> (Box<dyn AudioEffect>, Box<dyn AudioEffect>) {
        match effect.to_config() {
            Some(cfg) => {
                let audio = cfg.into_effect_with_sample_rate(self.sample_rate() as f32);
                (effect, audio)
            }
            None => {
                let name = effect.name();
                (Box::new(OpaqueEffect { name }), effect)
            }
        }
    }

    /// Replaces the boxed effect at `index`.
    ///
    /// If `effect` is the same type as the current one, only its parameters are
    /// applied, preserving the running DSP state (no clicks or cut-off tails).
    pub fn replace_effect(&self, index: usize, effect: Box<dyn AudioEffect>) -> bool {
        {
            let mut fx_list = lock(&self.effects_control);
            if index >= fx_list.len() {
                return false;
            }

            let updated_in_place = match effect.to_config() {
                Some(cfg) if fx_list[index].apply_config(&cfg) => {
                    self.send(EffectCommand::Update(index, cfg));
                    true
                }
                _ => false,
            };

            if !updated_in_place {
                let (mirror, audio) = self.split_effect(effect);
                fx_list[index] = mirror;
                self.send(EffectCommand::Replace(index, audio));
            }
        }
        self.flush_retired_effects();
        true
    }

    /// Applies `config` to the effect at `index`, in place when the type matches.
    ///
    /// This is the cheapest way to tweak a parameter: nothing is allocated.
    pub fn set_effect_config(&self, index: usize, config: &EffectConfig) -> bool {
        {
            let mut fx_list = lock(&self.effects_control);
            if index >= fx_list.len() {
                return false;
            }

            if fx_list[index].apply_config(config) {
                self.send(EffectCommand::Update(index, *config));
            } else {
                let sr = self.sample_rate() as f32;
                fx_list[index] = config.into_effect_with_sample_rate(sr);
                self.send(EffectCommand::Replace(index, config.into_effect_with_sample_rate(sr)));
            }
        }
        self.flush_retired_effects();
        true
    }

    /// Adds an already-boxed effect to this channel's processing chain.
    pub fn add_boxed_effect(&self, effect: Box<dyn AudioEffect>) {
        {
            let mut fx_list = lock(&self.effects_control);
            let (mirror, audio) = self.split_effect(effect);
            fx_list.push(mirror);
            self.send(EffectCommand::Push(audio));
        }
        self.flush_retired_effects();
    }

    /// Returns how many effects are currently in the chain.
    pub fn effect_count(&self) -> usize {
        lock(&self.effects_control).len()
    }

    /// Returns true if at least one effect is in the chain.
    pub fn has_effects(&self) -> bool {
        self.effect_count() > 0
    }

    /// Runs a read-only closure against the effect slice on the control side.
    pub fn with_effects<R, F>(&self, f: F) -> Option<R>
    where
        F: FnOnce(&[Box<dyn AudioEffect>]) -> R,
    {
        Some(f(&lock(&self.effects_control)))
    }

    /// Releases effects the audio thread has retired. Safe to call any time off the audio thread.
    pub fn flush_retired_effects(&self) {
        let mut rx = lock(&self.retired_rx);
        while rx.pop().is_some() {}
    }

    pub fn set_volume(&self, vol: f32) {
        self.volume.store(vol.clamp(0.0, 2.0), Ordering::Relaxed);
    }

    pub fn set_muted(&self, mute: bool) {
        self.muted.store(mute, Ordering::Relaxed);
    }

    pub fn set_enabled(&self, en: bool) {
        self.enabled.store(en, Ordering::Relaxed);
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_send_to_master(&self, send: bool) {
        self.send_to_master.store(send, Ordering::Relaxed);
    }

    pub fn set_send_to_monitor(&self, send: bool) {
        self.send_to_monitor.store(send, Ordering::Relaxed);
    }

    /// Add a custom effect to this channel's processing chain.
    pub fn add_effect(&self, effect: impl AudioEffect + 'static) {
        self.add_boxed_effect(Box::new(effect));
    }

    /// Replaces the effect chain from a list of effect configurations.
    pub fn set_effects_from_configs(&self, configs: &[EffectConfig], sample_rate: f32) {
        {
            let mut fx_list = lock(&self.effects_control);
            let mut audio_chain: EffectChain = Vec::with_capacity(CHAIN_CAPACITY.max(configs.len()));
            fx_list.clear();
            for cfg in configs {
                fx_list.push(cfg.into_effect_with_sample_rate(sample_rate));
                audio_chain.push(cfg.into_effect_with_sample_rate(sample_rate));
            }
            self.send(EffectCommand::ReplaceAll(audio_chain));
        }
        self.flush_retired_effects();
    }

    /// Removes a single effect at the specified index from this channel strip's chain.
    pub fn remove_effect(&self, index: usize) -> bool {
        let removed = {
            let mut fx_list = lock(&self.effects_control);
            if index < fx_list.len() {
                fx_list.remove(index);
                self.send(EffectCommand::Remove(index));
                true
            } else {
                false
            }
        };
        if removed {
            self.flush_retired_effects();
        }
        removed
    }

    /// Returns a list of strings describing the active effects currently in the chain.
    pub fn get_effect_names(&self) -> Vec<String> {
        lock(&self.effects_control)
            .iter()
            .enumerate()
            .map(|(i, effect)| format!("[{}] {}", i, effect.name()))
            .collect()
    }

    /// Snapshots current effect configs for serialization.
    pub fn effect_configs(&self) -> Vec<EffectConfig> {
        lock(&self.effects_control)
            .iter()
            .filter_map(|fx| fx.to_config())
            .collect()
    }

    /// Removes and resets all active effects on this channel strip.
    pub fn clear_effects(&self) {
        {
            let mut fx_list = lock(&self.effects_control);
            fx_list.clear();
            self.send(EffectCommand::ReplaceAll(Vec::with_capacity(CHAIN_CAPACITY)));
        }
        self.flush_retired_effects();
    }
}

pub struct ChannelSlot {
    pub stream: Option<Stream>,
    pub strip: Arc<ChannelStrip>,
    pub device_name: Mutex<Option<String>>,
    pub sample_rate: AtomicU32,
    pub master_consumer: SampleConsumerSlot,
    pub monitor_consumer: SampleConsumerSlot,
    pub viz_consumer: SampleConsumerSlot,
    /// Rate + generation shared with the output callbacks' resamplers.
    pub(crate) feed: Arc<FeedInfo>,
}

impl ChannelSlot {
    /// Records a newly detected input sample rate for both the slot and its resamplers.
    fn set_input_sample_rate(&self, sample_rate: u32) {
        self.sample_rate.store(sample_rate, Ordering::Relaxed);
        self.feed.sample_rate.store(sample_rate, Ordering::Relaxed);
    }

    /// Tells output resamplers that this slot's ring buffers were replaced.
    fn bump_generation(&self) {
        self.feed.generation.fetch_add(1, Ordering::AcqRel);
    }
}

/// One channel as seen by an output stream: its ring buffer plus rate/generation info.
type OutputFeed = (SampleConsumerSlot, Arc<FeedInfo>);

pub struct AudioEngine {
    pub channels: Vec<ChannelSlot>, // Slot 0 = Mic, Slots 1..=aux_channels = Aux
    _master_output_stream: Option<Stream>,
    _monitor_output_stream: Option<Stream>,
    master_output_name: Mutex<String>,
    monitor_output_name: Mutex<String>,
    pub master_volume: Arc<AtomicF32>,
    pub monitor_volume: Arc<AtomicF32>,
    pub master_out_consumer: SampleConsumerSlot,
    pub monitor_out_consumer: SampleConsumerSlot,
}

impl AudioEngine {
    pub fn start(
        mic_device_name: &str,
        master_output_name: &str,
        monitor_output_name: &str,
        aux_channels: usize,
    ) -> Result<Self, anyhow::Error> {
        let mic_opt = if mic_device_name.trim().is_empty() {
            None
        } else {
            Some(mic_device_name)
        };

        Self::start_internal(
            mic_opt,
            master_output_name,
            monitor_output_name,
            aux_channels,
        )
    }

    pub fn stop(&mut self) {
        for slot in &mut self.channels {
            if let Some(ref stream) = slot.stream {
                let _ = stream.pause();
            }
            slot.stream = None;
            slot.strip.flush_retired_effects();
        }
        if let Some(ref stream) = self._master_output_stream {
            let _ = stream.pause();
        }
        if let Some(ref stream) = self._monitor_output_stream {
            let _ = stream.pause();
        }
        self._master_output_stream = None;
        self._monitor_output_stream = None;
    }

    /// Starts the engine and hydrates strip names, volumes, mute/routing flags, effects, and aux devices.
    pub fn start_from_config(raw_config: &EngineConfig) -> Result<Self, anyhow::Error> {
        let mut config = raw_config.clone();
        config.normalize();

        if config.aux_channels > MAX_AUX_CHANNELS {
            return Err(anyhow::anyhow!(
                "aux_channels ({}) exceeds maximum of {}",
                config.aux_channels,
                MAX_AUX_CHANNELS
            ));
        }

        let mic_opt = if config.mic_device.trim().is_empty() {
            None
        } else {
            Some(config.mic_device.as_str())
        };

        let mut engine = Self::start_internal(
            mic_opt,
            &config.master_output,
            &config.monitor_output,
            config.aux_channels,
        )?;

        engine
            .master_volume
            .store(config.master_volume, Ordering::Relaxed);
        engine
            .monitor_volume
            .store(config.monitor_volume, Ordering::Relaxed);

        for (i, ch_cfg) in config.channels.iter().enumerate() {
            if i >= engine.channels.len() {
                break;
            }

            let strip = Arc::clone(&engine.channels[i].strip);

            if !ch_cfg.name.trim().is_empty() {
                *lock(&strip.name) = Arc::from(ch_cfg.name.as_str());
            }
            strip.set_volume(ch_cfg.volume);
            strip.set_pan(ch_cfg.pan);
            strip.set_muted(ch_cfg.muted);
            strip.set_send_to_master(ch_cfg.send_to_master);
            strip.set_send_to_monitor(ch_cfg.send_to_monitor);

            if let Some(ref dev_name) = ch_cfg.device {
                let trimmed = dev_name.trim();
                let already_opened_on_slot_0 = i == 0 && mic_opt == Some(trimmed);
                if !trimmed.is_empty() && !already_opened_on_slot_0 {
                    if let Err(e) = engine.start_channel(i, trimmed) {
                        eprintln!(
                            "⚠️ Failed to open device '{}' on slot {}: {}",
                            trimmed, i, e
                        );
                    }
                }
            }

            let sr = engine.channels[i].sample_rate.load(Ordering::Relaxed) as f32;
            let effective_sr = if sr > 1.0 { sr } else { 44100.0 };
            strip.set_effects_from_configs(&ch_cfg.effects, effective_sr);

            // Set enabled after `start_channel` so disabled slots stay disabled if configured that way.
            strip.set_enabled(ch_cfg.enabled);
        }

        Ok(engine)
    }

    /// Snapshots the current runtime engine state into a named, serializable `EngineConfig`.
    pub fn to_config(&self, name: impl Into<String>) -> EngineConfig {
        let total_slots = self.channels.len().max(1);
        let aux_channels = total_slots
            .saturating_sub(1)
            .clamp(MIN_AUX_CHANNELS, MAX_AUX_CHANNELS);

        let mut channels_cfg = Vec::with_capacity(self.channels.len());

        for (i, slot) in self.channels.iter().enumerate() {
            let strip = &slot.strip;

            let strip_name = strip.name.lock().map(|n| n.to_string()).unwrap_or_else(|_| {
                if i == 0 {
                    "Microphone".to_string()
                } else {
                    format!("Aux {}", i)
                }
            });

            let enabled = strip.is_enabled();
            let muted = strip.muted.load(Ordering::Relaxed);
            let volume = strip.volume.load(Ordering::Relaxed);
            let pan = strip.get_pan();
            let send_to_master = strip.send_to_master.load(Ordering::Relaxed);
            let send_to_monitor = strip.send_to_monitor.load(Ordering::Relaxed);

            let device = if slot.stream.is_some() {
                slot.device_name
                    .lock()
                    .ok()
                    .and_then(|d| d.clone())
                    .or_else(|| {
                        if !strip_name.trim().is_empty() {
                            Some(strip_name.clone())
                        } else {
                            None
                        }
                    })
            } else {
                None
            };

            let effects = strip.effect_configs();

            channels_cfg.push(ChannelConfig {
                name: strip_name,
                device,
                color: None,
                enabled,
                muted,
                volume,
                pan,
                send_to_master,
                send_to_monitor,
                effects,
            });
        }

        let mic_device = channels_cfg
            .first()
            .and_then(|c| c.device.clone())
            .unwrap_or_default();

        let master_output = self
            .master_output_name
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        let monitor_output = self
            .monitor_output_name
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();

        let mut config_name = name.into();
        if config_name.trim().is_empty() {
            config_name = "Default Preset".to_string();
        }

        let mut cfg = EngineConfig {
            name: config_name,
            mic_device,
            master_output,
            monitor_output,
            aux_channels,
            master_volume: self.master_volume.load(Ordering::Relaxed),
            monitor_volume: self.monitor_volume.load(Ordering::Relaxed),
            channels: channels_cfg,
        };

        cfg.normalize();
        cfg
    }

    fn start_internal(
        mic_device_name: Option<&str>,
        master_output_name: &str,
        monitor_output_name: &str,
        aux_channels: usize,
    ) -> Result<Self, anyhow::Error> {
        if aux_channels > MAX_AUX_CHANNELS {
            return Err(anyhow::anyhow!(
                "aux_channels ({}) exceeds maximum of {}",
                aux_channels,
                MAX_AUX_CHANNELS
            ));
        }

        let host = cpal::default_host();
        let mut channels = Vec::with_capacity(1 + aux_channels);

        let master_out_consumer = Arc::new(Mutex::new(None));
        let monitor_out_consumer = Arc::new(Mutex::new(None));

        // Master output visualisation ring buffer
        let (prod_master_out, cons_master_out) = HeapRb::<f32>::new(VIZ_RING_SAMPLES).split();
        *lock(&master_out_consumer) = Some(cons_master_out);

        // --- SLOT 0: Main Microphone ---
        channels.push(Self::create_channel_slot(
            &host,
            mic_device_name,
            mic_device_name.is_some(),
        )?);

        // --- SLOTS 1..=aux_channels: Auxiliary Channels ---
        for _ in 1..=aux_channels {
            channels.push(Self::create_channel_slot(&host, None, false)?);
        }

        let master_feeds: Vec<OutputFeed> = channels
            .iter()
            .map(|c| (Arc::clone(&c.master_consumer), Arc::clone(&c.feed)))
            .collect();

        let master_volume = Arc::new(AtomicF32::new(1.0));
        let master_output_stream = Self::build_output_stream(
            &host,
            master_output_name,
            "Master",
            master_feeds,
            Arc::clone(&master_volume),
            prod_master_out,
        )?;

        let monitor_volume = Arc::new(AtomicF32::new(1.0));
        let monitor_output_stream = Self::build_monitor_output_stream(
            &host,
            monitor_output_name,
            &channels,
            Arc::clone(&monitor_volume),
            &monitor_out_consumer,
        )?;

        Ok(Self {
            channels,
            _master_output_stream: Some(master_output_stream),
            _monitor_output_stream: Some(monitor_output_stream),
            master_output_name: Mutex::new(master_output_name.to_string()),
            monitor_output_name: Mutex::new(monitor_output_name.to_string()),
            master_volume,
            monitor_volume,
            master_out_consumer,
            monitor_out_consumer,
        })
    }

    /// Shared output stream builder: resamples every channel to the device rate,
    /// compensates clock drift, mixes, and applies the bus volume.
    fn build_output_stream(
        host: &cpal::Host,
        output_name: &str,
        label: &str,
        feeds: Vec<OutputFeed>,
        volume: Arc<AtomicF32>,
        mut prod_out: HeapProducer<f32>,
    ) -> Result<Stream, anyhow::Error> {
        let dev = host
            .devices()?
            .find(|d| d.name().map(|n| n.contains(output_name)).unwrap_or(false))
            .ok_or_else(|| anyhow::anyhow!("{} output device '{}' not found", label, output_name))?;

        let stream_config: cpal::StreamConfig = dev.default_output_config()?.into();
        let out_channels = (stream_config.channels as usize).max(1);
        let out_rate = stream_config.sample_rate.0;
        let label_owned = label.to_string();

        let mut resamplers: Vec<DriftResampler> = feeds.iter().map(|_| DriftResampler::new()).collect();
        let mut mix_buf: Vec<(f32, f32)> = Vec::with_capacity(MIX_BUFFER_FRAMES);

        let stream = dev.build_output_stream(
            &stream_config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                let vol = volume.load(Ordering::Relaxed);
                let frames = data.len() / out_channels;

                mix_buf.clear();
                mix_buf.resize(frames, (0.0, 0.0));

                for ((consumer, info), rs) in feeds.iter().zip(resamplers.iter_mut()) {
                    let generation = info.generation.load(Ordering::Acquire);
                    if generation != rs.generation() {
                        rs.reset(generation);
                    }
                    let in_rate = info.sample_rate.load(Ordering::Relaxed);

                    // One lock per channel per callback; only contended while the
                    // channel's ring buffer is being swapped by `start_channel`.
                    if let Ok(mut guard) = consumer.try_lock() {
                        if let Some(ref mut cons) = *guard {
                            rs.mix_into(cons, in_rate, out_rate, &mut mix_buf);
                        }
                    }
                }

                for (frame, &(mixed_l, mixed_r)) in data.chunks_mut(out_channels).zip(mix_buf.iter()) {
                    let out_l = (mixed_l * vol).clamp(-1.0, 1.0);
                    let out_r = (mixed_r * vol).clamp(-1.0, 1.0);

                    if out_channels == 1 {
                        frame[0] = ((out_l + out_r) * 0.5).clamp(-1.0, 1.0);
                    } else {
                        frame[0] = out_l;
                        frame[1] = out_r;
                        // Any extra hardware output channels (3+) get silence
                        for ch_sample in frame[2..].iter_mut() {
                            *ch_sample = 0.0;
                        }
                    }

                    let _ = prod_out.push(out_l);
                    let _ = prod_out.push(out_r);
                }
            },
            move |err| eprintln!("{} output error: {}", label_owned, err),
            None,
        )?;

        stream.play()?;
        Ok(stream)
    }

    /// Helper to build or rebuild the monitor output stream.
    fn build_monitor_output_stream(
        host: &cpal::Host,
        monitor_output_name: &str,
        channels: &[ChannelSlot],
        monitor_volume: Arc<AtomicF32>,
        monitor_out_consumer: &SampleConsumerSlot,
    ) -> Result<Stream, anyhow::Error> {
        let (prod_monitor_out, cons_monitor_out) = HeapRb::<f32>::new(VIZ_RING_SAMPLES).split();
        *lock(monitor_out_consumer) = Some(cons_monitor_out);

        let mon_feeds: Vec<OutputFeed> = channels
            .iter()
            .map(|c| (Arc::clone(&c.monitor_consumer), Arc::clone(&c.feed)))
            .collect();

        Self::build_output_stream(
            host,
            monitor_output_name,
            "Monitor",
            mon_feeds,
            monitor_volume,
            prod_monitor_out,
        )
    }

    /// Fresh master/monitor/viz ring buffers for a channel's input stream.
    fn new_input_rings(
        slot_master: &SampleConsumerSlot,
        slot_monitor: &SampleConsumerSlot,
        slot_viz: &SampleConsumerSlot,
    ) -> (HeapProducer<f32>, HeapProducer<f32>, HeapProducer<f32>) {
        let (prod_master, master_cons) = HeapRb::<f32>::new(CHANNEL_RING_SAMPLES).split();
        *lock(slot_master) = Some(master_cons);

        let (prod_monitor, monitor_cons) = HeapRb::<f32>::new(CHANNEL_RING_SAMPLES).split();
        *lock(slot_monitor) = Some(monitor_cons);

        let (prod_viz, viz_cons) = HeapRb::<f32>::new(VIZ_RING_SAMPLES).split();
        *lock(slot_viz) = Some(viz_cons);

        (prod_master, prod_monitor, prod_viz)
    }

    fn create_channel_slot(
        host: &cpal::Host,
        device_name: Option<&str>,
        enabled: bool,
    ) -> Result<ChannelSlot, anyhow::Error> {
        let channel_name: Arc<str> = device_name
            .map(Arc::from)
            .unwrap_or_else(|| Arc::from("Unassigned Channel"));

        let mut slot = ChannelSlot {
            stream: None,
            strip: Arc::new(ChannelStrip::new(channel_name, 1.0, enabled)),
            device_name: Mutex::new(device_name.map(str::to_string)),
            sample_rate: AtomicU32::new(DEFAULT_SAMPLE_RATE),
            master_consumer: Arc::new(Mutex::new(None)),
            monitor_consumer: Arc::new(Mutex::new(None)),
            viz_consumer: Arc::new(Mutex::new(None)),
            feed: Arc::new(FeedInfo::new(DEFAULT_SAMPLE_RATE)),
        };

        if let Some(name) = device_name {
            let (prod_master, prod_monitor, prod_viz) = Self::new_input_rings(
                &slot.master_consumer,
                &slot.monitor_consumer,
                &slot.viz_consumer,
            );

            let (built_stream, detected_sr) = Self::build_input_stream_for_device(
                host,
                name,
                Arc::clone(&slot.strip),
                prod_master,
                prod_monitor,
                prod_viz,
            )?;
            slot.set_input_sample_rate(detected_sr);
            slot.stream = Some(built_stream);
        }

        Ok(slot)
    }

    /// Pushes one processed frame into the master, monitor and visualisation rings.
    #[inline]
    fn route_frame(
        (out_l, out_r): (f32, f32),
        send_master: bool,
        send_monitor: bool,
        prod_master: &mut HeapProducer<f32>,
        prod_monitor: &mut HeapProducer<f32>,
        prod_viz: &mut HeapProducer<f32>,
    ) {
        // Unrouted buses still receive silence so every ring advances at the input clock.
        let (m_l, m_r) = if send_master { (out_l, out_r) } else { (0.0, 0.0) };
        let (mon_l, mon_r) = if send_monitor { (out_l, out_r) } else { (0.0, 0.0) };

        let _ = prod_master.push(m_l);
        let _ = prod_master.push(m_r);

        let _ = prod_monitor.push(mon_l);
        let _ = prod_monitor.push(mon_r);

        let _ = prod_viz.push(out_l);
        let _ = prod_viz.push(out_r);
    }

    /// Builds a standard input stream or falls back to default output config (e.g., loopback).
    ///
    /// The strip's effects are re-tuned to the detected sample rate before the stream starts.
    fn build_input_stream_for_device(
        host: &cpal::Host,
        device_name: &str,
        strip: Arc<ChannelStrip>,
        mut prod_master: HeapProducer<f32>,
        mut prod_monitor: HeapProducer<f32>,
        mut prod_viz: HeapProducer<f32>,
    ) -> Result<(Stream, u32), anyhow::Error> {
        let name_string = device_name.to_string();
        let name_string_for_err = name_string.clone();

        let device = host
            .devices()?
            .find(|d| d.name().map(|n| n.contains(&name_string)).unwrap_or(false))
            .ok_or_else(|| anyhow::anyhow!("Device matching '{}' not found", name_string))?;

        let (sample_format, stream_config): (SampleFormat, cpal::StreamConfig) =
            match device.default_input_config() {
                Ok(config) => (config.sample_format(), config.into()),
                Err(e) => {
                    println!(
                        "   Default input config failed ({}), trying output config fallback...",
                        e
                    );
                    let config = device.default_output_config().map_err(|err| {
                        anyhow::anyhow!(
                            "Device '{}' does not support valid audio configurations: {}",
                            name_string,
                            err
                        )
                    })?;
                    (config.sample_format(), config.into())
                }
            };

        let detected_sample_rate = stream_config.sample_rate.0;
        let in_channels = (stream_config.channels as usize).max(1);
        let err_fn = move |err| eprintln!("Error on stream '{}': {}", name_string_for_err, err);

        // No callback for this strip is running yet, so re-tuning effects can't glitch.
        strip.set_sample_rate(detected_sample_rate);

        let stream = match sample_format {
            SampleFormat::F32 => device.build_input_stream(
                &stream_config,
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    let send_master = strip.send_to_master.load(Ordering::Relaxed);
                    let send_monitor = strip.send_to_monitor.load(Ordering::Relaxed);
                    strip.process_frames(
                        data.chunks(in_channels).map(f32_frame_to_stereo),
                        |out| {
                            Self::route_frame(
                                out,
                                send_master,
                                send_monitor,
                                &mut prod_master,
                                &mut prod_monitor,
                                &mut prod_viz,
                            )
                        },
                    );
                },
                err_fn,
                None,
            )?,
            SampleFormat::I16 => device.build_input_stream(
                &stream_config,
                move |data: &[i16], _: &cpal::InputCallbackInfo| {
                    let send_master = strip.send_to_master.load(Ordering::Relaxed);
                    let send_monitor = strip.send_to_monitor.load(Ordering::Relaxed);
                    strip.process_frames(
                        data.chunks(in_channels).map(i16_frame_to_stereo),
                        |out| {
                            Self::route_frame(
                                out,
                                send_master,
                                send_monitor,
                                &mut prod_master,
                                &mut prod_monitor,
                                &mut prod_viz,
                            )
                        },
                    );
                },
                err_fn,
                None,
            )?,
            _ => {
                return Err(anyhow::anyhow!(
                    "Unsupported sample format for {}",
                    name_string
                ))
            }
        };

        stream.play()?;
        Ok((stream, detected_sample_rate))
    }

    /// Dynamically starts or swaps any channel slot on the fly.
    pub fn start_channel(&mut self, slot_index: usize, device_name: &str) -> Result<(), anyhow::Error> {
        if slot_index >= self.channels.len() {
            let max_idx = self.channels.len().saturating_sub(1);
            return Err(anyhow::anyhow!(
                "Invalid channel slot index. Must be between 0 and {}.",
                max_idx
            ));
        }

        let host = cpal::default_host();
        let slot = &mut self.channels[slot_index];

        if let Some(ref old_stream) = slot.stream {
            let _ = old_stream.pause();
        }
        slot.stream = None;

        let (prod_master, prod_monitor, prod_viz) = Self::new_input_rings(
            &slot.master_consumer,
            &slot.monitor_consumer,
            &slot.viz_consumer,
        );
        slot.bump_generation();

        let (new_stream, detected_sr) = Self::build_input_stream_for_device(
            &host,
            device_name,
            Arc::clone(&slot.strip),
            prod_master,
            prod_monitor,
            prod_viz,
        )?;
        slot.set_input_sample_rate(detected_sr);
        slot.stream = Some(new_stream);
        slot.strip.set_enabled(true);

        *lock(&slot.device_name) = Some(device_name.to_string());
        *lock(&slot.strip.name) = Arc::from(device_name);

        Ok(())
    }

    /// Dynamically stops a channel slot on the fly.
    pub fn stop_channel(&mut self, slot_index: usize, disable: bool) -> Result<(), anyhow::Error> {
        if slot_index >= self.channels.len() {
            return Err(anyhow::anyhow!("Invalid channel slot index."));
        }

        let slot = &mut self.channels[slot_index];
        if let Some(ref stream) = slot.stream {
            let _ = stream.pause();
        }
        slot.stream = None;
        *lock(&slot.device_name) = None;

        *lock(&slot.master_consumer) = None;
        *lock(&slot.monitor_consumer) = None;
        *lock(&slot.viz_consumer) = None;
        slot.bump_generation();

        if disable {
            slot.strip.set_enabled(false);
        }

        slot.strip.flush_retired_effects();
        Ok(())
    }

    /// Dynamically switches the monitor output device on the fly.
    pub fn switch_monitor_device(&mut self, monitor_output_name: &str) -> Result<(), anyhow::Error> {
        let host = cpal::default_host();
        let new_stream = Self::build_monitor_output_stream(
            &host,
            monitor_output_name,
            &self.channels,
            Arc::clone(&self.monitor_volume),
            &self.monitor_out_consumer,
        )?;

        if let Some(ref old_stream) = self._monitor_output_stream {
            let _ = old_stream.pause();
        }
        self._monitor_output_stream = Some(new_stream);
        *lock(&self.monitor_output_name) = monitor_output_name.to_string();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::{DelayEffect, GainEffect};

    /// A pass-through effect with no `EffectConfig`, like a user-defined effect.
    struct Custom;
    impl AudioEffect for Custom {
        fn process_stereo(&mut self, (l, r): (f32, f32)) -> (f32, f32) {
            (l * 0.5, r * 0.5)
        }
        fn reset(&mut self) {}
        fn name(&self) -> &'static str {
            "Custom"
        }
    }

    fn run(strip: &ChannelStrip, input: (f32, f32)) -> (f32, f32) {
        strip.process_stereo(input)
    }

    #[test]
    fn edits_reach_the_audio_chain() {
        let strip = ChannelStrip::new("t", 1.0, true);
        strip.set_pan(0.0);
        let (g, _) = strip.pan_gains();

        strip.add_effect(GainEffect::new(2.0));
        assert!((run(&strip, (0.25, 0.25)).0 - 0.5 * g).abs() < 1e-6);

        strip.set_effect_config(0, &EffectConfig::Gain { gain: 3.0 });
        assert!((run(&strip, (0.25, 0.25)).0 - 0.75 * g).abs() < 1e-6);

        strip.replace_effect(0, Box::new(GainEffect::new(1.0)));
        assert!((run(&strip, (0.25, 0.25)).0 - 0.25 * g).abs() < 1e-6);

        assert!(strip.remove_effect(0));
        assert_eq!(strip.effect_count(), 0);
        assert!((run(&strip, (0.25, 0.25)).0 - 0.25 * g).abs() < 1e-6);
    }

    #[test]
    fn parameter_update_preserves_delay_state() {
        let strip = ChannelStrip::new("t", 1.0, true);
        strip.set_sample_rate(1000);
        // 10 ms delay at 1 kHz = 10 samples. Echo level is mix * feedback.
        strip.add_effect(DelayEffect::with_sample_rate(10.0, 0.9, 1.0, 1000.0));
        run(&strip, (1.0, 1.0)); // impulse enters the delay line
        for _ in 0..5 {
            run(&strip, (0.0, 0.0));
        }
        // Change feedback only; the impulse still in the buffer must survive.
        strip.set_effect_config(0, &EffectConfig::Delay { delay_ms: 10.0, feedback: 0.8, mix: 1.0 });
        let mut heard_echo = false;
        for _ in 0..10 {
            if run(&strip, (0.0, 0.0)).0.abs() > 0.1 {
                heard_echo = true;
            }
        }
        assert!(heard_echo, "delay tail was reset by a parameter change");
    }

    #[test]
    fn effects_are_built_for_the_strip_sample_rate() {
        let strip = ChannelStrip::new("t", 1.0, true);
        strip.set_sample_rate(1000);
        // A GUI-style effect built at the 44.1 kHz default must run at the strip rate.
        strip.add_boxed_effect(Box::new(DelayEffect::new(10.0, 0.9, 1.0)));
        run(&strip, (1.0, 1.0));
        let mut echo_at = None;
        for i in 1..=20 {
            if run(&strip, (0.0, 0.0)).0.abs() > 0.1 {
                echo_at = Some(i);
                break;
            }
        }
        assert_eq!(echo_at, Some(10));
    }

    #[test]
    fn custom_effects_without_config_still_run() {
        let strip = ChannelStrip::new("t", 1.0, true);
        strip.add_effect(Custom);
        let (g, _) = strip.pan_gains();
        assert!((run(&strip, (0.5, 0.5)).0 - 0.25 * g).abs() < 1e-6);
        assert_eq!(strip.get_effect_names(), vec!["[0] Custom".to_string()]);
    }

    #[test]
    fn edits_survive_a_full_command_queue() {
        // With no audio callback draining, more edits than the queue holds must still apply.
        let strip = ChannelStrip::new("t", 1.0, true);
        strip.add_effect(GainEffect::new(1.0));
        for i in 0..(COMMAND_QUEUE_CAPACITY * 2) {
            strip.set_effect_config(0, &EffectConfig::Gain { gain: 1.0 + (i % 2) as f32 });
        }
        strip.set_effect_config(0, &EffectConfig::Gain { gain: 4.0 });
        let (g, _) = strip.pan_gains();
        assert!((run(&strip, (0.25, 0.25)).0 - 1.0 * g).abs() < 1e-6);
    }

    #[test]
    fn clear_and_set_from_configs() {
        let strip = ChannelStrip::new("t", 1.0, true);
        strip.set_effects_from_configs(
            &[EffectConfig::Gain { gain: 2.0 }, EffectConfig::Gain { gain: 2.0 }],
            48000.0,
        );
        let (g, _) = strip.pan_gains();
        assert!((run(&strip, (0.1, 0.1)).0 - 0.4 * g).abs() < 1e-6);
        strip.clear_effects();
        assert!(!strip.has_effects());
        assert!((run(&strip, (0.1, 0.1)).0 - 0.1 * g).abs() < 1e-6);
    }
}
