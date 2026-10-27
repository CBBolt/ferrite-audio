use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};
use ringbuf::HeapRb;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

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

/// Represents an individual audio channel strip (Volume, Mute, Enabled state)
pub struct ChannelStrip {
    pub volume: Arc<AtomicF32>,
    pub muted: Arc<AtomicBool>,
    pub enabled: Arc<AtomicBool>,
}

impl ChannelStrip {
    pub fn new(initial_volume: f32, enabled: bool) -> Self {
        Self {
            volume: Arc::new(AtomicF32::new(initial_volume)),
            muted: Arc::new(AtomicBool::new(false)),
            enabled: Arc::new(AtomicBool::new(enabled)),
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

    #[inline]
    pub fn process(&self, sample: f32) -> f32 {
        if !self.is_enabled() || self.muted.load(Ordering::Relaxed) {
            return 0.0;
        }
        let vol = self.volume.load(Ordering::Relaxed);
        sample * vol
    }
}

pub struct ChannelSlot {
    pub stream: Option<Stream>,
    pub strip: Arc<ChannelStrip>,
    pub master_consumer: Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
    pub monitor_consumer: Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
}

pub struct AudioEngine {
    pub channels: Vec<ChannelSlot>, // Slot 0 = Mic, Slots 1-4 = Aux Channels 1 to 4
    _master_output_stream: Stream,
    _monitor_output_stream: Stream,
    pub master_volume: Arc<AtomicF32>,
    pub monitor_volume: Arc<AtomicF32>,
}

impl AudioEngine {
    /// Starts the core audio engine with a fixed pool (Mic + 4 Aux channel slots).
    pub fn start(
        mic_device_name: &str,
        master_output_name: &str,
        monitor_output_name: &str,
    ) -> Result<Self, anyhow::Error> {
        let host = cpal::default_host();
        let mut channels = Vec::new();

        let mut master_consumers_for_output = Vec::new();
        let mut monitor_consumers_for_output = Vec::new();
        let mut all_strips_for_output = Vec::new();

        // --- SLOT 0: Main Microphone (Enabled by default) ---
        let mic_slot = Self::create_channel_slot(&host, Some(mic_device_name), true)?;
        master_consumers_for_output.push(Arc::clone(&mic_slot.master_consumer));
        monitor_consumers_for_output.push(Arc::clone(&mic_slot.monitor_consumer));
        all_strips_for_output.push(Arc::clone(&mic_slot.strip));
        channels.push(mic_slot);

        // --- SLOTS 1 to 4: Auxiliary Channels (Initially empty/disabled in the pool) ---
        for i in 1..=4 {
            let aux_slot = Self::create_channel_slot(&host, None, false)?;
            master_consumers_for_output.push(Arc::clone(&aux_slot.master_consumer));
            monitor_consumers_for_output.push(Arc::clone(&aux_slot.monitor_consumer));
            all_strips_for_output.push(Arc::clone(&aux_slot.strip));
            channels.push(aux_slot);
            println!("Initialized empty Aux Channel Slot [{}] in pool.", i);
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
        let m_strips = all_strips_for_output.clone();

        let master_output_stream = master_dev.build_output_stream(
            &master_config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                for sample in data.iter_mut() {
                    let mut mixed = 0.0;
                    for (consumer_arc, strip) in m_consumers.iter().zip(&m_strips) {
                        let raw = if let Ok(mut guard) = consumer_arc.try_lock() {
                            if let Some(ref mut cons) = *guard {
                                cons.pop().unwrap_or(0.0)
                            } else {
                                0.0
                            }
                        } else {
                            0.0
                        };
                        mixed += strip.process(raw);
                    }
                    let m_vol = master_vol_clone.load(Ordering::Relaxed);
                    *sample = (mixed * m_vol).clamp(-1.0, 1.0);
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
        )?;

        println!("🚀 Dynamic Multi-channel Audio Engine active!");

        Ok(Self {
            channels,
            _master_output_stream: master_output_stream,
            _monitor_output_stream: monitor_output_stream,
            master_volume,
            monitor_volume,
        })
    }

    /// Helper to build or rebuild the monitor output stream.
    fn build_monitor_output_stream(
        host: &cpal::Host,
        monitor_output_name: &str,
        channels: &[ChannelSlot],
        monitor_volume: Arc<AtomicF32>,
    ) -> Result<Stream, anyhow::Error> {
        let monitor_dev = host.devices()?
            .find(|d| d.name().map(|n| n.contains(monitor_output_name)).unwrap_or(false))
            .ok_or_else(|| anyhow::anyhow!("Monitor output device '{}' not found", monitor_output_name))?;
        println!("Monitor Output -> {}", monitor_dev.name()?);

        let monitor_config: cpal::StreamConfig = monitor_dev.default_output_config()?.into();
        
        let mon_consumers: Vec<_> = channels.iter().map(|c| Arc::clone(&c.monitor_consumer)).collect();
        let mon_strips: Vec<_> = channels.iter().map(|c| Arc::clone(&c.strip)).collect();
        let monitor_vol_clone = monitor_volume;

        let monitor_output_stream = monitor_dev.build_output_stream(
            &monitor_config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                for sample in data.iter_mut() {
                    let mut mixed = 0.0;
                    for (consumer_arc, strip) in mon_consumers.iter().zip(&mon_strips) {
                        let raw = if let Ok(mut guard) = consumer_arc.try_lock() {
                            if let Some(ref mut cons) = *guard {
                                cons.pop().unwrap_or(0.0)
                            } else {
                                0.0
                            }
                        } else {
                            0.0
                        };
                        mixed += strip.process(raw);
                    }
                    let mon_vol = monitor_vol_clone.load(Ordering::Relaxed);
                    *sample = (mixed * mon_vol).clamp(-1.0, 1.0);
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
        let strip = Arc::new(ChannelStrip::new(1.0, enabled));
        let master_consumer_arc = Arc::new(Mutex::new(None));
        let monitor_consumer_arc = Arc::new(Mutex::new(None));
        let mut stream = None;

        if let Some(name) = device_name {
            let rb_master = HeapRb::<f32>::new(32768);
            let (prod_master, master_cons) = rb_master.split();
            *master_consumer_arc.lock().unwrap() = Some(master_cons);

            let rb_monitor = HeapRb::<f32>::new(32768);
            let (prod_monitor, monitor_cons) = rb_monitor.split();
            *monitor_consumer_arc.lock().unwrap() = Some(monitor_cons);

            stream = Some(Self::build_input_stream_for_device(host, name, prod_master, prod_monitor)?);
        }

        Ok(ChannelSlot {
            stream,
            strip,
            master_consumer: master_consumer_arc,
            monitor_consumer: monitor_consumer_arc,
        })
    }

    /// Builds a standard input stream or automatically falls back to WASAPI loopback if given a playback device.
    fn build_input_stream_for_device(
        host: &cpal::Host,
        device_name: &str,
        mut prod_master: ringbuf::HeapProducer<f32>,
        mut prod_monitor: ringbuf::HeapProducer<f32>,
    ) -> Result<Stream, anyhow::Error> {
        let name_string = device_name.to_string();
        let name_string_for_err = name_string.clone();

        let device = host.devices()?
            .find(|d| d.name().map(|n| n.contains(&name_string)).unwrap_or(false))
            .ok_or_else(|| anyhow::anyhow!("Device matching '{}' not found", name_string))?;

        println!("-> Opening stream (Input/Loopback) for: {}", device.name()?);

        let (sample_format, stream_config) = match device.default_input_config() {
            Ok(config) => (config.sample_format(), config.into()),
            Err(_) => {
                let config = device.default_output_config().map_err(|e| {
                    anyhow::anyhow!("Device '{}' does not support valid audio configurations: {}", name_string, e)
                })?;
                (config.sample_format(), config.into())
            }
        };

        let err_fn = move |err| eprintln!("Error on stream '{}': {}", name_string_for_err, err);

        let stream = match sample_format {
            SampleFormat::F32 => device.build_input_stream(
                &stream_config,
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    for &sample in data {
                        let _ = prod_master.push(sample);
                        let _ = prod_monitor.push(sample);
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
                        let _ = prod_master.push(converted);
                        let _ = prod_monitor.push(converted);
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

    /// Dynamically starts or swaps any channel slot (0 for Mic, 1-4 for Aux channels) on the fly.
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

        let new_stream = Self::build_input_stream_for_device(&host, device_name, prod_master, prod_monitor)?;
        slot.stream = Some(new_stream);
        slot.strip.set_enabled(true);

        let label = if slot_index == 0 { "Main Mic" } else { &format!("Aux Slot {}", slot_index) };
        println!("✅ {} active with device '{}'", label, device_name);
        Ok(())
    }

    /// Dynamically stops a channel slot on the fly, releasing the audio device.
    pub fn stop_channel(&mut self, slot_index: usize) -> Result<(), anyhow::Error> {
        if slot_index >= self.channels.len() {
            return Err(anyhow::anyhow!("Invalid channel slot index."));
        }

        let slot = &mut self.channels[slot_index];
        slot.stream = None; 
        
        *slot.master_consumer.lock().unwrap() = None;
        *slot.monitor_consumer.lock().unwrap() = None;

        slot.strip.set_enabled(false);

        println!("⏹️ Channel Slot [{}] stopped and removed from mix.", slot_index);
        Ok(())
    }

    /// Dynamically switches the monitor output device (headphones/speakers) on the fly.
    pub fn switch_monitor_device(&mut self, monitor_output_name: &str) -> Result<(), anyhow::Error> {
        let host = cpal::default_host();
        let new_stream = Self::build_monitor_output_stream(
            &host,
            monitor_output_name,
            &self.channels,
            Arc::clone(&self.monitor_volume),
        )?;
        
        // Replace old stream (dropping it automatically closes the previous device stream)
        self._monitor_output_stream = new_stream;
        println!("🎧 Successfully switched monitor output to '{}'", monitor_output_name);
        Ok(())
    }
}

// V4
//use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
// use cpal::{SampleFormat, Stream};
// use ringbuf::HeapRb;
// use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
// use std::sync::{Arc, Mutex};

// /// A thread-safe atomic f32 implementation using AtomicU32 bit representation.
// pub struct AtomicF32 {
//     bits: AtomicU32,
// }

// impl AtomicF32 {
//     pub fn new(value: f32) -> Self {
//         Self {
//             bits: AtomicU32::new(value.to_bits()),
//         }
//     }

//     pub fn load(&self, ordering: Ordering) -> f32 {
//         f32::from_bits(self.bits.load(ordering))
//     }

//     pub fn store(&self, value: f32, ordering: Ordering) {
//         self.bits.store(value.to_bits(), ordering);
//     }
// }

// /// Represents an individual audio channel strip (Volume, Mute, Enabled state)
// pub struct ChannelStrip {
//     pub volume: Arc<AtomicF32>,
//     pub muted: Arc<AtomicBool>,
//     pub enabled: Arc<AtomicBool>,
// }

// impl ChannelStrip {
//     pub fn new(initial_volume: f32, enabled: bool) -> Self {
//         Self {
//             volume: Arc::new(AtomicF32::new(initial_volume)),
//             muted: Arc::new(AtomicBool::new(false)),
//             enabled: Arc::new(AtomicBool::new(enabled)),
//         }
//     }

//     pub fn set_volume(&self, vol: f32) {
//         self.volume.store(vol.clamp(0.0, 2.0), Ordering::Relaxed);
//     }

//     pub fn set_muted(&self, mute: bool) {
//         self.muted.store(mute, Ordering::Relaxed);
//     }

//     pub fn set_enabled(&self, en: bool) {
//         self.enabled.store(en, Ordering::Relaxed);
//     }

//     pub fn is_enabled(&self) -> bool {
//         self.enabled.load(Ordering::Relaxed)
//     }

//     #[inline]
//     pub fn process(&self, sample: f32) -> f32 {
//         if !self.is_enabled() || self.muted.load(Ordering::Relaxed) {
//             return 0.0;
//         }
//         let vol = self.volume.load(Ordering::Relaxed);
//         sample * vol
//     }
// }

// pub struct ChannelSlot {
//     pub stream: Option<Stream>,
//     pub strip: Arc<ChannelStrip>,
//     pub master_consumer: Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
//     pub monitor_consumer: Arc<Mutex<Option<ringbuf::HeapConsumer<f32>>>>,
// }

// pub struct AudioEngine {
//     pub channels: Vec<ChannelSlot>, // Slot 0 = Mic, Slots 1-4 = Aux Channels 1 to 4
//     _master_output_stream: Stream,
//     _monitor_output_stream: Stream,
//     pub master_volume: Arc<AtomicF32>,
//     pub monitor_volume: Arc<AtomicF32>,
// }

// impl AudioEngine {
//     /// Starts the core audio engine with a fixed pool (Mic + 4 Aux channel slots).
//     pub fn start(
//         mic_device_name: &str,
//         master_output_name: &str,
//         monitor_output_name: &str,
//     ) -> Result<Self, anyhow::Error> {
//         let host = cpal::default_host();
//         let mut channels = Vec::new();

//         let mut master_consumers_for_output = Vec::new();
//         let mut monitor_consumers_for_output = Vec::new();
//         let mut all_strips_for_output = Vec::new();

//         // --- SLOT 0: Main Microphone (Enabled by default) ---
//         let mic_slot = Self::create_channel_slot(&host, Some(mic_device_name), true)?;
//         master_consumers_for_output.push(Arc::clone(&mic_slot.master_consumer));
//         monitor_consumers_for_output.push(Arc::clone(&mic_slot.monitor_consumer));
//         all_strips_for_output.push(Arc::clone(&mic_slot.strip));
//         channels.push(mic_slot);

//         // --- SLOTS 1 to 4: Auxiliary Channels (Initially empty/disabled in the pool) ---
//         for i in 1..=4 {
//             let aux_slot = Self::create_channel_slot(&host, None, false)?;
//             master_consumers_for_output.push(Arc::clone(&aux_slot.master_consumer));
//             monitor_consumers_for_output.push(Arc::clone(&aux_slot.monitor_consumer));
//             all_strips_for_output.push(Arc::clone(&aux_slot.strip));
//             channels.push(aux_slot);
//             println!("Initialized empty Aux Channel Slot [{}] in pool.", i);
//         }

//         // 2. Setup Master Output Device (e.g., CABLE Input)
//         let master_dev = host.devices()?
//             .find(|d| d.name().map(|n| n.contains(master_output_name)).unwrap_or(false))
//             .ok_or_else(|| anyhow::anyhow!("Master output device '{}' not found", master_output_name))?;
//         println!("Master Output -> {}", master_dev.name()?);

//         let master_config: cpal::StreamConfig = master_dev.default_output_config()?.into();
//         let master_volume = Arc::new(AtomicF32::new(1.0));
//         let master_vol_clone = Arc::clone(&master_volume);
        
//         let m_consumers = master_consumers_for_output;
//         let m_strips = all_strips_for_output.clone();

//         let master_output_stream = master_dev.build_output_stream(
//             &master_config,
//             move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
//                 for sample in data.iter_mut() {
//                     let mut mixed = 0.0;
//                     for (consumer_arc, strip) in m_consumers.iter().zip(&m_strips) {
//                         let raw = if let Ok(mut guard) = consumer_arc.try_lock() {
//                             if let Some(ref mut cons) = *guard {
//                                 cons.pop().unwrap_or(0.0)
//                             } else {
//                                 0.0
//                             }
//                         } else {
//                             0.0
//                         };
//                         mixed += strip.process(raw);
//                     }
//                     let m_vol = master_vol_clone.load(Ordering::Relaxed);
//                     *sample = (mixed * m_vol).clamp(-1.0, 1.0);
//                 }
//             },
//             |err| eprintln!("Master output error: {}", err),
//             None,
//         )?;
//         master_output_stream.play()?;

//         // 3. Setup Monitor Output Device (e.g., Headphones)
//         let monitor_dev = host.devices()?
//             .find(|d| d.name().map(|n| n.contains(monitor_output_name)).unwrap_or(false))
//             .ok_or_else(|| anyhow::anyhow!("Monitor output device '{}' not found", monitor_output_name))?;
//         println!("Monitor Output -> {}", monitor_dev.name()?);

//         let monitor_config: cpal::StreamConfig = monitor_dev.default_output_config()?.into();
//         let monitor_volume = Arc::new(AtomicF32::new(1.0));
//         let monitor_vol_clone = Arc::clone(&monitor_volume);

//         let mon_consumers = monitor_consumers_for_output;
//         let mon_strips = all_strips_for_output;

//         let monitor_output_stream = monitor_dev.build_output_stream(
//             &monitor_config,
//             move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
//                 for sample in data.iter_mut() {
//                     let mut mixed = 0.0;
//                     for (consumer_arc, strip) in mon_consumers.iter().zip(&mon_strips) {
//                         let raw = if let Ok(mut guard) = consumer_arc.try_lock() {
//                             if let Some(ref mut cons) = *guard {
//                                 cons.pop().unwrap_or(0.0)
//                             } else {
//                                 0.0
//                             }
//                         } else {
//                             0.0
//                         };
//                         mixed += strip.process(raw);
//                     }
//                     let mon_vol = monitor_vol_clone.load(Ordering::Relaxed);
//                     *sample = (mixed * mon_vol).clamp(-1.0, 1.0);
//                 }
//             },
//             |err| eprintln!("Monitor output error: {}", err),
//             None,
//         )?;
//         monitor_output_stream.play()?;

//         println!("🚀 Dynamic Multi-channel Audio Engine active!");

//         Ok(Self {
//             channels,
//             _master_output_stream: master_output_stream,
//             _monitor_output_stream: monitor_output_stream,
//             master_volume,
//             monitor_volume,
//         })
//     }

//     fn create_channel_slot(
//         host: &cpal::Host,
//         device_name: Option<&str>,
//         enabled: bool,
//     ) -> Result<ChannelSlot, anyhow::Error> {
//         let strip = Arc::new(ChannelStrip::new(1.0, enabled));
//         let master_consumer_arc = Arc::new(Mutex::new(None));
//         let monitor_consumer_arc = Arc::new(Mutex::new(None));
//         let mut stream = None;

//         if let Some(name) = device_name {
//             let rb_master = HeapRb::<f32>::new(32768);
//             let (prod_master, master_cons) = rb_master.split();
//             *master_consumer_arc.lock().unwrap() = Some(master_cons);

//             let rb_monitor = HeapRb::<f32>::new(32768);
//             let (prod_monitor, monitor_cons) = rb_monitor.split();
//             *monitor_consumer_arc.lock().unwrap() = Some(monitor_cons);

//             stream = Some(Self::build_input_stream_for_device(host, name, prod_master, prod_monitor)?);
//         }

//         Ok(ChannelSlot {
//             stream,
//             strip,
//             master_consumer: master_consumer_arc,
//             monitor_consumer: monitor_consumer_arc,
//         })
//     }

//     /// Builds a standard input stream or automatically falls back to WASAPI loopback if given a playback device.
//     fn build_input_stream_for_device(
//         host: &cpal::Host,
//         device_name: &str,
//         mut prod_master: ringbuf::HeapProducer<f32>,
//         mut prod_monitor: ringbuf::HeapProducer<f32>,
//     ) -> Result<Stream, anyhow::Error> {
//         let name_string = device_name.to_string();
//         let name_string_for_err = name_string.clone();

//         let device = host.devices()?
//             .find(|d| d.name().map(|n| n.contains(&name_string)).unwrap_or(false))
//             .ok_or_else(|| anyhow::anyhow!("Device matching '{}' not found", name_string))?;

//         println!("-> Opening stream (Input/Loopback) for: {}", device.name()?);

//         // Try standard input config first (mics, CABLE Output). 
//         // If it's a playback device (like Voicemeeter In or app endpoints), fallback to output config for loopback.
//         let (sample_format, stream_config) = match device.default_input_config() {
//             Ok(config) => (config.sample_format(), config.into()),
//             Err(_) => {
//                 let config = device.default_output_config().map_err(|e| {
//                     anyhow::anyhow!("Device '{}' does not support valid audio configurations: {}", name_string, e)
//                 })?;
//                 (config.sample_format(), config.into())
//             }
//         };

//         let err_fn = move |err| eprintln!("Error on stream '{}': {}", name_string_for_err, err);

//         let stream = match sample_format {
//             SampleFormat::F32 => device.build_input_stream(
//                 &stream_config,
//                 move |data: &[f32], _: &cpal::InputCallbackInfo| {
//                     for &sample in data {
//                         let _ = prod_master.push(sample);
//                         let _ = prod_monitor.push(sample);
//                     }
//                 },
//                 err_fn,
//                 None,
//             )?,
//             SampleFormat::I16 => device.build_input_stream(
//                 &stream_config,
//                 move |data: &[i16], _: &cpal::InputCallbackInfo| {
//                     for &sample in data {
//                         let converted = sample as f32 / i16::MAX as f32;
//                         let _ = prod_master.push(converted);
//                         let _ = prod_monitor.push(converted);
//                     }
//                 },
//                 err_fn,
//                 None,
//             )?,
//             _ => return Err(anyhow::anyhow!("Unsupported sample format for {}", name_string)),
//         };

//         stream.play()?;
//         Ok(stream)
//     }

//     /// Dynamically starts or swaps an app/device on an auxiliary channel slot (1 to 4) on the fly.
//     pub fn start_channel(&mut self, slot_index: usize, device_name: &str) -> Result<(), anyhow::Error> {
//         if slot_index == 0 || slot_index >= self.channels.len() {
//             return Err(anyhow::anyhow!("Invalid channel slot index. Slot 0 is reserved for Mic; use slots 1-4."));
//         }

//         let host = cpal::default_host();
//         let slot = &mut self.channels[slot_index];

//         slot.stream = None; // Drops existing stream and frees device

//         let rb_master = HeapRb::<f32>::new(32768);
//         let (prod_master, master_cons) = rb_master.split();
//         *slot.master_consumer.lock().unwrap() = Some(master_cons);

//         let rb_monitor = HeapRb::<f32>::new(32768);
//         let (prod_monitor, monitor_cons) = rb_monitor.split();
//         *slot.monitor_consumer.lock().unwrap() = Some(monitor_cons);

//         let new_stream = Self::build_input_stream_for_device(&host, device_name, prod_master, prod_monitor)?;
//         slot.stream = Some(new_stream);
//         slot.strip.set_enabled(true);

//         println!("✅ Channel Slot [{}] active with device '{}'", slot_index, device_name);
//         Ok(())
//     }

//     /// Dynamically stops an auxiliary channel slot on the fly, releasing the audio device.
//     pub fn stop_channel(&mut self, slot_index: usize) -> Result<(), anyhow::Error> {
//         if slot_index == 0 || slot_index >= self.channels.len() {
//             return Err(anyhow::anyhow!("Invalid channel slot index."));
//         }

//         let slot = &mut self.channels[slot_index];
//         slot.stream = None; 
        
//         *slot.master_consumer.lock().unwrap() = None;
//         *slot.monitor_consumer.lock().unwrap() = None;

//         slot.strip.set_enabled(false);

//         println!("⏹️ Channel Slot [{}] stopped and removed from mix.", slot_index);
//         Ok(())
//     }
// }

// V2 
//use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
// use cpal::{SampleFormat, Stream};
// use ringbuf::HeapRb;
// use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
// use std::sync::Arc;

// /// A thread-safe atomic f32 implementation using AtomicU32 bit representation.
// pub struct AtomicF32 {
//     bits: AtomicU32,
// }

// impl AtomicF32 {
//     pub fn new(value: f32) -> Self {
//         Self {
//             bits: AtomicU32::new(value.to_bits()),
//         }
//     }

//     pub fn load(&self, ordering: Ordering) -> f32 {
//         f32::from_bits(self.bits.load(ordering))
//     }

//     pub fn store(&self, value: f32, ordering: Ordering) {
//         self.bits.store(value.to_bits(), ordering);
//     }
// }

// pub struct AudioMixer {
//     pub volume: Arc<AtomicF32>,
// }

// impl AudioMixer {
//     pub fn new(initial_volume: f32) -> Self {
//         Self {
//             volume: Arc::new(AtomicF32::new(initial_volume)),
//         }
//     }

//     pub fn set_volume(&self, vol: f32) {
//         self.volume.store(vol.clamp(0.0, 2.0), Ordering::Relaxed);
//     }

//     pub fn get_volume(&self) -> f32 {
//         self.volume.load(Ordering::Relaxed)
//     }

//     #[inline]
//     pub fn process_sample(&self, sample: f32) -> f32 {
//         let vol = self.volume.load(Ordering::Relaxed);
//         // Apply volume scaling and clamp to prevent clipping distortion
//         (sample * vol).clamp(-1.0, 1.0)
//     }
// }

// pub struct AudioEngine {
//     input_stream: Stream,
//     output_stream: Stream,
//     pub mixer: Arc<AudioMixer>,
//     is_running: Arc<AtomicBool>,
// }

// impl AudioEngine {
//     /// Starts a live audio pass-through stream from a specified input device to an output device.
//     pub fn start(input_device_name: &str, output_device_name: &str) -> Result<Self, anyhow::Error> {
//         let host = cpal::default_host();

//         // 1. Find target Input Device
//         let input_device = host.devices()?
//             .find(|d| d.name().map(|n| n.contains(input_device_name)).unwrap_or(false))
//             .ok_or_else(|| anyhow::anyhow!("Input device matching '{}' not found", input_device_name))?;

//         // 2. Find target Output Device
//         let output_device = host.devices()?
//             .find(|d| d.name().map(|n| n.contains(output_device_name)).unwrap_or(false))
//             .ok_or_else(|| anyhow::anyhow!("Output device matching '{}' not found", output_device_name))?;

//         println!("Using Input:  {}", input_device.name()?);
//         println!("Using Output: {}", output_device.name()?);

//         let input_config = input_device.default_input_config()?;
//         let output_config = output_device.default_output_config()?;

//         let sample_format = input_config.sample_format();
//         let input_stream_config: cpal::StreamConfig = input_config.into();
//         let output_stream_config: cpal::StreamConfig = output_config.into();

//         // 3. Create a lock-free ring buffer for thread-safe sample transfer
//         let rb = HeapRb::<f32>::new(32768);
//         let (mut producer, mut consumer) = rb.split();

//         // 4. Instantiate our Mixer layer
//         let mixer = Arc::new(AudioMixer::new(1.0));
//         let mixer_clone = Arc::clone(&mixer);

//         // 5. Build Input Stream (handles conversion of F32 or I16 samples)
//         let err_fn = |err| eprintln!("An error occurred on input stream: {}", err);
        
//         let input_stream = match sample_format {
//             SampleFormat::F32 => input_device.build_input_stream(
//                 &input_stream_config,
//                 move |data: &[f32], _: &cpal::InputCallbackInfo| {
//                     for &sample in data {
//                         let _ = producer.push(sample);
//                     }
//                 },
//                 err_fn,
//                 None,
//             )?,
//             SampleFormat::I16 => input_device.build_input_stream(
//                 &input_stream_config,
//                 move |data: &[i16], _: &cpal::InputCallbackInfo| {
//                     for &sample in data {
//                         let _ = producer.push(sample as f32 / i16::MAX as f32);
//                     }
//                 },
//                 err_fn,
//                 None,
//             )?,
//             _ => return Err(anyhow::anyhow!("Unsupported input sample format")),
//         };

//         // 6. Build Output Stream (Pass-through routed through Mixer)
//         let output_stream = output_device.build_output_stream(
//             &output_stream_config,
//             move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
//                 for sample in data.iter_mut() {
//                     let raw_sample = consumer.pop().unwrap_or(0.0);
//                     *sample = mixer_clone.process_sample(raw_sample);
//                 }
//             },
//             |err| eprintln!("An error occurred on output stream: {}", err),
//             None,
//         )?;

//         input_stream.play()?;
//         output_stream.play()?;

//         println!("Audio pass-through engine active!");

//         Ok(Self {
//             input_stream,
//             output_stream,
//             mixer,
//             is_running: Arc::new(AtomicBool::new(true)),
//         })
//     }
// }

// V1

//use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
// use cpal::{SampleFormat, Stream};
// use ringbuf::HeapRb;
// use std::sync::atomic::{AtomicBool, Ordering};
// use std::sync::Arc;

// pub struct AudioEngine {
//     input_stream: Stream,
//     output_stream: Stream,
//     is_running: Arc<AtomicBool>,
// }

// impl AudioEngine {
//     /// Starts a live audio pass-through stream from a specified input device to an output device.
//     pub fn start(input_device_name: &str, output_device_name: &str) -> Result<Self, anyhow::Error> {
//         let host = cpal::default_host();

//         // 1. Find target Input Device
//         let input_device = host.devices()?
//             .find(|d| d.name().map(|n| n.contains(input_device_name)).unwrap_or(false))
//             .ok_or_else(|| anyhow::anyhow!("Input device matching '{}' not found", input_device_name))?;

//         // 2. Find target Output Device
//         let output_device = host.devices()?
//             .find(|d| d.name().map(|n| n.contains(output_device_name)).unwrap_or(false))
//             .ok_or_else(|| anyhow::anyhow!("Output device matching '{}' not found", output_device_name))?;

//         println!("Using Input:  {}", input_device.name()?);
//         println!("Using Output: {}", output_device.name()?);

//         let input_config = input_device.default_input_config()?;
//         let output_config = output_device.default_output_config()?;

//         let sample_format = input_config.sample_format();
//         let input_stream_config: cpal::StreamConfig = input_config.into();
//         let output_stream_config: cpal::StreamConfig = output_config.into();

//         // 3. Create a lock-free ring buffer for thread-safe sample transfer
//         let rb = HeapRb::<f32>::new(32768);
//         let (mut producer, mut consumer) = rb.split();

//         // 4. Build Input Stream (handles conversion of F32 or I16 samples)
//         let err_fn = |err| eprintln!("An error occurred on input stream: {}", err);
        
//         let input_stream = match sample_format {
//             SampleFormat::F32 => input_device.build_input_stream(
//                 &input_stream_config,
//                 move |data: &[f32], _: &cpal::InputCallbackInfo| {
//                     for &sample in data {
//                         let _ = producer.push(sample);
//                     }
//                 },
//                 err_fn,
//                 None,
//             )?,
//             SampleFormat::I16 => input_device.build_input_stream(
//                 &input_stream_config,
//                 move |data: &[i16], _: &cpal::InputCallbackInfo| {
//                     for &sample in data {
//                         let _ = producer.push(sample as f32 / i16::MAX as f32);
//                     }
//                 },
//                 err_fn,
//                 None,
//             )?,
//             _ => return Err(anyhow::anyhow!("Unsupported input sample format")),
//         };

//         // 5. Build Output Stream (Pass-through with optional volume scaling / clamping)
//         let output_stream = output_device.build_output_stream(
//             &output_stream_config,
//             move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
//                 for sample in data.iter_mut() {
//                     let raw_sample = consumer.pop().unwrap_or(0.0);
//                     // Apply volume multiplier and clamp to prevent clipping
//                     *sample = (raw_sample * 1.0).clamp(-1.0, 1.0);
//                 }
//             },
//             |err| eprintln!("An error occurred on output stream: {}", err),
//             None,
//         )?;

//         input_stream.play()?;
//         output_stream.play()?;

//         println!("Audio pass-through engine active!");

//         Ok(Self {
//             input_stream,
//             output_stream,
//             is_running: Arc::new(AtomicBool::new(true)),
//         })
//     }
// }