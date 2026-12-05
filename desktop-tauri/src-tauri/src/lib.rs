use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use local_ip_address::{list_afinet_netifas, local_ip};
use mdns_sd::{ServiceDaemon, ServiceInfo};
use rand::Rng;
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, UdpSocket};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::State;

const MAGIC: u16 = 0x4350; // "CP"
const HEADER_LEN: usize = 18;
const INPUT_SAMPLE_RATE: u32 = 48_000;
const PORT: u16 = 49152;

struct JitterBuffer {
    chunks: VecDeque<Vec<f32>>,
    head_offset: usize,
    queued_samples: usize,
    target_ms: f64,
    jitter_ms: f64,
    last_rx: Option<Instant>,
    last_tx_us: Option<u32>,
    last_seq: Option<u32>,
    packets_rx: u64,
    packets_lost: u64,
    primed: bool,
}

impl JitterBuffer {
    fn new() -> Self {
        Self {
            chunks: VecDeque::with_capacity(64),
            head_offset: 0,
            queued_samples: 0,
            target_ms: 10.0,
            jitter_ms: 1.0,
            last_rx: None,
            last_tx_us: None,
            last_seq: None,
            packets_rx: 0,
            packets_lost: 0,
            primed: false,
        }
    }

    fn push_samples(&mut self, seq: Option<u32>, tx_us: Option<u32>, samples: Vec<f32>) {
        if samples.is_empty() {
            return;
        }
        let now = Instant::now();
        self.packets_rx += 1;

        if let (Some(s), Some(prev)) = (seq, self.last_seq) {
            let gap = s.wrapping_sub(prev).wrapping_sub(1);
            if gap > 0 && gap < 100 {
                self.packets_lost += gap as u64;
            }
        }
        if seq.is_some() {
            self.last_seq = seq;
        }

        if let (Some(prev_rx), Some(cur_tx), Some(prev_tx)) = (self.last_rx, tx_us, self.last_tx_us) {
            let rx_dt = now.duration_since(prev_rx).as_secs_f64() * 1000.0;
            let tx_dt = cur_tx.wrapping_sub(prev_tx) as f64 / 1000.0;
            let disp = (rx_dt - tx_dt).abs();
            self.jitter_ms += (disp - self.jitter_ms) / 16.0;
            self.target_ms = (6.0 + 2.5 * self.jitter_ms).clamp(6.0, 45.0);
        }

        self.last_rx = Some(now);
        if tx_us.is_some() {
            self.last_tx_us = tx_us;
        }

        self.queued_samples += samples.len();
        self.chunks.push_back(samples);

        let buffered_ms = (self.queued_samples as f64 * 1000.0) / INPUT_SAMPLE_RATE as f64;
        if !self.primed && buffered_ms >= self.target_ms {
            self.primed = true;
        }
    }

    fn pop_into(&mut self, out: &mut [f32]) {
        if !self.primed || self.chunks.is_empty() {
            out.fill(0.0);
            return;
        }

        let max_samples = (((self.target_ms + 18.0) / 1000.0) * INPUT_SAMPLE_RATE as f64) as usize;
        while self.queued_samples > max_samples && self.chunks.len() > 1 {
            if let Some(dropped) = self.chunks.pop_front() {
                self.queued_samples = self.queued_samples.saturating_sub(dropped.len() - self.head_offset);
                self.head_offset = 0;
            }
        }

        let mut pos = 0;
        while pos < out.len() {
            let Some(front) = self.chunks.front() else {
                break;
            };
            let avail = front.len() - self.head_offset;
            let take = avail.min(out.len() - pos);
            out[pos..pos + take].copy_from_slice(&front[self.head_offset..self.head_offset + take]);
            pos += take;
            self.head_offset += take;
            self.queued_samples = self.queued_samples.saturating_sub(take);

            if self.head_offset >= front.len() {
                self.chunks.pop_front();
                self.head_offset = 0;
            }
        }

        if pos < out.len() {
            out[pos..].fill(0.0);
            self.primed = false;
        }
    }
}

struct WavRecorder {
    writer: BufWriter<File>,
    data_bytes: u32,
    path: String,
}

impl WavRecorder {
    fn start_new(sample_rate: u32) -> Option<Self> {
        let base_dir = std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        let desktop = base_dir.join("Desktop");
        let dir = if desktop.exists() { desktop } else { base_dir };
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let path_buf = dir.join(format!("CaliberMic_{}.wav", ts));
        let path_str = path_buf.to_string_lossy().to_string();

        let file = File::create(&path_buf).ok()?;
        let mut writer = BufWriter::new(file);
        // Write 44-byte placeholder WAV header (Mono 16-bit PCM)
        let mut header = [0u8; 44];
        header[0..4].copy_from_slice(b"RIFF");
        header[8..12].copy_from_slice(b"WAVE");
        header[12..16].copy_from_slice(b"fmt ");
        header[16..20].copy_from_slice(&16u32.to_le_bytes());
        header[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM
        header[22..24].copy_from_slice(&1u16.to_le_bytes()); // Mono
        header[24..28].copy_from_slice(&sample_rate.to_le_bytes());
        header[28..32].copy_from_slice(&(sample_rate * 2).to_le_bytes());
        header[32..34].copy_from_slice(&2u16.to_le_bytes());
        header[34..36].copy_from_slice(&16u16.to_le_bytes());
        header[36..40].copy_from_slice(b"data");
        writer.write_all(&header).ok()?;

        Some(Self {
            writer,
            data_bytes: 0,
            path: path_str,
        })
    }

    fn write_samples(&mut self, samples: &[f32]) {
        for &s in samples {
            let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
            if self.writer.write_all(&v.to_le_bytes()).is_ok() {
                self.data_bytes = self.data_bytes.saturating_add(2);
            }
        }
    }

    fn finish(mut self) -> String {
        let _ = self.writer.flush();
        if let Ok(mut file) = self.writer.into_inner() {
            let riff_size = 36u32.saturating_add(self.data_bytes);
            let _ = file.seek(SeekFrom::Start(4));
            let _ = file.write_all(&riff_size.to_le_bytes());
            let _ = file.seek(SeekFrom::Start(40));
            let _ = file.write_all(&self.data_bytes.to_le_bytes());
        }
        self.path
    }
}

struct DspState {
    fade: f32,
    env: f32,
    agc_gain: f32,
    low_lp: f32,
    high_lp: f32,
    hp_prev_in: f32,
    hp_prev_out: f32,
    tone_phase: f32,
    sibilance_env: f32,
    reverb_tail: f32,
    voice_active: bool,
    echo_buf: Vec<f32>,
    echo_pos: usize,
    waveform: VecDeque<f32>,
    peak: f32,
    rms_db: f32,
}

impl DspState {
    fn new() -> Self {
        let mut wf = VecDeque::with_capacity(56);
        for _ in 0..56 {
            wf.push_back(0.0);
        }
        Self {
            fade: 1.0,
            env: 0.0,
            agc_gain: 1.0,
            low_lp: 0.0,
            high_lp: 0.0,
            hp_prev_in: 0.0,
            hp_prev_out: 0.0,
            tone_phase: 0.0,
            sibilance_env: 0.0,
            reverb_tail: 0.0,
            voice_active: false,
            echo_buf: vec![0.0; 3200],
            echo_pos: 0,
            waveform: wf,
            peak: 0.0,
            rms_db: -60.0,
        }
    }
}

struct SharedEngine {
    jb: Mutex<JitterBuffer>,
    dsp: Mutex<DspState>,
    recorder: Mutex<Option<WavRecorder>>,
    muted: AtomicBool,
    denoise: AtomicBool,
    auto_level: AtomicBool,
    compressor: AtomicBool,
    de_esser: AtomicBool,
    room_echo: AtomicBool,
    de_reverb: AtomicBool,
    vad_mode: AtomicBool,
    monitor_mode: AtomicBool,
    bytes_rx_total: AtomicU64,
    stereo_pan: AtomicI32,
    test_tone: AtomicBool,
    recording: AtomicBool,
    gain_db: AtomicI32,
    gate_db: AtomicI32,
    eq_low: AtomicI32,
    eq_mid: AtomicI32,
    eq_high: AtomicI32,
    preset: Mutex<String>,
    usb_status: Mutex<String>,
    hotspot_status: Mutex<String>,
    audio_status: Mutex<String>,
    transport_mode: Mutex<String>,
    last_recording_path: Mutex<String>,
    last_packet_epoch_ms: AtomicU64,
    start_instant: Instant,
    lan_ip: Mutex<String>,
    pin_code: String,
    audio_cmd_tx: Mutex<mpsc::Sender<Option<usize>>>,
}

#[derive(Serialize)]
struct TelemetrySnapshot {
    peak: f32,
    rms_db: f32,
    waveform: Vec<f32>,
    target_ms: f64,
    jitter_ms: f64,
    loss_pct: f64,
    packets_rx: u64,
    connected: bool,
    transport_mode: String,
    usb_status: String,
    hotspot_status: String,
    audio_status: String,
    lan_ip: String,
    udp_port: u16,
    pin_code: String,
    muted: bool,
    preset: String,
    gain_db: i32,
    gate_db: i32,
    eq_low: i32,
    eq_mid: i32,
    eq_high: i32,
    denoise: bool,
    auto_level: bool,
    compressor: bool,
    de_esser: bool,
    room_echo: bool,
    de_reverb: bool,
    vad_mode: bool,
    monitor_mode: bool,
    bitrate_kbps: f64,
    voice_active: bool,
    stereo_pan: i32,
    test_tone: bool,
    recording: bool,
    last_recording_path: String,
}

#[derive(Serialize)]
struct OutputDevice {
    index: usize,
    name: String,
    is_virtual: bool,
}

fn process_dsp(engine: &SharedEngine, buf: &mut [f32]) {
    if buf.is_empty() {
        return;
    }

    let test_tone = engine.test_tone.load(Ordering::Relaxed);
    let muted = engine.muted.load(Ordering::Relaxed);
    let denoise = engine.denoise.load(Ordering::Relaxed);
    let auto_level = engine.auto_level.load(Ordering::Relaxed);
    let compressor = engine.compressor.load(Ordering::Relaxed);
    let gain_db = engine.gain_db.load(Ordering::Relaxed) as f32;
    let gate_db = engine.gate_db.load(Ordering::Relaxed) as f32;
    let eq_low = engine.eq_low.load(Ordering::Relaxed) as f32;
    let eq_mid = engine.eq_mid.load(Ordering::Relaxed) as f32;
    let eq_high = engine.eq_high.load(Ordering::Relaxed) as f32;
    let preset = engine.preset.lock().unwrap().clone();

    let mut dsp = engine.dsp.lock().unwrap();

    if test_tone {
        let phase_inc = 2.0 * std::f32::consts::PI * 440.0 / INPUT_SAMPLE_RATE as f32;
        for s in buf.iter_mut() {
            *s = dsp.tone_phase.sin() * 0.28;
            dsp.tone_phase += phase_inc;
            if dsp.tone_phase > 2.0 * std::f32::consts::PI {
                dsp.tone_phase -= 2.0 * std::f32::consts::PI;
            }
        }
    }

    let gain_lin = 10.0_f32.powf(gain_db / 20.0);
    let gate_lin = 10.0_f32.powf(gate_db / 20.0);
    let ceiling = 10.0_f32.powf(-0.3 / 20.0);
    let fade_step = 1.0 / (0.002 * INPUT_SAMPLE_RATE as f32);
    let target_fade = if muted && !test_tone { 0.0 } else { 1.0 };

    // Preset base EQ offsets
    let (p_low, p_mid, p_high) = match preset.as_str() {
        "Broadcast Voice" => (3.0, 2.0, 2.5),
        "Podcast Warmth" => (4.5, 0.5, -1.0),
        "Crisp Clarity" => (-1.5, 2.5, 4.5),
        _ => (0.0, 0.0, 0.0),
    };

    let low_g = 10.0_f32.powf((eq_low + p_low) / 20.0) - 1.0;
    let mid_g = 10.0_f32.powf((eq_mid + p_mid) / 20.0);
    let high_g = 10.0_f32.powf((eq_high + p_high) / 20.0) - 1.0;

    let mut block_peak = 0.0_f32;
    let mut sum_sq = 0.0_f32;

    for s in buf.iter_mut() {
        if dsp.fade < target_fade {
            dsp.fade = (dsp.fade + fade_step).min(target_fade);
        } else if dsp.fade > target_fade {
            dsp.fade = (dsp.fade - fade_step).max(target_fade);
        }

        let mut y = *s * gain_lin * dsp.fade;

        // 80 Hz High-pass rumble & plosive filter
        if denoise && !test_tone {
            let hp = 0.989 * (dsp.hp_prev_out + y - dsp.hp_prev_in);
            dsp.hp_prev_in = y;
            dsp.hp_prev_out = hp;
            y = hp;
        }

        // 3-band musical EQ (low shelf + mid presence + high air)
        if !test_tone {
            dsp.low_lp += 0.04 * (y - dsp.low_lp);
            dsp.high_lp += 0.35 * (y - dsp.high_lp);
            let low_band = dsp.low_lp;
            let high_band = y - dsp.high_lp;
            y = y * mid_g + low_band * low_g + high_band * high_g;
        }

        block_peak = block_peak.max(y.abs());
        *s = y;
    }

    // Smart Auto-Level (AGC)
    if auto_level && !test_tone && block_peak > gate_lin * 1.4 {
        let target_peak = 0.45_f32;
        let desired = (target_peak / block_peak.max(0.01)).clamp(0.4, 3.5);
        dsp.agc_gain += (desired - dsp.agc_gain) * 0.04;
    } else if !auto_level {
        dsp.agc_gain = 1.0;
    }

    // De-reverberation (reduces trailing room echo decay when speech drops)
    if engine.de_reverb.load(Ordering::Relaxed) && !test_tone {
        let decay = if block_peak < gate_lin * 1.5 { 0.65 } else { 0.88 };
        dsp.reverb_tail = block_peak.max(dsp.reverb_tail * decay);
        if dsp.reverb_tail > 0.001 && block_peak < dsp.reverb_tail * 0.72 {
            let dereverb_gain = (block_peak / dsp.reverb_tail).clamp(0.25, 1.0);
            for s in buf.iter_mut() {
                *s *= dereverb_gain;
            }
        }
    }

    // Voice Activity Detection (VAD) & Noise Gate
    dsp.env = block_peak.max(dsp.env * 0.90);
    let vad_on = engine.vad_mode.load(Ordering::Relaxed);
    let active_thresh = if vad_on { (gate_lin * 1.35).max(0.025) } else { gate_lin };
    let is_speaking = test_tone || dsp.env >= active_thresh;
    dsp.voice_active = is_speaking;
    let gate_scale = if !is_speaking {
        if vad_on || denoise { 0.004 } else { 0.025 }
    } else {
        1.0
    };

    // Soft-knee 3:1 Vocal Compressor + -0.3 dBFS Limiter
    let mut out_peak = 0.0_f32;
    for s in buf.iter_mut() {
        let mut y = *s * dsp.agc_gain * gate_scale;
        if compressor && !test_tone {
            let a = y.abs();
            let thresh = 0.35_f32;
            if a > thresh {
                let compressed = thresh + (a - thresh) / 3.0;
                y = y.signum() * compressed * 1.15;
            }
        }
        // De-Esser (tames harsh high-frequency sibilance bursts)
        if engine.de_esser.load(Ordering::Relaxed) && !test_tone {
            let hf_est = (y - dsp.low_lp).abs();
            dsp.sibilance_env = hf_est.max(dsp.sibilance_env * 0.85);
            if dsp.sibilance_env > 0.22 {
                let sib_att = (0.22 / dsp.sibilance_env).clamp(0.45, 1.0);
                y *= sib_att;
            }
        }

        // Studio Slapback / Room Echo (subtle 42ms warm studio space)
        if engine.room_echo.load(Ordering::Relaxed) && !test_tone {
            let delay_len = 2016usize; // ~42ms @ 48kHz
            let buf_len = dsp.echo_buf.len();
            let echo_pos = dsp.echo_pos;
            let read_idx = (echo_pos + buf_len - delay_len) % buf_len;
            let delayed = dsp.echo_buf[read_idx];
            dsp.echo_buf[echo_pos] = (y + delayed * 0.22).clamp(-1.0, 1.0);
            dsp.echo_pos = (echo_pos + 1) % buf_len;
            y = y * 0.86 + delayed * 0.24;
        }

        y = y.clamp(-ceiling, ceiling);
        out_peak = out_peak.max(y.abs());
        sum_sq += y * y;
        *s = y;
    }

    let rms = (sum_sq / buf.len() as f32).sqrt().max(1e-5);
    dsp.rms_db = (20.0 * rms.log10()).clamp(-60.0, 0.0);
    dsp.peak = out_peak;
    if dsp.waveform.len() >= 56 {
        dsp.waveform.pop_front();
    }
    dsp.waveform.push_back(out_peak);

    // Optional WAV Studio Recording
    if engine.recording.load(Ordering::Relaxed) {
        if let Ok(mut rec_guard) = engine.recorder.lock() {
            if let Some(rec) = rec_guard.as_mut() {
                rec.write_samples(buf);
            }
        }
    }
}

fn fill_interleaved_output<T: cpal::Sample + cpal::FromSample<f32>>(
    engine: &SharedEngine,
    data: &mut [T],
    out_channels: usize,
    out_rate: u32,
) {
    if out_channels == 0 || data.is_empty() {
        return;
    }
    let out_frames = data.len() / out_channels;
    if out_frames == 0 {
        return;
    }

    // Calculate how many 48 kHz mono samples we need to cover out_frames at out_rate
    let src_frames = (((out_frames as u64 * INPUT_SAMPLE_RATE as u64) + (out_rate as u64 - 1))
        / out_rate as u64)
        .max(1) as usize;
    let mut mono = vec![0.0_f32; src_frames];

    {
        let mut jb = engine.jb.lock().unwrap();
        jb.pop_into(&mut mono);
    }
    process_dsp(engine, &mut mono);

    // Linearly resample mono (48 kHz) to out_rate & duplicate across all output channels (e.g., Stereo)
    let ratio = src_frames as f32 / out_frames as f32;
    for f in 0..out_frames {
        let src_pos = f as f32 * ratio;
        let idx = (src_pos as usize).min(src_frames - 1);
        let next = (idx + 1).min(src_frames - 1);
        let frac = src_pos - idx as f32;
        let sample_f32 = mono[idx] + (mono[next] - mono[idx]) * frac;
        let sample_t = T::from_sample(sample_f32);
        let base = f * out_channels;
        if out_channels >= 2 {
            // pan in [-50..50] -> left/right gain multiplier
            let pan = (engine.stereo_pan.load(Ordering::Relaxed) as f32).clamp(-50.0, 50.0) / 50.0;
            let l_gain = if pan > 0.0 { 1.0 - pan * 0.75 } else { 1.0 };
            let r_gain = if pan < 0.0 { 1.0 + pan * 0.75 } else { 1.0 };
            data[base] = T::from_sample(sample_f32 * l_gain);
            data[base + 1] = T::from_sample(sample_f32 * r_gain);
            for ch in 2..out_channels {
                data[base + ch] = sample_t;
            }
        } else {
            data[base] = sample_t;
        }
    }
}

fn build_output_stream(engine: &Arc<SharedEngine>, device_index: Option<usize>) -> Option<cpal::Stream> {
    let host = cpal::default_host();
    let device = if let Some(idx) = device_index {
        host.output_devices()
            .ok()
            .and_then(|mut devs| devs.nth(idx))
            .or_else(|| host.default_output_device())
    } else {
        host.output_devices()
            .ok()
            .and_then(|mut devs| {
                devs.find(|d| {
                    d.name()
                        .map(|n| {
                            let l = n.to_lowercase();
                            l.contains("cable input") || l.contains("steam streaming")
                        })
                        .unwrap_or(false)
                })
            })
            .or_else(|| host.default_output_device())
    };

    let Some(dev) = device else {
        *engine.audio_status.lock().unwrap() = "No audio output device found".to_string();
        return None;
    };

    let dev_name = dev.name().unwrap_or_else(|_| "Audio Output".to_string());
    let supported = match dev.default_output_config() {
        Ok(cfg) => cfg,
        Err(e) => {
            *engine.audio_status.lock().unwrap() = format!("Config error: {}", e);
            return None;
        }
    };

    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let out_channels = config.channels as usize;
    let out_rate = config.sample_rate.0;

    let eng = Arc::clone(engine);
    let stream_res = match sample_format {
        cpal::SampleFormat::F32 => dev.build_output_stream(
            &config,
            move |data: &mut [f32], _| fill_interleaved_output(&eng, data, out_channels, out_rate),
            |_| {},
            None,
        ),
        cpal::SampleFormat::I16 => dev.build_output_stream(
            &config,
            move |data: &mut [i16], _| fill_interleaved_output(&eng, data, out_channels, out_rate),
            |_| {},
            None,
        ),
        cpal::SampleFormat::U16 => dev.build_output_stream(
            &config,
            move |data: &mut [u16], _| fill_interleaved_output(&eng, data, out_channels, out_rate),
            |_| {},
            None,
        ),
        _ => {
            *engine.audio_status.lock().unwrap() = "Unsupported output sample format".to_string();
            return None;
        }
    };

    match stream_res {
        Ok(stream) => {
            if let Err(e) = stream.play() {
                *engine.audio_status.lock().unwrap() = format!("Play error: {}", e);
                return None;
            }
            *engine.audio_status.lock().unwrap() = format!(
                "OUT: {} ({} Hz, {}ch)",
                dev_name, out_rate, out_channels
            );
            Some(stream)
        }
        Err(e) => {
            *engine.audio_status.lock().unwrap() = format!("Stream error: {}", e);
            None
        }
    }
}

fn spawn_audio_manager(engine: Arc<SharedEngine>, rx: mpsc::Receiver<Option<usize>>) {
    thread::spawn(move || {
        let mut _active_stream = build_output_stream(&engine, None);
        while let Ok(dev_idx) = rx.recv() {
            _active_stream = None;
            _active_stream = build_output_stream(&engine, dev_idx);
        }
    });
}

fn ingest_caliber_packet(engine: &SharedEngine, header: &[u8; HEADER_LEN], payload: &[u8], mode: &str) {
    let magic = u16::from_be_bytes([header[0], header[1]]);
    if magic != MAGIC {
        return;
    }
    let seq = u32::from_be_bytes([header[4], header[5], header[6], header[7]]);
    let tx_us = u32::from_be_bytes([header[8], header[9], header[10], header[11]]);
    let sample_count = payload.len() / 4;
    if sample_count == 0 {
        return;
    }

    let mut samples = Vec::with_capacity(sample_count);
    for i in 0..sample_count {
        let off = i * 4;
        samples.push(f32::from_le_bytes([
            payload[off],
            payload[off + 1],
            payload[off + 2],
            payload[off + 3],
        ]));
    }

    engine.bytes_rx_total.fetch_add(payload.len() as u64, Ordering::Relaxed);
    engine.jb.lock().unwrap().push_samples(Some(seq), Some(tx_us), samples);
    let elapsed_ms = engine.start_instant.elapsed().as_millis() as u64;
    engine.last_packet_epoch_ms.store(elapsed_ms, Ordering::Relaxed);
    *engine.transport_mode.lock().unwrap() = mode.to_string();
}

fn spawn_udp_listener(engine: Arc<SharedEngine>) {
    thread::spawn(move || {
        let Ok(sock) = UdpSocket::bind(("0.0.0.0", PORT)) else {
            return;
        };
        let mut buf = [0u8; 4096];
        loop {
            let Ok((len, addr)) = sock.recv_from(&mut buf) else {
                continue;
            };
            if len < HEADER_LEN {
                continue;
            }
            let payload_len = u16::from_be_bytes([buf[16], buf[17]]) as usize;
            if len < HEADER_LEN + payload_len || payload_len < 4 {
                continue;
            }
            let mut header = [0u8; HEADER_LEN];
            header.copy_from_slice(&buf[0..HEADER_LEN]);
            let mode = if addr.ip().is_loopback() { "USB UDP" } else { "Wi-Fi UDP" };
            ingest_caliber_packet(&engine, &header, &buf[HEADER_LEN..HEADER_LEN + payload_len], mode);
        }
    });
}

fn spawn_tcp_listener(engine: Arc<SharedEngine>) {
    // Dedicated TCP receiver on port 49152 so USB ADB (`adb reverse tcp:49152`) and Wi-Fi TCP work reliably
    thread::spawn(move || {
        let Ok(listener) = TcpListener::bind(("0.0.0.0", PORT)) else {
            return;
        };
        for stream in listener.incoming().flatten() {
            let _ = stream.set_nodelay(true);
            let is_loopback = stream
                .peer_addr()
                .map(|a| a.ip().is_loopback())
                .unwrap_or(false);
            let mode = if is_loopback { "USB ADB (TCP)" } else { "Wi-Fi TCP" };
            let eng = Arc::clone(&engine);
            thread::spawn(move || {
                let mut reader = stream;
                let mut header = [0u8; HEADER_LEN];
                let mut payload = vec![0u8; 4096];
                loop {
                    if reader.read_exact(&mut header).is_err() {
                        break;
                    }
                    let magic = u16::from_be_bytes([header[0], header[1]]);
                    if magic != MAGIC {
                        break;
                    }
                    let payload_len = u16::from_be_bytes([header[16], header[17]]) as usize;
                    if payload_len == 0 || payload_len > payload.len() {
                        break;
                    }
                    if reader.read_exact(&mut payload[..payload_len]).is_err() {
                        break;
                    }
                    ingest_caliber_packet(&eng, &header, &payload[..payload_len], mode);
                }
            });
        }
    });
}

fn spawn_usb_watcher(engine: Arc<SharedEngine>) {
    thread::spawn(move || loop {
        let rev = Command::new("adb")
            .args([
                "reverse",
                &format!("tcp:{}", PORT),
                &format!("tcp:{}", PORT),
            ])
            .output();

        let status = match rev {
            Ok(out) if out.status.success() => format!("USB Ready (ADB TCP :{})", PORT),
            Ok(_) => "No USB phone detected (Wi-Fi ready)".to_string(),
            Err(_) => "Wi-Fi Ready (Install ADB for USB)".to_string(),
        };
        *engine.usb_status.lock().unwrap() = status;
        thread::sleep(Duration::from_secs(3));
    });
}


fn spawn_auto_discovery_beacon(engine: Arc<SharedEngine>) {
    thread::spawn(move || {
        let Ok(sock) = UdpSocket::bind(("0.0.0.0", 0)) else {
            return;
        };
        let _ = sock.set_broadcast(true);
        let host_name = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "Caliber-PC".to_string());

        loop {
            let ip = engine.lan_ip.lock().unwrap().clone();
            let pin = engine.pin_code.clone();
            let msg = format!("CALIBER_BEACON|v3.5|{}|{}|{}|{}", host_name, ip, PORT, pin);
            let bytes = msg.as_bytes();

            // Broadcast to 255.255.255.255 and subnet broadcast (.255)
            let _ = sock.send_to(bytes, ("255.255.255.255", 49155));
            if let Some((prefix, _)) = ip.rsplit_once('.') {
                let subnet_bcast = format!("{}.255:49155", prefix);
                let _ = sock.send_to(bytes, &subnet_bcast);
            }
            thread::sleep(Duration::from_millis(800));
        }
    });
}

fn start_mdns(lan_ip: &str, pin: &str) -> Option<ServiceDaemon> {
    let mdns = ServiceDaemon::new().ok()?;
    let mut props = HashMap::new();
    props.insert("pin".to_string(), pin.to_string());
    props.insert("rate".to_string(), "48000".to_string());
    let info = ServiceInfo::new(
        "_caliber-mic._udp.local.",
        "CaliberStudioMicPro",
        "caliber-host.local.",
        lan_ip,
        PORT,
        props,
    )
    .ok()?;
    let _ = mdns.register(info);
    Some(mdns)
}

#[tauri::command]
fn get_telemetry(state: State<'_, Arc<SharedEngine>>) -> TelemetrySnapshot {
    let dsp = state.dsp.lock().unwrap();
    let jb = state.jb.lock().unwrap();
    let total = jb.packets_rx + jb.packets_lost;
    let loss_pct = if total > 0 {
        (jb.packets_lost as f64 * 100.0) / total as f64
    } else {
        0.0
    };
    let now_ms = state.start_instant.elapsed().as_millis() as u64;
    let last_ms = state.last_packet_epoch_ms.load(Ordering::Relaxed);
    let connected = last_ms > 0 && now_ms.saturating_sub(last_ms) < 1500;

    TelemetrySnapshot {
        peak: dsp.peak,
        rms_db: dsp.rms_db,
        waveform: dsp.waveform.iter().copied().collect(),
        target_ms: jb.target_ms,
        jitter_ms: jb.jitter_ms,
        loss_pct,
        packets_rx: jb.packets_rx,
        connected,
        transport_mode: state.transport_mode.lock().unwrap().clone(),
        usb_status: state.usb_status.lock().unwrap().clone(),
        hotspot_status: state.hotspot_status.lock().unwrap().clone(),
        audio_status: state.audio_status.lock().unwrap().clone(),
        lan_ip: state.lan_ip.lock().unwrap().clone(),
        udp_port: PORT,
        pin_code: state.pin_code.clone(),
        muted: state.muted.load(Ordering::Relaxed),
        preset: state.preset.lock().unwrap().clone(),
        gain_db: state.gain_db.load(Ordering::Relaxed),
        gate_db: state.gate_db.load(Ordering::Relaxed),
        eq_low: state.eq_low.load(Ordering::Relaxed),
        eq_mid: state.eq_mid.load(Ordering::Relaxed),
        eq_high: state.eq_high.load(Ordering::Relaxed),
        denoise: state.denoise.load(Ordering::Relaxed),
        auto_level: state.auto_level.load(Ordering::Relaxed),
        compressor: state.compressor.load(Ordering::Relaxed),
        de_esser: state.de_esser.load(Ordering::Relaxed),
        room_echo: state.room_echo.load(Ordering::Relaxed),
        de_reverb: state.de_reverb.load(Ordering::Relaxed),
        vad_mode: state.vad_mode.load(Ordering::Relaxed),
        monitor_mode: state.monitor_mode.load(Ordering::Relaxed),
        bitrate_kbps: {
            let secs = state.start_instant.elapsed().as_secs_f64().max(0.1);
            let bytes = state.bytes_rx_total.load(Ordering::Relaxed) as f64;
            (bytes * 8.0) / 1000.0 / secs
        },
        voice_active: dsp.voice_active,
        stereo_pan: state.stereo_pan.load(Ordering::Relaxed),
        test_tone: state.test_tone.load(Ordering::Relaxed),
        recording: state.recording.load(Ordering::Relaxed),
        last_recording_path: state.last_recording_path.lock().unwrap().clone(),
    }
}


fn collect_ipv4_candidates() -> Vec<String> {
    let mut preferred = Vec::new();
    let mut secondary = Vec::new();

    if let Ok(ifaces) = list_afinet_netifas() {
        for (name, ip) in ifaces {
            if let std::net::IpAddr::V4(v4) = ip {
                if v4.is_loopback() || v4.is_link_local() {
                    continue;
                }
                let s = v4.to_string();
                let lower = name.to_lowercase();
                let is_virtual = lower.contains("vethernet")
                    || lower.contains("wsl")
                    || lower.contains("docker")
                    || lower.contains("vmware")
                    || lower.contains("virtualbox")
                    || lower.contains("tailscale")
                    || lower.contains("zerotier")
                    || s.starts_with("192.168.56.");

                if !is_virtual
                    && (s.starts_with("192.168.137.")
                        || s.starts_with("172.20.10.")
                        || s.starts_with("192.168.")
                        || s.starts_with("10."))
                {
                    if s.starts_with("192.168.137.") || s.starts_with("172.20.10.") {
                        if !preferred.contains(&s) {
                            preferred.insert(0, s);
                        }
                    } else if !preferred.contains(&s) {
                        preferred.push(s);
                    }
                } else if !secondary.contains(&s) {
                    secondary.push(s);
                }
            }
        }
    }

    preferred.extend(secondary);
    if preferred.is_empty() {
        if let Ok(ip) = local_ip() {
            preferred.push(ip.to_string());
        } else {
            preferred.push("127.0.0.1".to_string());
        }
    }
    preferred
}


#[tauri::command]
fn refresh_network_ip(state: State<'_, Arc<SharedEngine>>) -> String {
    let candidates = collect_ipv4_candidates();
    let chosen = candidates.into_iter().next().unwrap_or_else(|| "127.0.0.1".to_string());
    *state.lan_ip.lock().unwrap() = chosen.clone();
    chosen
}

#[tauri::command]
fn toggle_windows_hotspot(state: State<'_, Arc<SharedEngine>>, enable: bool) -> String {
    #[cfg(target_os = "windows")]
    {
        let action_call = if enable {
            "StartAsync()"
        } else {
            "StopAsync()"
        };
        let ps_script = format!(
            r#"$connProfile = [Windows.Networking.Connectivity.NetworkInformation, Windows.Networking.Connectivity, ContentType = WindowsRuntime]::GetInternetConnectionProfile(); if ($null -eq $connProfile) {{ 'No active internet adapter for hotspot'; exit 0 }}; $tethering = [Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager, Windows.Networking.NetworkOperators, ContentType = WindowsRuntime]::CreateFromConnectionProfile($connProfile); $op = $tethering.{0}; $awaiter = $op.GetAwaiter(); while (-not $awaiter.IsCompleted) {{ Start-Sleep -Milliseconds 100 }}; $res = $awaiter.GetResult(); $cfg = $tethering.GetCurrentAccessPointConfiguration(); 'Hotspot ' + $res.Status + ' • SSID: ' + $cfg.Ssid + ' • Pass: ' + $cfg.Passphrase"#,
            action_call
        );

        let out = Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_script])
            .output();

        // Refresh detected IP after tethering state changes (e.g., 192.168.137.1)
        std::thread::sleep(std::time::Duration::from_millis(600));
        let candidates = collect_ipv4_candidates();
        if let Some(best_ip) = candidates.first() {
            *state.lan_ip.lock().unwrap() = best_ip.clone();
        }

        let msg = match out {
            Ok(o) if o.status.success() => {
                let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if s.is_empty() {
                    if enable { "Windows Hotspot started".to_string() } else { "Windows Hotspot stopped".to_string() }
                } else {
                    s
                }
            }
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                format!("Hotspot notice: {} (Toggle via Windows Quick Settings)", if err.is_empty() { "Check Wi-Fi/Hotspot" } else { &err })
            }
            Err(e) => format!("Hotspot command error: {}", e),
        };
        *state.hotspot_status.lock().unwrap() = msg.clone();
        msg
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = state;
        let _ = enable;
        "Hotspot control is available on Windows".to_string()
    }
}

#[tauri::command]
fn list_lan_ips() -> Vec<String> {
    collect_ipv4_candidates()
}

#[tauri::command]
fn set_lan_ip(state: State<'_, Arc<SharedEngine>>, ip: String) {
    *state.lan_ip.lock().unwrap() = ip;
}

#[tauri::command]
fn open_firewall_ports() -> String {
    #[cfg(target_os = "windows")]
    {
        let script = format!(
            r#"Start-Process netsh -Verb RunAs -ArgumentList 'advfirewall firewall add rule name="Caliber Studio Mic Pro UDP" dir=in action=allow protocol=UDP localport={0}'; Start-Process netsh -Verb RunAs -ArgumentList 'advfirewall firewall add rule name="Caliber Studio Mic Pro TCP" dir=in action=allow protocol=TCP localport={0}'"#,
            PORT
        );
        match Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
            .spawn()
        {
            Ok(_) => "Firewall prompt opened — click Yes to allow port 49152".to_string(),
            Err(e) => format!("Could not launch firewall rule: {}", e),
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        "Firewall rule helper is Windows-only".to_string()
    }
}

#[tauri::command]
fn open_vbcable_page() {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("cmd")
            .args(["/C", "start", "", "https://vb-audio.com/Cable/"])
            .spawn();
    }
}

#[tauri::command]
fn list_output_devices() -> Vec<OutputDevice> {
    let host = cpal::default_host();
    let Ok(devs) = host.output_devices() else {
        return Vec::new();
    };
    devs.enumerate()
        .filter_map(|(idx, d)| {
            let name = d.name().ok()?;
            let lower = name.to_lowercase();
            let is_virtual = lower.contains("cable input")
                || lower.contains("steam streaming")
                || lower.contains("blackhole")
                || lower.contains("virtual");
            Some(OutputDevice {
                index: idx,
                name,
                is_virtual,
            })
        })
        .collect()
}

#[tauri::command]
fn select_output_device(state: State<'_, Arc<SharedEngine>>, index: usize) {
    if let Ok(tx) = state.audio_cmd_tx.lock() {
        let _ = tx.send(Some(index));
    }
}

#[tauri::command]
fn toggle_mute(state: State<'_, Arc<SharedEngine>>) -> bool {
    let next = !state.muted.load(Ordering::Relaxed);
    state.muted.store(next, Ordering::Relaxed);
    next
}

#[tauri::command]
fn toggle_denoise(state: State<'_, Arc<SharedEngine>>) -> bool {
    let next = !state.denoise.load(Ordering::Relaxed);
    state.denoise.store(next, Ordering::Relaxed);
    next
}

#[tauri::command]
fn toggle_auto_level(state: State<'_, Arc<SharedEngine>>) -> bool {
    let next = !state.auto_level.load(Ordering::Relaxed);
    state.auto_level.store(next, Ordering::Relaxed);
    next
}


#[tauri::command]
fn toggle_de_esser(state: State<'_, Arc<SharedEngine>>) -> bool {
    let next = !state.de_esser.load(Ordering::Relaxed);
    state.de_esser.store(next, Ordering::Relaxed);
    next
}


#[tauri::command]
fn toggle_de_reverb(state: State<'_, Arc<SharedEngine>>) -> bool {
    let next = !state.de_reverb.load(Ordering::Relaxed);
    state.de_reverb.store(next, Ordering::Relaxed);
    next
}

#[tauri::command]
fn toggle_vad_mode(state: State<'_, Arc<SharedEngine>>) -> bool {
    let next = !state.vad_mode.load(Ordering::Relaxed);
    state.vad_mode.store(next, Ordering::Relaxed);
    next
}

#[tauri::command]
fn toggle_monitor_mode(state: State<'_, Arc<SharedEngine>>) -> bool {
    let next = !state.monitor_mode.load(Ordering::Relaxed);
    state.monitor_mode.store(next, Ordering::Relaxed);
    next
}

#[tauri::command]
fn toggle_room_echo(state: State<'_, Arc<SharedEngine>>) -> bool {
    let next = !state.room_echo.load(Ordering::Relaxed);
    state.room_echo.store(next, Ordering::Relaxed);
    next
}

#[tauri::command]
fn set_stereo_pan(state: State<'_, Arc<SharedEngine>>, pan: i32) {
    state.stereo_pan.store(pan.clamp(-50, 50), Ordering::Relaxed);
}

#[tauri::command]
fn toggle_compressor(state: State<'_, Arc<SharedEngine>>) -> bool {
    let next = !state.compressor.load(Ordering::Relaxed);
    state.compressor.store(next, Ordering::Relaxed);
    next
}

#[tauri::command]
fn toggle_test_tone(state: State<'_, Arc<SharedEngine>>) -> bool {
    let next = !state.test_tone.load(Ordering::Relaxed);
    state.test_tone.store(next, Ordering::Relaxed);
    next
}

#[tauri::command]
fn toggle_recording(state: State<'_, Arc<SharedEngine>>) -> bool {
    let currently_rec = state.recording.load(Ordering::Relaxed);
    if currently_rec {
        state.recording.store(false, Ordering::Relaxed);
        if let Ok(mut guard) = state.recorder.lock() {
            if let Some(rec) = guard.take() {
                let saved = rec.finish();
                *state.last_recording_path.lock().unwrap() = saved;
            }
        }
        false
    } else {
        if let Some(rec) = WavRecorder::start_new(INPUT_SAMPLE_RATE) {
            *state.recorder.lock().unwrap() = Some(rec);
            state.recording.store(true, Ordering::Relaxed);
            true
        } else {
            false
        }
    }
}

#[tauri::command]
fn set_preset(state: State<'_, Arc<SharedEngine>>, preset: String) {
    *state.preset.lock().unwrap() = preset;
}

#[tauri::command]
fn set_gain(state: State<'_, Arc<SharedEngine>>, db: i32) {
    state.gain_db.store(db.clamp(-12, 24), Ordering::Relaxed);
}

#[tauri::command]
fn set_gate(state: State<'_, Arc<SharedEngine>>, db: i32) {
    state.gate_db.store(db.clamp(-75, -15), Ordering::Relaxed);
}

#[tauri::command]
fn set_eq_low(state: State<'_, Arc<SharedEngine>>, db: i32) {
    state.eq_low.store(db.clamp(-12, 12), Ordering::Relaxed);
}

#[tauri::command]
fn set_eq_mid(state: State<'_, Arc<SharedEngine>>, db: i32) {
    state.eq_mid.store(db.clamp(-12, 12), Ordering::Relaxed);
}

#[tauri::command]
fn set_eq_high(state: State<'_, Arc<SharedEngine>>, db: i32) {
    state.eq_high.store(db.clamp(-12, 12), Ordering::Relaxed);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let ip = collect_ipv4_candidates()
        .into_iter()
        .next()
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let pin = format!("{:06}", rand::rng().random_range(100_000..=999_999));
    let (audio_tx, audio_rx) = mpsc::channel::<Option<usize>>();

    let engine = Arc::new(SharedEngine {
        jb: Mutex::new(JitterBuffer::new()),
        dsp: Mutex::new(DspState::new()),
        recorder: Mutex::new(None),
        muted: AtomicBool::new(false),
        denoise: AtomicBool::new(true),
        auto_level: AtomicBool::new(true),
        compressor: AtomicBool::new(true),
        de_esser: AtomicBool::new(true),
        room_echo: AtomicBool::new(false),
        de_reverb: AtomicBool::new(true),
        vad_mode: AtomicBool::new(true),
        monitor_mode: AtomicBool::new(true),
        bytes_rx_total: AtomicU64::new(0),
        stereo_pan: AtomicI32::new(0),
        test_tone: AtomicBool::new(false),
        recording: AtomicBool::new(false),
        gain_db: AtomicI32::new(0),
        gate_db: AtomicI32::new(-52),
        eq_low: AtomicI32::new(0),
        eq_mid: AtomicI32::new(0),
        eq_high: AtomicI32::new(0),
        preset: Mutex::new("Broadcast Voice".to_string()),
        usb_status: Mutex::new("Initializing USB watcher...".to_string()),
        hotspot_status: Mutex::new("Direct Hotspot / LAN Ready".to_string()),
        audio_status: Mutex::new("Starting audio output...".to_string()),
        transport_mode: Mutex::new("Idle".to_string()),
        last_recording_path: Mutex::new(String::new()),
        last_packet_epoch_ms: AtomicU64::new(0),
        start_instant: Instant::now(),
        lan_ip: Mutex::new(ip.clone()),
        pin_code: pin.clone(),
        audio_cmd_tx: Mutex::new(audio_tx),
    });

    let _mdns = start_mdns(&ip, &pin);
    spawn_auto_discovery_beacon(Arc::clone(&engine));
    spawn_audio_manager(Arc::clone(&engine), audio_rx);
    spawn_udp_listener(Arc::clone(&engine));
    spawn_tcp_listener(Arc::clone(&engine));
    spawn_usb_watcher(Arc::clone(&engine));

    tauri::Builder::default()
        .manage(engine)
        .invoke_handler(tauri::generate_handler![
            get_telemetry,
            list_lan_ips,
            set_lan_ip,
            refresh_network_ip,
            toggle_windows_hotspot,
            open_firewall_ports,
            open_vbcable_page,
            list_output_devices,
            select_output_device,
            toggle_mute,
            toggle_denoise,
            toggle_auto_level,
            toggle_compressor,
            toggle_de_esser,
            toggle_room_echo,
            toggle_de_reverb,
            toggle_vad_mode,
            toggle_monitor_mode,
            set_stereo_pan,
            toggle_test_tone,
            toggle_recording,
            set_preset,
            set_gain,
            set_gate,
            set_eq_low,
            set_eq_mid,
            set_eq_high,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Caliber Studio Mic Pro");
}
