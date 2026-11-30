use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};
use ringbuf::HeapRb;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use crate::effects::AudioEffect;
use crate::config::{EngineConfig, ChannelConfig, MIN_AUX_CHANNELS, MAX_AUX_CHANNELS};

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

/// Represents an individual audio channel strip (Volume, Mute, Enabled state, and Effects Chain)
pub struct ChannelStrip {
    pub name: Mutex<Arc<str>>,
    pub volume: Arc<AtomicF32>,
    pub muted: Arc<AtomicBool>,
    pub enabled: Arc<AtomicBool>,
    pub send_to_master: Arc<AtomicBool>,
    pub send_to_monitor: Arc<AtomicBool>,
    pub effects: Mutex<Vec<Box<dyn AudioEffect>>>,
}

impl ChannelStrip {
    pub fn new(name: impl Into<Arc<str>>, volume: f32, enabled: bool) -> Self {
        Self {
            name: Mutex::new(name.into()),
            volume: Arc::new(AtomicF32::new(volume)),
            muted: Arc::new(AtomicBool::new(false)),
            enabled: Arc::new(AtomicBool::new(enabled)),
            send_to_master: Arc::new(AtomicBool::new(true)),
            send_to_monitor: Arc::new(AtomicBool::new(false)),
            effects: Mutex::new(Vec::new()),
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
        if let Ok(mut fx) = self.effects.lock() {
            fx.push(Box::new(effect));
        }
    }

    /// Removes a single effect at the specified index from this channel strip's chain.
    pub fn remove_effect(&self, index: usize) -> bool {
        if let Ok(mut fx) = self.effects.lock() {
            if index < fx.len() {
                fx.remove(index);
                return true;
            }
        }
        false
    }

    /// Safely updates an effect at the given index using a closure.
    /// This allows the UI thread to configure specific parameters on concrete effect types.
    pub fn update_effect<F>(&self, index: usize, mut update_fn: F) -> bool
    where
        F: FnMut(&mut dyn AudioEffect),
    {
        if let Ok(mut fx_list) = self.effects.lock() {
            if index < fx_list.len() {
                update_fn(&mut *fx_list[index]);
                return true;
            }
        }
        false
    }

    /// Returns a list of strings describing the active effects currently in the chain.
    pub fn get_effect_names(&self) -> Vec<String> {
            let mut names = Vec::new();
            if let Ok(fx) = self.effects.lock() {
                for (i, effect) in fx.iter().enumerate() {
                    names.push(format!("[{}] {}", i, effect.name()));
                }
            }
            names
        }

    #[inline]
    pub fn process(&self, mut sample: f32) -> f32 {
        if !self.is_enabled() || self.muted.load(Ordering::Relaxed) {
            return 0.0;
        }

        // 1. Run through the channel's effect chain once
        if let Ok(mut fx_list) = self.effects.try_lock() {
            for effect in fx_list.iter_mut() {
                sample = effect.process(sample);
            }
        }

        // 2. Apply channel strip volume fader
        let vol = self.volume.load(Ordering::Relaxed);
        sample * vol
    }

    /// Removes and resets all active effects on this channel strip.
    pub fn clear_effects(&self) {
        if let Ok(mut fx) = self.effects.lock() {
            fx.clear();
        }
    }
}

pub struct ChannelSlot {
    pub stream: Option<Stream>,
    pub strip: Arc<ChannelStrip>,
    pub master_consumer: Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
    pub monitor_consumer: Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
    pub viz_consumer: Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
}

pub struct AudioEngine {
    pub channels: Vec<ChannelSlot>, // Slot 0 = Mic, Slots 1-4 = Aux Channels 1 to 4
    _master_output_stream: Option<Stream>,
    _monitor_output_stream: Option<Stream>,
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
        // Dropping `cpal::Stream` stops the stream on most backends.
        // If `stream` is `Option<cpal::Stream>`, `.take()` drops it immediately:
        for slot in &mut self.channels {
            slot.stream = None;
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

        engine.master_volume.store(config.master_volume, Ordering::Relaxed);
        engine.monitor_volume.store(config.monitor_volume, Ordering::Relaxed);

        for (i, ch_cfg) in config.channels.iter().enumerate() {
            if i >= engine.channels.len() {
                break;
            }

            let strip = Arc::clone(&engine.channels[i].strip);

            if !ch_cfg.name.trim().is_empty() {
                *strip.name.lock().unwrap() = Arc::from(ch_cfg.name.as_str());
            }
            strip.set_volume(ch_cfg.volume);
            strip.set_muted(ch_cfg.muted);
            strip.set_send_to_master(ch_cfg.send_to_master);
            strip.set_send_to_monitor(ch_cfg.send_to_monitor);

            strip.clear_effects();
            if !ch_cfg.effects.is_empty() {
                if let Ok(mut fx_list) = strip.effects.lock() {
                    for fx_cfg in &ch_cfg.effects {
                        fx_list.push(fx_cfg.into_effect());
                    }
                }
            }

            // Slot 0 already opened `mic_opt` if set; open devices on aux slots (or override slot 0 if specified).
            if let Some(ref dev_name) = ch_cfg.device {
                let trimmed = dev_name.trim();
                let already_opened_on_slot_0 = i == 0 && mic_opt == Some(trimmed);
                if !trimmed.is_empty() && !already_opened_on_slot_0 {
                    if let Err(e) = engine.start_channel(i, trimmed) {
                        eprintln!("⚠️ Failed to open device '{}' on slot {}: {}", trimmed, i, e);
                    }
                }
            }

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

            let strip_name = strip
                .name
                .lock()
                .map(|n| n.to_string())
                .unwrap_or_else(|_| {
                    if i == 0 {
                        "Microphone".to_string()
                    } else {
                        format!("Aux {}", i)
                    }
                });

            let enabled = strip.is_enabled();
            let muted = strip.muted.load(Ordering::Relaxed);
            let volume = strip.volume.load(Ordering::Relaxed);
            let send_to_master = strip.send_to_master.load(Ordering::Relaxed);
            let send_to_monitor = strip.send_to_monitor.load(Ordering::Relaxed);

            let device = if slot.stream.is_some() && !strip_name.trim().is_empty() {
                Some(strip_name.clone())
            } else {
                None
            };

            let color = None;

            let effects = strip
                .effects
                .lock()
                .map(|fx_list| fx_list.iter().filter_map(|fx| fx.to_config()).collect())
                .unwrap_or_default();

            channels_cfg.push(ChannelConfig {
                name: strip_name,
                device,
                color,
                enabled,
                muted,
                volume,
                send_to_master,
                send_to_monitor,
                effects,
            });
        }

        let mic_device = channels_cfg
            .first()
            .and_then(|c| c.device.clone())
            .unwrap_or_default();

        let mut config_name = name.into();
        if config_name.trim().is_empty() {
            config_name = "Default Preset".to_string();
        }

        let mut cfg = EngineConfig {
            name: config_name,
            mic_device,
            master_output: String::new(),
            monitor_output: String::new(),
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
        let (mut prod_master_out, cons_master_out) = rb_master_out.split();
        *master_out_consumer.lock().unwrap() = Some(cons_master_out);

        // --- SLOT 0: Main Microphone ---
        let mic_slot = Self::create_channel_slot(&host, mic_device_name, mic_device_name.is_some())?;
        master_consumers_for_output.push(Arc::clone(&mic_slot.master_consumer));
        monitor_consumers_for_output.push(Arc::clone(&mic_slot.monitor_consumer));
        channels.push(mic_slot);

        // --- SLOTS 1..=aux_channels: Auxiliary Channels ---
        for i in 1..=aux_channels {
            let aux_slot = Self::create_channel_slot(&host, None, false)?;
            master_consumers_for_output.push(Arc::clone(&aux_slot.master_consumer));
            monitor_consumers_for_output.push(Arc::clone(&aux_slot.monitor_consumer));
            channels.push(aux_slot);
            let _ = i;
        }

        // 2. Setup Master Output Device (e.g., CABLE Input)
        let master_dev = host.devices()?
            .find(|d| d.name().map(|n| n.contains(master_output_name)).unwrap_or(false))
            .ok_or_else(|| anyhow::anyhow!("Master output device '{}' not found", master_output_name))?;
        println!("Master Output -> {}", master_dev.name()?);

        let master_config: cpal::StreamConfig = master_dev.default_output_config()?.into();
        let master_volume = Arc::new(AtomicF32::new(1.0));
        let master_vol_clone = Arc::clone(&master_volume);

        let m_consumers = master_consumers_for_output;

        let master_output_stream = master_dev.build_output_stream(
            &master_config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                for sample in data.iter_mut() {
                    let mut mixed = 0.0;
                    for consumer_arc in m_consumers.iter() {
                        let raw = if let Ok(mut guard) = consumer_arc.try_lock() {
                            if let Some(ref mut cons) = *guard {
                                cons.pop().unwrap_or(0.0)
                            } else {
                                0.0
                            }
                        } else {
                            0.0
                        };
                        mixed += raw;
                    }
                    let m_vol = master_vol_clone.load(Ordering::Relaxed);
                    let out_sample = (mixed * m_vol).clamp(-1.0, 1.0);
                    *sample = out_sample;
                    let _ = prod_master_out.push(out_sample);
                }
            },
            |err| eprintln!("Master output error: {}", err),
            None,
        )?;
        master_output_stream.play()?;

        // 3. Setup Monitor Output Device (e.g., Headphones)
        let monitor_volume = Arc::new(AtomicF32::new(1.0));
        let monitor_output_stream = Self::build_monitor_output_stream(
            &host,
            monitor_output_name,
            &channels,
            Arc::clone(&monitor_volume),
            &monitor_out_consumer,
        )?;

        println!("🚀 Dynamic Multi-channel Audio Engine active!");

        Ok(Self {
            channels,
            _master_output_stream: Some(master_output_stream),
            _monitor_output_stream: Some(monitor_output_stream),
            master_volume,
            monitor_volume,
            master_out_consumer,
            monitor_out_consumer,
        })
    }

    /// Helper to build or rebuild the monitor output stream.
    fn build_monitor_output_stream(
        host: &cpal::Host,
        monitor_output_name: &str,
        channels: &[ChannelSlot],
        monitor_volume: Arc<AtomicF32>,
        monitor_out_consumer: &Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
    ) -> Result<Stream, anyhow::Error> {
        let monitor_dev = host.devices()?
            .find(|d| d.name().map(|n| n.contains(monitor_output_name)).unwrap_or(false))
            .ok_or_else(|| anyhow::anyhow!("Monitor output device '{}' not found", monitor_output_name))?;
        println!("Monitor Output -> {}", monitor_dev.name()?);

        let monitor_config: cpal::StreamConfig = monitor_dev.default_output_config()?.into();

        // Create a fresh ring buffer for this monitor stream so switching devices stays in sync
        let rb_monitor_out = HeapRb::<f32>::new(4096);
        let (mut prod_monitor_out, cons_monitor_out) = rb_monitor_out.split();
        *monitor_out_consumer.lock().unwrap() = Some(cons_monitor_out);

        let mon_consumers: Vec<_> = channels.iter().map(|c| Arc::clone(&c.monitor_consumer)).collect();
        let monitor_vol_clone = monitor_volume;

        let monitor_output_stream = monitor_dev.build_output_stream(
            &monitor_config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                for sample in data.iter_mut() {
                    let mut mixed = 0.0;
                    for consumer_arc in mon_consumers.iter() {
                        let raw = if let Ok(mut guard) = consumer_arc.try_lock() {
                            if let Some(ref mut cons) = *guard {
                                cons.pop().unwrap_or(0.0)
                            } else {
                                0.0
                            }
                        } else {
                            0.0
                        };
                        // Audio is already processed by the input channel strip!
                        mixed += raw;
                    }
                    let mon_vol = monitor_vol_clone.load(Ordering::Relaxed);
                    let out_sample = (mixed * mon_vol).clamp(-1.0, 1.0);
                    *sample = out_sample;
                    let _ = prod_monitor_out.push(out_sample);
                }
            },
            |err| eprintln!("Monitor output error: {}", err),
            None,
        )?;

        monitor_output_stream.play()?;
        Ok(monitor_output_stream)
    }

    fn create_channel_slot(
        host: &cpal::Host,
        device_name: Option<&str>,
        enabled: bool,
    ) -> Result<ChannelSlot, anyhow::Error> {
        // Fall back to a default name if device_name is None
        let channel_name: Arc<str> = device_name
            .map(Arc::from)
            .unwrap_or_else(|| Arc::from("Unassigned Channel"));

        let strip = Arc::new(ChannelStrip::new(channel_name, 1.0, enabled));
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

            stream = Some(Self::build_input_stream_for_device(
                host,
                name,
                Arc::clone(&strip),
                prod_master,
                prod_monitor,
                prod_viz,
            )?);
        }

        Ok(ChannelSlot {
            stream,
            strip,
            master_consumer: master_consumer_arc,
            monitor_consumer: monitor_consumer_arc,
            viz_consumer: viz_consumer_arc,
        })
    }

    /// Builds a standard input stream or automatically falls back to WASAPI loopback if given a playback device.
    fn build_input_stream_for_device(
        host: &cpal::Host,
        device_name: &str,
        strip: Arc<ChannelStrip>,
        mut prod_master: ringbuf::HeapProducer<f32>,
        mut prod_monitor: ringbuf::HeapProducer<f32>,
        mut prod_viz: ringbuf::HeapProducer<f32>,
    ) -> Result<Stream, anyhow::Error> {
        let name_string = device_name.to_string();
        let name_string_for_err = name_string.clone();

        // 1. Find the device
        let device = host.devices()?
            .find(|d| d.name().map(|n| n.contains(&name_string)).unwrap_or(false))
            .ok_or_else(|| anyhow::anyhow!("Device matching '{}' not found", name_string))?;

        println!("-> Opening input stream for target: '{}' (Matched hardware: '{}')", name_string, device.name()?);

        // 2. Fetch config using your original fallback approach
        let (sample_format, stream_config) = match device.default_input_config() {
            Ok(config) => {
                println!("   Using default input config: Sample Rate = {}, Channels = {}", config.sample_rate().0, config.channels());
                (config.sample_format(), config.into())
            }
            Err(e) => {
                println!("   Default input config failed ({}), trying output config fallback...", e);
                let config = device.default_output_config().map_err(|err| {
                    anyhow::anyhow!("Device '{}' does not support valid audio configurations: {}", name_string, err)
                })?;
                println!("   Using output config fallback: Sample Rate = {}, Channels = {}", config.sample_rate().0, config.channels());
                (config.sample_format(), config.into())
            }
        };

        let err_fn = move |err| eprintln!("Error on stream '{}': {}", name_string_for_err, err);

        let stream = match sample_format {
            SampleFormat::F32 => device.build_input_stream(
                &stream_config,
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    for &sample in data {
                        let processed = strip.process(sample);
                        
                        // Check routing flags atomically per sample/block
                        let send_master = strip.send_to_master.load(Ordering::Relaxed);
                        let send_monitor = strip.send_to_monitor.load(Ordering::Relaxed);

                        let _ = prod_master.push(if send_master { processed } else { 0.0 });
                        let _ = prod_monitor.push(if send_monitor { processed } else { 0.0 });
                        let _ = prod_viz.push(processed);
                    }
                },
                err_fn,
                None,
            )?,
            SampleFormat::I16 => device.build_input_stream(
                &stream_config,
                move |data: &[i16], _: &cpal::InputCallbackInfo| {
                    for &sample in data {
                        let converted = sample as f32 / i16::MAX as f32;
                        let processed = strip.process(converted);
                        
                        // Check routing flags atomically per sample/block
                        let send_master = strip.send_to_master.load(Ordering::Relaxed);
                        let send_monitor = strip.send_to_monitor.load(Ordering::Relaxed);

                        let _ = prod_master.push(if send_master { processed } else { 0.0 });
                        let _ = prod_monitor.push(if send_monitor { processed } else { 0.0 });
                    }
                },
                err_fn,
                None,
            )?,
            _ => return Err(anyhow::anyhow!("Unsupported sample format for {}", name_string)),
        };

        stream.play()?;
        Ok(stream)
    }

    /// Dynamically starts or swaps any channel slot on the fly.
    pub fn start_channel(&mut self, slot_index: usize, device_name: &str) -> Result<(), anyhow::Error> {
        if slot_index >= self.channels.len() {
            return Err(anyhow::anyhow!("Invalid channel slot index. Must be between 0 and 4."));
        }

        let host = cpal::default_host();
        let slot = &mut self.channels[slot_index];

        slot.stream = None; // Drops existing stream and frees device

        let rb_master = HeapRb::<f32>::new(32768);
        let (prod_master, master_cons) = rb_master.split();
        *slot.master_consumer.lock().unwrap() = Some(master_cons);

        let rb_monitor = HeapRb::<f32>::new(32768);
        let (prod_monitor, monitor_cons) = rb_monitor.split();
        *slot.monitor_consumer.lock().unwrap() = Some(monitor_cons);

        let rb_viz = HeapRb::<f32>::new(4096);
        let (prod_viz, viz_cons) = rb_viz.split();
        *slot.viz_consumer.lock().unwrap() = Some(viz_cons);

        let new_stream = Self::build_input_stream_for_device(
            &host,
            device_name,
            Arc::clone(&slot.strip),
            prod_master,
            prod_monitor,
            prod_viz,
        )?;
        slot.stream = Some(new_stream);
        slot.strip.set_enabled(true);

        *slot.strip.name.lock().unwrap() = Arc::from(device_name);

        let label = if slot_index == 0 { "Main Mic" } else { &format!("Aux Slot {}", slot_index) };
        println!("✅ {} active with device '{}'", label, device_name);
        Ok(())
    }

    /// Dynamically stops a channel slot on the fly.
    pub fn stop_channel(&mut self, slot_index: usize, disable: bool) -> Result<(), anyhow::Error> {
        if slot_index >= self.channels.len() {
            return Err(anyhow::anyhow!("Invalid channel slot index."));
        }

        let slot = &mut self.channels[slot_index];
        slot.stream = None; 
        
        *slot.master_consumer.lock().unwrap() = None;
        *slot.monitor_consumer.lock().unwrap() = None;

        if disable {
            slot.strip.set_enabled(false);
        }
        
        println!("⏹️ Channel Slot [{}] stopped and removed from mix.", slot_index);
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

        self._monitor_output_stream = Some(new_stream);
        println!("🎧 Successfully switched monitor output to '{}'", monitor_output_name);
        Ok(())
    }
}