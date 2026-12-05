import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { QRCodeSVG } from "qrcode.react";
import {
  Mic,
  MicOff,
  Wifi,
  Usb,
  Sliders,
  Radio,
  ShieldCheck,
  Sparkles,
  CheckCircle2,
  AlertTriangle,
  Volume2,
  CircleDot,
  Square,
  Info,
  Activity,
  Cpu,
  Award,
  MapPin,
  ExternalLink,
  Zap,
} from "lucide-react";

interface TelemetrySnapshot {
  peak: number;
  rms_db: number;
  waveform: number[];
  target_ms: number;
  jitter_ms: number;
  loss_pct: number;
  packets_rx: number;
  connected: boolean;
  transport_mode: string;
  usb_status: string;
  hotspot_status: string;
  audio_status: string;
  lan_ip: string;
  udp_port: number;
  pin_code: string;
  muted: boolean;
  preset: string;
  gain_db: number;
  gate_db: number;
  eq_low: number;
  eq_mid: number;
  eq_high: number;
  denoise: boolean;
  auto_level: boolean;
  compressor: boolean;
  test_tone: boolean;
  recording: boolean;
  last_recording_path: string;
}

interface OutputDevice {
  index: number;
  name: string;
  is_virtual: boolean;
}

type NavTab = "console" | "dsp" | "connect" | "about";

const PRESETS = ["Broadcast Voice", "Podcast Warmth", "Crisp Clarity", "Flat"];

export default function App() {
  const [activeTab, setActiveTab] = useState<NavTab>("console");
  const [telemetry, setTelemetry] = useState<TelemetrySnapshot>({
    peak: 0,
    rms_db: -60,
    waveform: new Array(56).fill(0),
    target_ms: 10,
    jitter_ms: 0,
    loss_pct: 0,
    packets_rx: 0,
    connected: false,
    transport_mode: "Idle",
    usb_status: "Scanning USB...",
  hotspot_status: "Direct Hotspot / LAN Ready",
    audio_status: "Initializing audio output...",
    lan_ip: "127.0.0.1",
    udp_port: 49152,
    pin_code: "000000",
    muted: false,
    preset: "Broadcast Voice",
    gain_db: 0,
    gate_db: -52,
    eq_low: 0,
    eq_mid: 0,
    eq_high: 0,
    denoise: true,
    auto_level: true,
    compressor: true,
    de_esser: true,
    room_echo: false,
    de_reverb: true,
    vad_mode: true,
    monitor_mode: true,
    bitrate_kbps: 0,
    voice_active: false,
    stereo_pan: 0,
    test_tone: false,
    recording: false,
    last_recording_path: "",
  });

  const [devices, setDevices] = useState<OutputDevice[]>([]);
  const [selectedDevice, setSelectedDevice] = useState<number>(0);
  const [lanIps, setLanIps] = useState<string[]>([]);
  const [fwMsg, setFwMsg] = useState<string>("");
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    invoke<string[]>("list_lan_ips").then((ips) => setLanIps(ips));
    invoke<OutputDevice[]>("list_output_devices").then((list) => {
      setDevices(list);
      const virt = list.find((d) => d.is_virtual);
      if (virt) {
        setSelectedDevice(virt.index);
        invoke("select_output_device", { index: virt.index });
      } else if (list.length > 0) {
        setSelectedDevice(list[0].index);
      }
    });

    const timer = setInterval(async () => {
      try {
        const snap = await invoke<TelemetrySnapshot>("get_telemetry");
        setTelemetry(snap);
      } catch {
        // Ignore transient poll errors
      }
    }, 35);

    return () => clearInterval(timer);
  }, []);

  useEffect(() => {
    if (activeTab !== "console") return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const w = canvas.width;
    const h = canvas.height;
    ctx.clearRect(0, 0, w, h);

    // Subtle studio grid
    ctx.strokeStyle = "#161D26";
    ctx.lineWidth = 1;
    for (let y = h * 0.25; y < h; y += h * 0.25) {
      ctx.beginPath();
      ctx.moveTo(0, y);
      ctx.lineTo(w, y);
      ctx.stroke();
    }

    const bars = telemetry.waveform;
    const step = w / bars.length;
    bars.forEach((amp, i) => {
      const clamped = Math.min(1, Math.max(0.03, amp));
      const barH = clamped * (h * 0.88);
      const x = i * step + step * 0.18;
      const barW = Math.max(2, step * 0.64);
      ctx.fillStyle = telemetry.muted
        ? "#EF4444"
        : clamped > 0.88
        ? "#EF4444"
        : clamped > 0.68
        ? "#F59E0B"
        : "#10B981";
      ctx.beginPath();
      ctx.roundRect(x, (h - barH) / 2, barW, barH, 2);
      ctx.fill();
    });
  }, [telemetry.waveform, telemetry.muted, activeTab]);

  const qrPayload = JSON.stringify({
    app: "caliber",
    ip: telemetry.lan_ip,
    port: telemetry.udp_port,
    pin: telemetry.pin_code,
  });

  const hasVirtualCable = devices.some((d) => d.is_virtual);

  return (
    <div className="h-screen w-screen bg-[#0A0D10] flex flex-col overflow-hidden">
      {/* Top Studio Header */}
      <header className="bg-[#11161C] border-b border-[#1F2833] px-5 py-3 flex items-center justify-between shrink-0">
        <div className="flex items-center gap-3">
          <div className="w-9 h-9 rounded-lg bg-[#0A0D10] border border-[#D8B978]/50 flex items-center justify-center shadow-inner">
            <Radio className="w-5 h-5 text-[#D8B978]" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h1 className="text-sm font-bold tracking-wider text-white">
                CALIBER STUDIO MIC PRO
              </h1>
              <span className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-[#D8B978]/15 text-[#D8B978] border border-[#D8B978]/30">
                v4.0
              </span>
            </div>
            <p className="text-[11px] font-mono text-gray-400">
              {telemetry.audio_status}
            </p>
          </div>
        </div>

        {/* Navigation Tabs */}
        <nav className="flex items-center gap-1 bg-[#0A0D10] p-1 rounded-xl border border-[#1F2833]">
          {[
            { id: "console", label: "Console", icon: Activity },
            { id: "dsp", label: "DSP Rack", icon: Sliders },
            { id: "connect", label: "Connect", icon: Wifi },
            { id: "about", label: "About", icon: Info },
          ].map((tab) => {
            const Icon = tab.icon;
            const active = activeTab === tab.id;
            return (
              <button
                key={tab.id}
                onClick={() => setActiveTab(tab.id as NavTab)}
                className={`px-3 py-1.5 rounded-lg text-xs font-medium flex items-center gap-1.5 transition ${
                  active
                    ? "bg-[#11161C] text-[#D8B978] border border-[#D8B978]/40 shadow"
                    : "text-gray-400 hover:text-white border border-transparent"
                }`}
              >
                <Icon className="w-3.5 h-3.5" />
                {tab.label}
              </button>
            );
          })}
        </nav>

        {/* Live Connection Pill */}
        <div className="flex items-center gap-2">
          <span
            className={`px-2.5 py-1 rounded-full text-[11px] font-mono flex items-center gap-1.5 border ${
              telemetry.connected
                ? "bg-[#10B981]/10 text-[#10B981] border-[#10B981]/30"
                : "bg-[#D8B978]/10 text-[#D8B978] border-[#D8B978]/30"
            }`}
          >
            <span
              className={`w-2 h-2 rounded-full ${
                telemetry.connected ? "bg-[#10B981] animate-pulse" : "bg-[#D8B978]"
              }`}
            />
            {telemetry.connected ? `LIVE • ${telemetry.transport_mode}` : "WAITING"}
          </span>
        </div>
      </header>

      {/* Main Content Area */}
      <main className="flex-1 p-4 overflow-y-auto min-h-0">
        {activeTab === "console" && (
          <div className="grid grid-cols-12 gap-4 h-full">
            {/* Left: Main Meter & Output Routing */}
            <div className="col-span-8 flex flex-col gap-3">
              {/* Output Device Card */}
              <div className="bg-[#11161C] border border-[#1F2833] rounded-xl p-3.5">
                <div className="flex items-center justify-between mb-2">
                  <span className="text-[11px] font-mono text-gray-400 uppercase">
                    Output / Virtual Microphone Endpoint
                  </span>
                  {hasVirtualCable ? (
                    <span className="text-[11px] font-mono text-[#10B981] flex items-center gap-1">
                      <CheckCircle2 className="w-3.5 h-3.5" /> Virtual Cable Detected
                    </span>
                  ) : (
                    <button
                      onClick={() => invoke("open_vbcable_page")}
                      className="text-[11px] font-mono text-[#F59E0B] hover:text-[#D8B978] flex items-center gap-1 underline"
                    >
                      <AlertTriangle className="w-3.5 h-3.5" /> Install VB-CABLE for Wireless Mic Input
                    </button>
                  )}
                </div>
                <div className="flex gap-2">
                  <select
                    value={selectedDevice}
                    onChange={(e) => {
                      const idx = Number(e.target.value);
                      setSelectedDevice(idx);
                      invoke("select_output_device", { index: idx });
                    }}
                    className="flex-1 bg-[#0A0D10] border border-[#1F2833] rounded-lg px-3 py-2 text-xs text-white focus:outline-none focus:border-[#D8B978]"
                  >
                    {devices.map((d) => (
                      <option key={d.index} value={d.index}>
                        {d.name} {d.is_virtual ? "★ (Virtual Mic)" : ""}
                      </option>
                    ))}
                  </select>
                  <button
                    onClick={() => invoke("toggle_test_tone")}
                    className={`px-3 py-2 rounded-lg text-xs font-mono flex items-center gap-1.5 border transition ${
                      telemetry.test_tone
                        ? "bg-[#D8B978] text-[#0A0D10] border-[#D8B978] font-bold"
                        : "bg-[#0A0D10] text-gray-300 border-[#1F2833] hover:border-[#D8B978]/50"
                    }`}
                  >
                    <Volume2 className="w-3.5 h-3.5" />
                    {telemetry.test_tone ? "STOP TONE" : "TEST AUDIO"}
                  </button>
                </div>
              </div>

              {/* Oscilloscope + Live VU */}
              <div className="bg-[#11161C] border border-[#1F2833] rounded-xl p-4 flex-1 flex flex-col justify-between gap-3">
                <div className="flex items-center justify-between">
                  <span className="text-[11px] font-mono text-gray-400">
                    48 kHz REAL-TIME STUDIO WAVEFORM (-0.3 dBFS CEILING)
                  </span>
                  <div className="flex items-center gap-3 text-[11px] font-mono">
                    <span className="text-gray-400">
                      RMS: <strong className="text-white">{telemetry.rms_db.toFixed(1)} dB</strong>
                    </span>
                    <span className="text-[#D8B978]">
                      PEAK: {(telemetry.peak * 100).toFixed(0)}%
                    </span>
                  </div>
                </div>

                <canvas
                  ref={canvasRef}
                  width={540}
                  height={120}
                  className="w-full h-[120px] bg-[#0A0D10] rounded-lg border border-[#1F2833]"
                />

                {/* Primary Broadcast Action Bar */}
                <div className="grid grid-cols-3 gap-2.5">
                  <button
                    onClick={() => invoke("toggle_mute")}
                    className={`py-3 px-3 rounded-xl font-bold text-xs flex items-center justify-center gap-2 transition ${
                      telemetry.muted
                        ? "bg-[#EF4444] text-white"
                        : "bg-[#10B981] text-[#06100B] hover:bg-[#0ea572]"
                    }`}
                  >
                    {telemetry.muted ? (
                      <>
                        <MicOff className="w-4 h-4" /> MUTED
                      </>
                    ) : (
                      <>
                        <Mic className="w-4 h-4" /> ON AIR
                      </>
                    )}
                  </button>

                  <button
                    onClick={() => invoke("toggle_recording")}
                    className={`py-3 px-3 rounded-xl font-bold text-xs flex items-center justify-center gap-2 border transition ${
                      telemetry.recording
                        ? "bg-[#EF4444]/20 text-[#EF4444] border-[#EF4444] animate-pulse"
                        : "bg-[#0A0D10] text-gray-200 border-[#1F2833] hover:border-[#D8B978]/50"
                    }`}
                  >
                    {telemetry.recording ? (
                      <>
                        <Square className="w-3.5 h-3.5 fill-current" /> STOP REC
                      </>
                    ) : (
                      <>
                        <CircleDot className="w-4 h-4 text-[#EF4444]" /> REC WAV
                      </>
                    )}
                  </button>

                  <button
                    onClick={() => invoke("toggle_auto_level")}
                    className={`py-3 px-3 rounded-xl font-semibold text-xs flex items-center justify-center gap-2 border transition ${
                      telemetry.auto_level
                        ? "bg-[#D8B978]/15 text-[#D8B978] border-[#D8B978]/50"
                        : "bg-[#0A0D10] text-gray-400 border-[#1F2833]"
                    }`}
                  >
                    <Zap className="w-4 h-4" />
                    {telemetry.auto_level ? "AUTO-LEVEL: ON" : "AUTO-LEVEL: OFF"}
                  </button>
                </div>

                {telemetry.last_recording_path && (
                  <p className="text-[10px] font-mono text-[#10B981] truncate">
                    Saved WAV: {telemetry.last_recording_path}
                  </p>
                )}
              </div>
            </div>

            {/* Right: Quick QR + Live Diagnostics */}
            <div className="col-span-4 bg-[#11161C] border border-[#1F2833] rounded-xl p-4 flex flex-col justify-between">
              <div className="flex items-center justify-between">
                <span className="text-[11px] font-mono text-gray-400">QUICK PAIR QR</span>
                <span className="text-[10px] font-mono text-[#D8B978]">PIN {telemetry.pin_code}</span>
              </div>

              <div className="flex flex-col items-center my-2">
                <div className="p-3 bg-white rounded-xl shadow-lg">
                  <QRCodeSVG value={qrPayload} size={150} bgColor="#FFFFFF" fgColor="#0A0D10" />
                </div>
                <p className="text-[11px] font-mono text-gray-300 mt-2.5 text-center">
                  Scan in Caliber Android App
                </p>
                <div className="mt-1 px-2.5 py-1 rounded bg-[#0A0D10] border border-[#1F2833] text-[11px] font-mono text-[#D8B978]">
                  {telemetry.lan_ip}:{telemetry.udp_port}
                </div>
              </div>

              <div className="space-y-2">
                <div className="bg-[#0A0D10] border border-[#1F2833] rounded-lg p-2.5 flex items-center justify-between text-[11px] font-mono">
                  <span className="text-gray-400">PACKETS RX</span>
                  <span className={telemetry.packets_rx > 0 ? "text-[#10B981]" : "text-gray-400"}>
                    {telemetry.packets_rx.toLocaleString()}
                  </span>
                </div>
                <button
                  onClick={async () => {
                    const res = await invoke<string>("open_firewall_ports");
                    setFwMsg(res);
                  }}
                  className="w-full py-2 px-3 rounded-lg bg-[#D8B978]/15 hover:bg-[#D8B978]/25 border border-[#D8B978]/50 text-[#D8B978] text-[11px] font-mono font-bold transition"
                >
                  ALLOW WINDOWS FIREWALL (:49152)
                </button>
                {fwMsg && (
                  <p className="text-[10px] font-mono text-[#10B981] text-center">{fwMsg}</p>
                )}
                <div className="bg-[#0A0D10] border border-[#1F2833] rounded-lg p-2.5 flex items-center gap-2">
                  <Usb className="w-4 h-4 text-[#10B981] shrink-0" />
                  <span className="text-[10px] font-mono text-gray-300 truncate">
                    {telemetry.usb_status}
                  </span>
                </div>
              </div>
            </div>
          </div>
        )}

        {activeTab === "dsp" && (
          <div className="grid grid-cols-12 gap-4 h-full">
            <div className="col-span-7 bg-[#11161C] border border-[#1F2833] rounded-xl p-4 flex flex-col justify-between gap-4">
              <div>
                <h2 className="text-xs font-mono text-[#D8B978] uppercase mb-3 flex items-center gap-2">
                  <Sliders className="w-4 h-4" /> Studio Vocal Chain & 3-Band EQ
                </h2>
                <div className="grid grid-cols-4 gap-2 mb-4">
                  {PRESETS.map((p) => (
                    <button
                      key={p}
                      onClick={() => invoke("set_preset", { preset: p })}
                      className={`py-2 px-2 rounded-lg text-[11px] font-mono transition ${
                        telemetry.preset === p
                          ? "bg-[#D8B978] text-[#0A0D10] font-bold"
                          : "bg-[#0A0D10] text-gray-400 border border-[#1F2833] hover:text-white"
                      }`}
                    >
                      {p}
                    </button>
                  ))}
                </div>

                {/* 3-Band EQ Sliders */}
                <div className="space-y-3 bg-[#0A0D10] border border-[#1F2833] rounded-xl p-3.5">
                  {[
                    { label: "LOW WARMTH (120 Hz)", val: telemetry.eq_low, cmd: "set_eq_low" },
                    { label: "MID PRESENCE (2.5 kHz)", val: telemetry.eq_mid, cmd: "set_eq_mid" },
                    { label: "HIGH AIR (8 kHz)", val: telemetry.eq_high, cmd: "set_eq_high" },
                  ].map((band) => (
                    <div key={band.label}>
                      <div className="flex justify-between text-[11px] font-mono mb-1">
                        <span className="text-gray-400">{band.label}</span>
                        <span className="text-[#D8B978]">
                          {band.val >= 0 ? `+${band.val}` : band.val} dB
                        </span>
                      </div>
                      <input
                        type="range"
                        min={-12}
                        max={12}
                        step={1}
                        value={band.val}
                        onChange={(e) => invoke(band.cmd, { db: Number(e.target.value) })}
                        className="w-full"
                      />
                    </div>
                  ))}
                </div>
              </div>

              {/* Gain & Noise Gate */}
              <div className="grid grid-cols-2 gap-4">
                <div>
                  <div className="flex justify-between text-[11px] font-mono mb-1">
                    <span className="text-gray-400">INPUT GAIN TRIM</span>
                    <span className="text-[#D8B978]">
                      {telemetry.gain_db >= 0 ? `+${telemetry.gain_db}` : telemetry.gain_db} dB
                    </span>
                  </div>
                  <input
                    type="range"
                    min={-12}
                    max={24}
                    step={1}
                    value={telemetry.gain_db}
                    onChange={(e) => invoke("set_gain", { db: Number(e.target.value) })}
                    className="w-full"
                  />
                </div>

                <div>
                  <div className="flex justify-between text-[11px] font-mono mb-1">
                    <span className="text-gray-400">NOISE GATE THRESHOLD</span>
                    <span className="text-[#D8B978]">{telemetry.gate_db} dB</span>
                  </div>
                  <input
                    type="range"
                    min={-75}
                    max={-15}
                    step={1}
                    value={telemetry.gate_db}
                    onChange={(e) => invoke("set_gate", { db: Number(e.target.value) })}
                    className="w-full"
                  />
                </div>
              </div>

              <div>
                <div className="flex justify-between text-[11px] font-mono mb-1">
                  <span className="text-gray-400">STEREO PANNING (L / CENTER / R)</span>
                  <span className="text-[#D8B978]">
                    {telemetry.stereo_pan === 0 ? "CENTER" : telemetry.stereo_pan < 0 ? `L ${Math.abs(telemetry.stereo_pan)}%` : `R ${telemetry.stereo_pan}%`}
                  </span>
                </div>
                <input
                  type="range"
                  min={-50}
                  max={50}
                  step={5}
                  value={telemetry.stereo_pan}
                  onChange={(e) => invoke("set_stereo_pan", { pan: Number(e.target.value) })}
                  className="w-full"
                />
              </div>
            </div>

            {/* Right: DSP Modules */}
            <div className="col-span-5 bg-[#11161C] border border-[#1F2833] rounded-xl p-4 flex flex-col gap-3">
              <h2 className="text-xs font-mono text-[#D8B978] uppercase flex items-center gap-2">
                <Cpu className="w-4 h-4" /> Real-Time Processors
              </h2>

              {[
                {
                  title: "De-Noise & Plosive Filter",
                  desc: "80 Hz high-pass rumble cut + adaptive background gate",
                  on: telemetry.denoise,
                  cmd: "toggle_denoise",
                },
                {
                  title: "Smart Auto-Level (AGC)",
                  desc: "Dynamically balances voice loudness to studio -14 dBFS",
                  on: telemetry.auto_level,
                  cmd: "toggle_auto_level",
                },
                {
                  title: "Broadcast Compressor",
                  desc: "3:1 soft-knee vocal compression + -0.3 dBFS brickwall limiter",
                  on: telemetry.compressor,
                  cmd: "toggle_compressor",
                },
                {
                  title: "Vocal De-Esser",
                  desc: "Smooths harsh 'S' & sibilance peaks dynamically",
                  on: telemetry.de_esser,
                  cmd: "toggle_de_esser",
                },
                {
                  title: "Studio Room Echo",
                  desc: "Subtle 42 ms warm studio room ambience",
                  on: telemetry.room_echo,
                  cmd: "toggle_room_echo",
                },
                {
                  title: "De-Reverberation",
                  desc: "Reduces room echo tail when speech pauses",
                  on: telemetry.de_reverb,
                  cmd: "toggle_de_reverb",
                },
                {
                  title: "Voice Activity (VAD)",
                  desc: "Smart speech detection to silence room idle noise",
                  on: telemetry.vad_mode,
                  cmd: "toggle_vad_mode",
                },
              ].map((mod) => (
                <button
                  key={mod.title}
                  onClick={() => invoke(mod.cmd)}
                  className={`text-left p-3.5 rounded-xl border transition flex items-start justify-between gap-3 ${
                    mod.on
                      ? "bg-[#D8B978]/10 border-[#D8B978]/50"
                      : "bg-[#0A0D10] border-[#1F2833] hover:border-gray-600"
                  }`}
                >
                  <div>
                    <p className="text-xs font-bold text-white flex items-center gap-1.5">
                      <Sparkles className="w-3.5 h-3.5 text-[#D8B978]" /> {mod.title}
                    </p>
                    <p className="text-[11px] text-gray-400 mt-1">{mod.desc}</p>
                  </div>
                  <span
                    className={`text-[10px] font-mono px-2 py-0.5 rounded-full shrink-0 ${
                      mod.on ? "bg-[#10B981] text-[#06100B] font-bold" : "bg-[#1F2833] text-gray-400"
                    }`}
                  >
                    {mod.on ? "ON" : "OFF"}
                  </span>
                </button>
              ))}
            </div>
          </div>
        )}

        {activeTab === "connect" && (
          <div className="grid grid-cols-12 gap-4 h-full">
            <div className="col-span-5 bg-[#11161C] border border-[#1F2833] rounded-xl p-4 flex flex-col items-center justify-center gap-3">
              <div className="p-3.5 bg-white rounded-xl shadow-lg">
                <QRCodeSVG value={qrPayload} size={185} bgColor="#FFFFFF" fgColor="#0A0D10" />
              </div>
              <p className="text-xs font-mono text-[#D8B978]">
                IP: {telemetry.lan_ip} • PORT: {telemetry.udp_port} • PIN: {telemetry.pin_code}
              </p>
              {lanIps.length > 1 && (
                <select
                  value={telemetry.lan_ip}
                  onChange={(e) => invoke("set_lan_ip", { ip: e.target.value })}
                  className="w-full bg-[#0A0D10] border border-[#1F2833] rounded-lg px-2.5 py-1.5 text-[11px] font-mono text-white"
                >
                  {lanIps.map((ip) => (
                    <option key={ip} value={ip}>
                      Adapter IP: {ip}
                    </option>
                  ))}
                </select>
              )}
              <p className="text-[11px] text-gray-400 text-center max-w-xs">
                Open Caliber Studio Mic Pro on Android and tap <strong>Scan PC QR</strong>, or select this PC from Auto-Discovery.
              </p>
            </div>

            <div className="col-span-7 bg-[#11161C] border border-[#1F2833] rounded-xl p-4 flex flex-col justify-between gap-3">
              <div>
                <h2 className="text-xs font-mono text-[#D8B978] uppercase mb-3">
                  Dual-Engine Connection Modes (UDP + TCP)
                </h2>
                <div className="space-y-2.5 text-xs">
                  <div className="bg-[#0A0D10] border border-[#1F2833] rounded-lg p-3">
                    <div className="flex items-center justify-between gap-2 mb-1.5">
                      <p className="font-bold text-[#10B981]">SHAREit-Style Direct Hotspot / Peer Wi-Fi</p>
                      <div className="flex items-center gap-1.5">
                        <button
                          onClick={async () => {
                            const status = await invoke<string>("toggle_windows_hotspot", { enable: true });
                            setFwMsg(status);
                            const ips = await invoke<string[]>("list_lan_ips");
                            setLanIps(ips);
                          }}
                          className="px-2.5 py-1 rounded bg-[#10B981] text-[#06100B] font-mono text-[10px] font-bold hover:bg-[#0ea572]"
                        >
                          CREATE HOTSPOT
                        </button>
                        <button
                          onClick={async () => {
                            const status = await invoke<string>("toggle_windows_hotspot", { enable: false });
                            setFwMsg(status);
                          }}
                          className="px-2 py-1 rounded bg-[#11161C] border border-[#1F2833] text-gray-300 font-mono text-[10px] hover:text-white"
                        >
                          STOP
                        </button>
                        <button
                          onClick={async () => {
                            await invoke<string>("refresh_network_ip");
                            const ips = await invoke<string[]>("list_lan_ips");
                            setLanIps(ips);
                          }}
                          className="px-2 py-1 rounded bg-[#11161C] border border-[#1F2833] text-[#D8B978] font-mono text-[10px]"
                        >
                          REFRESH IP
                        </button>
                      </div>
                    </div>
                    <p className="text-gray-400 text-[11px]">
                      Works just like SHAREit direct device-to-device Wi-Fi: create a hotspot on PC (or connect your phone to your PC/phone hotspot), scan the QR code on the left, and stream with zero router blocking.
                    </p>
                    <p className="text-[10px] font-mono text-[#D8B978] mt-1.5">
                      {telemetry.hotspot_status}
                    </p>
                  </div>
                  <div className="bg-[#0A0D10] border border-[#1F2833] rounded-lg p-3">
                    <p className="font-bold text-[#D8B978] mb-1">2. Zero-Latency USB Cable (ADB TCP Tunnel)</p>
                    <p className="text-gray-400 text-[11px]">
                      Plug in your Android phone with USB Debugging enabled. The desktop app automatically runs <code className="text-white">adb reverse tcp:{telemetry.udp_port}</code>, and Android streams framed Float32 audio directly over TCP.
                    </p>
                  </div>
                  <div className="bg-[#0A0D10] border border-[#1F2833] rounded-lg p-3">
                    <p className="font-bold text-white mb-1">3. Routing to Discord, OBS, or Zoom</p>
                    <p className="text-gray-400 text-[11px]">
                      Select <strong>CABLE Input (VB-Audio Virtual Cable)</strong> in the Console tab, then choose <strong>CABLE Output</strong> as your microphone in Discord or OBS. Use <strong>TEST AUDIO</strong> with your speakers first to verify sound.
                    </p>
                  </div>
                </div>
              </div>

              <div className="text-[11px] font-mono text-gray-400 flex items-center justify-between pt-2 border-t border-[#1F2833]">
                <span>USB WATCHER: {telemetry.usb_status}</span>
                <span className="text-[#10B981]">UDP + TCP READY</span>
              </div>
            </div>
          </div>
        )}

        {activeTab === "about" && (
          <div className="grid grid-cols-12 gap-4 h-full">
            <div className="col-span-7 bg-[#11161C] border border-[#1F2833] rounded-xl p-5 flex flex-col justify-between">
              <div>
                <div className="flex items-center gap-2 text-[#D8B978] font-mono text-xs mb-1">
                  <MapPin className="w-3.5 h-3.5" /> CREATIVE ENGINEERING & AUDIO SYSTEMS
                </div>
                <h2 className="text-xl font-bold text-white tracking-tight">
                  Bigsheri Tech & Motion Studio
                </h2>
                <p className="text-xs text-gray-300 mt-2 leading-relaxed">
                  <strong>Caliber Studio Mic Pro</strong> is a flagship cross-platform audio engineering showcase built by <strong>Bigsheri Studio</strong> — bridging low-latency systems programming, studio-grade UI design, and cybersecurity-first architecture.
                </p>

                <div className="grid grid-cols-2 gap-2.5 mt-4">
                  {[
                    { title: "Creative Engineering", desc: "Desktop & Mobile Apps (Rust, Tauri, Kotlin, C#, TypeScript)" },
                    { title: "Interactive 3D & WebGL", desc: "Next.js, React Three Fiber, Custom GLSL Shaders" },
                    { title: "Security & Networking", desc: "6 Cisco Verified Credentials (Cybersecurity, AppSec, Networking)" },
                    { title: "Commercial Visuals", desc: "Brand Direction, UI/UX Systems, Motion & Photography" },
                  ].map((item) => (
                    <div key={item.title} className="bg-[#0A0D10] border border-[#1F2833] rounded-lg p-3">
                      <p className="text-xs font-bold text-[#D8B978]">{item.title}</p>
                      <p className="text-[11px] text-gray-400 mt-1">{item.desc}</p>
                    </div>
                  ))}
                </div>
              </div>

              <div className="pt-3 border-t border-[#1F2833] flex items-center justify-between text-xs font-mono">
                <span className="text-gray-400">@bigsheristudio • @shotbybigsheri</span>
                <span className="text-[#D8B978] flex items-center gap-1">
                  linktr.ee/BigsheriStudio <ExternalLink className="w-3.5 h-3.5" />
                </span>
              </div>
            </div>

            <div className="col-span-5 bg-[#11161C] border border-[#1F2833] rounded-xl p-5 flex flex-col justify-between">
              <div>
                <h3 className="text-xs font-mono text-[#D8B978] uppercase mb-3 flex items-center gap-1.5">
                  <Award className="w-4 h-4" /> Engineering Specifications
                </h3>
                <ul className="space-y-2 text-xs text-gray-300">
                  <li className="flex justify-between border-b border-[#1F2833] pb-1.5">
                    <span className="text-gray-400">Audio Engine</span>
                    <span className="font-mono text-white">Rust CPAL + Resampler</span>
                  </li>
                  <li className="flex justify-between border-b border-[#1F2833] pb-1.5">
                    <span className="text-gray-400">Desktop UI</span>
                    <span className="font-mono text-white">Tauri 2 + React + Tailwind</span>
                  </li>
                  <li className="flex justify-between border-b border-[#1F2833] pb-1.5">
                    <span className="text-gray-400">Android Client</span>
                    <span className="font-mono text-white">Kotlin Compose + Oboe C++</span>
                  </li>
                  <li className="flex justify-between border-b border-[#1F2833] pb-1.5">
                    <span className="text-gray-400">Transport</span>
                    <span className="font-mono text-white">48 kHz Float32 UDP & TCP</span>
                  </li>
                  <li className="flex justify-between border-b border-[#1F2833] pb-1.5">
                    <span className="text-gray-400">DSP Pipeline</span>
                    <span className="font-mono text-white">AGC, Gate, 3-Band EQ, Limiter</span>
                  </li>
                  <li className="flex justify-between">
                    <span className="text-gray-400">Repository</span>
                    <span className="font-mono text-[#10B981]">github.com/Bigsheristudio</span>
                  </li>
                </ul>
              </div>

              <div className="bg-[#0A0D10] border border-[#D8B978]/30 rounded-xl p-3.5 text-center">
                <p className="text-xs font-bold text-white">Available for Freelance & Studio Builds</p>
                <p className="text-[11px] text-gray-400 mt-1">
                  Custom desktop/mobile software, interactive 3D web platforms, and workflow automation.
                </p>
              </div>
            </div>
          </div>
        )}
      </main>

      {/* Bottom Telemetry Strip */}
      <footer className="bg-[#11161C] border-t border-[#1F2833] px-5 py-2 flex items-center justify-between text-[11px] font-mono shrink-0">
        <div className="flex items-center gap-4">
          <span className="text-[#10B981]">
            BUFFER: {telemetry.target_ms.toFixed(1)} ms
          </span>
          <span className={telemetry.jitter_ms > 12 ? "text-[#F59E0B]" : "text-gray-300"}>
            JITTER: {telemetry.jitter_ms.toFixed(2)} ms
          </span>
          <span className="text-gray-300">LOSS: {telemetry.loss_pct.toFixed(1)}%</span>
          <span className="text-gray-400">RATE: {telemetry.bitrate_kbps.toFixed(0)} kbps</span>
          <span className={telemetry.voice_active ? "text-[#10B981]" : "text-gray-500">VAD: {telemetry.voice_active ? "VOICE" : "IDLE"}</span>
        </div>
        <span className="text-gray-400 flex items-center gap-1">
          <ShieldCheck className="w-3.5 h-3.5 text-[#D8B978]" /> Bigsheri Studio • Caliber Engine v4.0
        </span>
      </footer>
    </div>
  );
}
