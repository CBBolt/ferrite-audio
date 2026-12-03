use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};
use ringbuf::HeapRb;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use std::f32::consts::FRAC_PI_4;

use crate::config::{ChannelConfig, EngineConfig, MAX_AUX_CHANNELS, MIN_AUX_CHANNELS};
use crate::effects::{AudioEffect, EffectConfig};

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

/// Represents an individual audio channel strip (Volume, Mute, Enabled state, and Effects Chain).
pub struct ChannelStrip {
    pub name: Mutex<Arc<str>>,
    pub volume: Arc<AtomicF32>,
    pub pan: AtomicU32,
    pub muted: Arc<AtomicBool>,
    pub enabled: Arc<AtomicBool>,
    pub send_to_master: Arc<AtomicBool>,
    pub send_to_monitor: Arc<AtomicBool>,
    /// Control-side lock used only when mutating/reading effect metadata off the audio thread.
    effects_control: Mutex<EffectChain>,
    /// Lock-free pointer to an `Arc<EffectChain>` read by the real-time audio callback.
    effects_atomic: AtomicPtr<EffectChain>,
    /// Holds retired `Arc<EffectChain>` snapshots so drops happen off the audio thread.
    retired_chains: Mutex<Vec<Arc<EffectChain>>>,
}

impl ChannelStrip {
    pub fn new(name: impl Into<Arc<str>>, volume: f32, enabled: bool) -> Self {
        let initial: Arc<EffectChain> = Arc::new(Vec::new());
        let ptr = Arc::into_raw(Arc::clone(&initial)) as *mut EffectChain;

        Self {
            name: Mutex::new(name.into()),
            volume: Arc::new(AtomicF32::new(volume)),
            pan: AtomicU32::new(0.0_f32.to_bits()),
            muted: Arc::new(AtomicBool::new(false)),
            enabled: Arc::new(AtomicBool::new(enabled)),
            send_to_master: Arc::new(AtomicBool::new(true)),
            send_to_monitor: Arc::new(AtomicBool::new(false)),
            effects_control: Mutex::new(Vec::new()),
            effects_atomic: AtomicPtr::new(ptr),
            retired_chains: Mutex::new(Vec::new()),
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

    pub fn process_stereo(&self, (mut left, mut right): (f32, f32)) -> (f32, f32) {
        if !self.is_enabled() || self.muted.load(Ordering::Relaxed) {
            return (0.0, 0.0);
        }

        let ptr = self.effects_atomic.load(Ordering::Acquire);
        if !ptr.is_null() {
            unsafe {
                Arc::increment_strong_count(ptr as *const EffectChain);
                let chain_arc = Arc::from_raw(ptr as *const EffectChain);
                let raw_slice =
                    std::slice::from_raw_parts_mut((*ptr).as_mut_ptr(), (*ptr).len());
                for effect in raw_slice.iter_mut() {
                    (left, right) = effect.process_stereo((left, right));
                }
                drop(chain_arc);
            }
        }

        let vol = self.volume.load(Ordering::Relaxed);
        let (pan_l, pan_r) = self.pan_gains();

        (left * vol * pan_l, right * vol * pan_r)
    }

    /// Replaces the boxed effect at `index` and publishes a new lock-free snapshot.
    pub fn replace_effect(&self, index: usize, effect: Box<dyn AudioEffect>) -> bool {
        let mut replaced = false;
        if let Ok(mut fx_list) = self.effects_control.lock() {
            if index < fx_list.len() {
                fx_list[index] = effect;
                self.publish_effects_snapshot(&fx_list);
                replaced = true;
            }
        }
        if replaced {
            self.flush_retired_effects();
        }
        replaced
    }

    /// Adds an already-boxed effect to this channel's processing chain.
    pub fn add_boxed_effect(&self, effect: Box<dyn AudioEffect>) {
        if let Ok(mut fx) = self.effects_control.lock() {
            fx.push(effect);
            self.publish_effects_snapshot(&fx);
        }
        self.flush_retired_effects();
    }

    /// Returns how many effects are currently in the chain.
    pub fn effect_count(&self) -> usize {
        self.effects_control
            .lock()
            .map(|fx| fx.len())
            .unwrap_or(0)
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
        self.effects_control.lock().ok().map(|fx| f(&fx))
    }

    /// Publishes a new immutable snapshot of `effects_control` for the audio callback.
    fn publish_effects_snapshot(&self, control_list: &EffectChain) {
        let mut cloned_list: EffectChain = Vec::with_capacity(control_list.len());
        for fx in control_list {
            if let Some(cfg) = fx.to_config() {
                cloned_list.push(cfg.into_effect());
            }
        }

        let new_arc = Arc::new(cloned_list);
        let new_ptr = Arc::into_raw(Arc::clone(&new_arc)) as *mut EffectChain;
        let old_ptr = self.effects_atomic.swap(new_ptr, Ordering::AcqRel);

        if !old_ptr.is_null() {
            let old_arc = unsafe { Arc::from_raw(old_ptr as *const EffectChain) };
            if let Ok(mut retired) = self.retired_chains.lock() {
                retired.push(old_arc);
            }
        }
    }

    /// Releases previously retired effect snapshots on a non-audio thread.
    pub fn flush_retired_effects(&self) {
        if let Ok(mut retired) = self.retired_chains.lock() {
            retired.clear();
        }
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
        if let Ok(mut fx) = self.effects_control.lock() {
            fx.push(Box::new(effect));
            self.publish_effects_snapshot(&fx);
        }
        self.flush_retired_effects();
    }

    /// Replaces the effect chain from a list of effect configurations.
    pub fn set_effects_from_configs(&self, configs: &[EffectConfig], sample_rate: f32) {
        if let Ok(mut fx) = self.effects_control.lock() {
            fx.clear();
            for cfg in configs {
                fx.push(cfg.into_effect_with_sample_rate(sample_rate));
            }
            self.publish_effects_snapshot(&fx);
        }
        self.flush_retired_effects();
    }

    /// Removes a single effect at the specified index from this channel strip's chain.
    pub fn remove_effect(&self, index: usize) -> bool {
        let mut removed = false;
        if let Ok(mut fx) = self.effects_control.lock() {
            if index < fx.len() {
                fx.remove(index);
                self.publish_effects_snapshot(&fx);
                removed = true;
            }
        }
        if removed {
            self.flush_retired_effects();
        }
        removed
    }

    /// Safely updates an effect at the given index using a closure.
    pub fn update_effect<F>(&self, index: usize, mut update_fn: F) -> bool
    where
        F: FnMut(&mut dyn AudioEffect),
    {
        let mut updated = false;
        if let Ok(mut fx_list) = self.effects_control.lock() {
            if index < fx_list.len() {
                update_fn(&mut *fx_list[index]);
                self.publish_effects_snapshot(&fx_list);
                updated = true;
            }
        }
        if updated {
            self.flush_retired_effects();
        }
        updated
    }

    /// Returns a list of strings describing the active effects currently in the chain.
    pub fn get_effect_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        if let Ok(fx) = self.effects_control.lock() {
            for (i, effect) in fx.iter().enumerate() {
                names.push(format!("[{}] {}", i, effect.name()));
            }
        }
        names
    }

    /// Snapshots current effect configs for serialization.
    pub fn effect_configs(&self) -> Vec<EffectConfig> {
        self.effects_control
            .lock()
            .map(|fx_list| fx_list.iter().filter_map(|fx| fx.to_config()).collect())
            .unwrap_or_default()
    }

    /// Removes and resets all active effects on this channel strip.
    pub fn clear_effects(&self) {
        if let Ok(mut fx) = self.effects_control.lock() {
            fx.clear();
            self.publish_effects_snapshot(&fx);
        }
        self.flush_retired_effects();
    }
}

impl Drop for ChannelStrip {
    fn drop(&mut self) {
        let ptr = *self.effects_atomic.get_mut();
        if !ptr.is_null() {
            unsafe {
                drop(Arc::from_raw(ptr as *const EffectChain));
            }
        }
        if let Ok(mut retired) = self.retired_chains.lock() {
            retired.clear();
        }
    }
}

pub struct ChannelSlot {
    pub stream: Option<Stream>,
    pub strip: Arc<ChannelStrip>,
    pub device_name: Mutex<Option<String>>,
    pub sample_rate: AtomicU32,
    pub master_consumer: Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
    pub monitor_consumer: Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
    pub viz_consumer: Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
}

pub struct AudioEngine {
    pub channels: Vec<ChannelSlot>, // Slot 0 = Mic, Slots 1..=aux_channels = Aux
    _master_output_stream: Option<Stream>,
    _monitor_output_stream: Option<Stream>,
    master_output_name: Mutex<String>,
    monitor_output_name: Mutex<String>,
    pub master_volume: Arc<AtomicF32>,
    pub monitor_volume: Arc<AtomicF32>,
    pub master_out_consumer: Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
    pub monitor_out_consumer: Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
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
                *strip.name.lock().unwrap() = Arc::from(ch_cfg.name.as_str());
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

        let mut master_consumers_for_output = Vec::new();
        let mut monitor_consumers_for_output = Vec::new();

        let master_out_consumer = Arc::new(Mutex::new(None));
        let monitor_out_consumer = Arc::new(Mutex::new(None));

        // Master output ring buffer
        let rb_master_out = HeapRb::<f32>::new(4096);
        let (prod_master_out, cons_master_out) = rb_master_out.split();
        *master_out_consumer.lock().unwrap() = Some(cons_master_out);

        // --- SLOT 0: Main Microphone ---
        let mic_slot =
            Self::create_channel_slot(&host, mic_device_name, mic_device_name.is_some())?;
        master_consumers_for_output.push(Arc::clone(&mic_slot.master_consumer));
        monitor_consumers_for_output.push(Arc::clone(&mic_slot.monitor_consumer));
        channels.push(mic_slot);

        // --- SLOTS 1..=aux_channels: Auxiliary Channels ---
        for _ in 1..=aux_channels {
            let aux_slot = Self::create_channel_slot(&host, None, false)?;
            master_consumers_for_output.push(Arc::clone(&aux_slot.master_consumer));
            monitor_consumers_for_output.push(Arc::clone(&aux_slot.monitor_consumer));
            channels.push(aux_slot);
        }

        let master_volume = Arc::new(AtomicF32::new(1.0));
        let master_output_stream = Self::build_output_stream(
            &host,
            master_output_name,
            "Master",
            master_consumers_for_output,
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

        // println!("🚀 Dynamic Multi-channel Audio Engine active!");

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

    /// Shared output stream builder handling multi-channel frames and level clamping.
    fn build_output_stream(
        host: &cpal::Host,
        output_name: &str,
        label: &str,
        consumers: Vec<Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>>,
        volume: Arc<AtomicF32>,
        mut prod_out: ringbuf::HeapProducer<f32>,
    ) -> Result<Stream, anyhow::Error> {
        let dev = host
            .devices()?
            .find(|d| d.name().map(|n| n.contains(output_name)).unwrap_or(false))
            .ok_or_else(|| anyhow::anyhow!("{} output device '{}' not found", label, output_name))?;
        // println!("{} Output -> {}", label, dev.name()?);

        let stream_config: cpal::StreamConfig = dev.default_output_config()?.into();
        let out_channels = (stream_config.channels as usize).max(1);
        let label_owned = label.to_string();

        let stream = dev.build_output_stream(
            &stream_config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                let vol = volume.load(Ordering::Relaxed);
                for frame in data.chunks_mut(out_channels) {
                    let mut mixed_l = 0.0_f32;
                    let mut mixed_r = 0.0_f32;

                    for consumer_arc in consumers.iter() {
                        let (ch_l, ch_r) = if let Ok(mut guard) = consumer_arc.try_lock() {
                            if let Some(ref mut cons) = *guard {
                                let l = cons.pop().unwrap_or(0.0);
                                let r = cons.pop().unwrap_or(0.0);
                                (l, r)
                            } else {
                                (0.0, 0.0)
                            }
                        } else {
                            (0.0, 0.0)
                        };
                        mixed_l += ch_l;
                        mixed_r += ch_r;
                    }

                    let out_l = (mixed_l * vol).clamp(-1.0, 1.0);
                    let out_r = (mixed_r * vol).clamp(-1.0, 1.0);

                    if out_channels == 1 {
                        frame[0] = ((out_l + out_r) * 0.5).clamp(-1.0, 1.0);
                    } else {
                        frame[0] = out_l;
                        frame[1] = out_r;
                        // Any extra hardware output channels (3+) get silence or a mono fold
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
        monitor_out_consumer: &Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
    ) -> Result<Stream, anyhow::Error> {
        let rb_monitor_out = HeapRb::<f32>::new(4096);
        let (prod_monitor_out, cons_monitor_out) = rb_monitor_out.split();
        *monitor_out_consumer.lock().unwrap() = Some(cons_monitor_out);

        let mon_consumers: Vec<_> = channels
            .iter()
            .map(|c| Arc::clone(&c.monitor_consumer))
            .collect();

        Self::build_output_stream(
            host,
            monitor_output_name,
            "Monitor",
            mon_consumers,
            monitor_volume,
            prod_monitor_out,
        )
    }

    fn create_channel_slot(
        host: &cpal::Host,
        device_name: Option<&str>,
        enabled: bool,
    ) -> Result<ChannelSlot, anyhow::Error> {
        let channel_name: Arc<str> = device_name
            .map(Arc::from)
            .unwrap_or_else(|| Arc::from("Unassigned Channel"));

        let strip = Arc::new(ChannelStrip::new(channel_name, 1.0, enabled));
        let device_name_arc = Mutex::new(device_name.map(str::to_string));
        let sample_rate = AtomicU32::new(44100);
        let master_consumer_arc = Arc::new(Mutex::new(None));
        let monitor_consumer_arc = Arc::new(Mutex::new(None));
        let viz_consumer_arc = Arc::new(Mutex::new(None));

        let mut stream = None;

        if let Some(name) = device_name {
            *strip.name.lock().unwrap() = Arc::from(name);
            let rb_master = HeapRb::<f32>::new(32768);
            let (prod_master, master_cons) = rb_master.split();
            *master_consumer_arc.lock().unwrap() = Some(master_cons);

            let rb_monitor = HeapRb::<f32>::new(32768);
            let (prod_monitor, monitor_cons) = rb_monitor.split();
            *monitor_consumer_arc.lock().unwrap() = Some(monitor_cons);

            let rb_viz = HeapRb::<f32>::new(4096);
            let (prod_viz, viz_cons) = rb_viz.split();
            *viz_consumer_arc.lock().unwrap() = Some(viz_cons);

            let (built_stream, detected_sr) = Self::build_input_stream_for_device(
                host,
                name,
                Arc::clone(&strip),
                prod_master,
                prod_monitor,
                prod_viz,
            )?;
            sample_rate.store(detected_sr, Ordering::Relaxed);
            stream = Some(built_stream);
        }

        Ok(ChannelSlot {
            stream,
            strip,
            device_name: device_name_arc,
            sample_rate,
            master_consumer: master_consumer_arc,
            monitor_consumer: monitor_consumer_arc,
            viz_consumer: viz_consumer_arc,
        })
    }

    /// Builds a standard input stream or falls back to default output config (e.g., loopback).
    fn build_input_stream_for_device(
        host: &cpal::Host,
        device_name: &str,
        strip: Arc<ChannelStrip>,
        mut prod_master: ringbuf::HeapProducer<f32>,
        mut prod_monitor: ringbuf::HeapProducer<f32>,
        mut prod_viz: ringbuf::HeapProducer<f32>,
    ) -> Result<(Stream, u32), anyhow::Error> {
        let name_string = device_name.to_string();
        let name_string_for_err = name_string.clone();

        let device = host
            .devices()?
            .find(|d| d.name().map(|n| n.contains(&name_string)).unwrap_or(false))
            .ok_or_else(|| anyhow::anyhow!("Device matching '{}' not found", name_string))?;

        // println!(
        //     "-> Opening input stream for target: '{}' (Matched hardware: '{}')",
        //     name_string,
        //     device.name()?
        // );

        let (sample_format, stream_config): (SampleFormat, cpal::StreamConfig) =
            match device.default_input_config() {
                Ok(config) => {
                    // println!(
                    //     "   Using default input config: Sample Rate = {}, Channels = {}",
                    //     config.sample_rate().0,
                    //     config.channels()
                    // );
                    (config.sample_format(), config.into())
                }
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
                    // println!(
                    //     "   Using output config fallback: Sample Rate = {}, Channels = {}",
                    //     config.sample_rate().0,
                    //     config.channels()
                    // );
                    (config.sample_format(), config.into())
                }
            };

        let detected_sample_rate = stream_config.sample_rate.0;
        let in_channels = (stream_config.channels as usize).max(1);
        let err_fn = move |err| eprintln!("Error on stream '{}': {}", name_string_for_err, err);

        let stream = match sample_format {
            SampleFormat::F32 => device.build_input_stream(
                &stream_config,
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    let send_master = strip.send_to_master.load(Ordering::Relaxed);
                    let send_monitor = strip.send_to_monitor.load(Ordering::Relaxed);

                    for frame in data.chunks(in_channels) {
                        let stereo = f32_frame_to_stereo(frame);
                        let (out_l, out_r) = strip.process_stereo(stereo);

                        let (m_l, m_r) = if send_master {
                            (out_l, out_r)
                        } else {
                            (0.0, 0.0)
                        };
                        let (mon_l, mon_r) = if send_monitor {
                            (out_l, out_r)
                        } else {
                            (0.0, 0.0)
                        };

                        let _ = prod_master.push(m_l);
                        let _ = prod_master.push(m_r);

                        let _ = prod_monitor.push(mon_l);
                        let _ = prod_monitor.push(mon_r);

                        let _ = prod_viz.push(out_l);
                        let _ = prod_viz.push(out_r);
                    }
                },
                err_fn,
                None,
            )?,
            SampleFormat::I16 => device.build_input_stream(
                &stream_config,
                move |data: &[i16], _: &cpal::InputCallbackInfo| {
                    let send_master = strip.send_to_master.load(Ordering::Relaxed);
                    let send_monitor = strip.send_to_monitor.load(Ordering::Relaxed);

                    for frame in data.chunks(in_channels) {
                        let stereo = i16_frame_to_stereo(frame);
                        let (out_l, out_r) = strip.process_stereo(stereo);

                        let (m_l, m_r) = if send_master {
                            (out_l, out_r)
                        } else {
                            (0.0, 0.0)
                        };
                        let (mon_l, mon_r) = if send_monitor {
                            (out_l, out_r)
                        } else {
                            (0.0, 0.0)
                        };

                        let _ = prod_master.push(m_l);
                        let _ = prod_master.push(m_r);

                        let _ = prod_monitor.push(mon_l);
                        let _ = prod_monitor.push(mon_r);

                        let _ = prod_viz.push(out_l);
                        let _ = prod_viz.push(out_r);
                    }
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

        let rb_master = HeapRb::<f32>::new(32768);
        let (prod_master, master_cons) = rb_master.split();
        *slot.master_consumer.lock().unwrap() = Some(master_cons);

        let rb_monitor = HeapRb::<f32>::new(32768);
        let (prod_monitor, monitor_cons) = rb_monitor.split();
        *slot.monitor_consumer.lock().unwrap() = Some(monitor_cons);

        let rb_viz = HeapRb::<f32>::new(4096);
        let (prod_viz, viz_cons) = rb_viz.split();
        *slot.viz_consumer.lock().unwrap() = Some(viz_cons);

        let (new_stream, detected_sr) = Self::build_input_stream_for_device(
            &host,
            device_name,
            Arc::clone(&slot.strip),
            prod_master,
            prod_monitor,
            prod_viz,
        )?;
        slot.sample_rate.store(detected_sr, Ordering::Relaxed);
        slot.stream = Some(new_stream);
        slot.strip.set_enabled(true);

        *slot.device_name.lock().unwrap() = Some(device_name.to_string());
        *slot.strip.name.lock().unwrap() = Arc::from(device_name);

        // let label = if slot_index == 0 {
        //     "Main Mic".to_string()
        // } else {
        //     format!("Aux Slot {}", slot_index)
        // };
        // println!("✅ {} active with device '{}'", label, device_name);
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
        *slot.device_name.lock().unwrap() = None;

        *slot.master_consumer.lock().unwrap() = None;
        *slot.monitor_consumer.lock().unwrap() = None;
        *slot.viz_consumer.lock().unwrap() = None;

        if disable {
            slot.strip.set_enabled(false);
        }

        slot.strip.flush_retired_effects();
        // println!("⏹️ Channel Slot [{}] stopped and removed from mix.", slot_index);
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
        *self.monitor_output_name.lock().unwrap() = monitor_output_name.to_string();
        // println!(
        //     "🎧 Successfully switched monitor output to '{}'",
        //     monitor_output_name
        // );
        Ok(())
    }
}