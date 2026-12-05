package com.bigsheri.caliber

import android.Manifest
import android.content.pm.PackageManager
import android.media.MediaRecorder
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.*
import androidx.core.content.ContextCompat
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import org.json.JSONObject

class MainActivity : ComponentActivity() {
    private var streamer: UdpAudioStreamer? = null
    private var nsdFinder: NsdHostFinder? = null

    private val audioPermLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)

        if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO)
            != PackageManager.PERMISSION_GRANTED
        ) {
            audioPermLauncher.launch(Manifest.permission.RECORD_AUDIO)
        }

        val scannerOptions = GmsBarcodeScannerOptions.Builder()
            .setBarcodeFormats(Barcode.FORMAT_QR_CODE)
            .build()
        val scanner = GmsBarcodeScanning.getClient(this, scannerOptions)

        setContent {
            var discoveredHost by remember { mutableStateOf<DiscoveredPcHost?>(null) }
            var manualIp by remember { mutableStateOf("") }
            var preferTcp by remember { mutableStateOf(false) }
            var autoConnect by remember { mutableStateOf(true) }
            var pushToTalk by remember { mutableStateOf(false) }
            var audioSource by remember { mutableIntStateOf(MediaRecorder.AudioSource.MIC) }
            var gainBoost by remember { mutableFloatStateOf(1.3f) }
            var isStreaming by remember { mutableStateOf(false) }
            var isMuted by remember { mutableStateOf(false) }
            var peakLevel by remember { mutableFloatStateOf(0f) }
            var packetsSent by remember { mutableLongStateOf(0L) }
            var statusMessage by remember { mutableStateOf("Auto-scanning Wi-Fi for PC...") }

            val audioStreamer = remember {
                UdpAudioStreamer(
                    onPeakUpdate = { peak -> peakLevel = peak },
                    onStatsUpdate = { pkts, msg ->
                        packetsSent = pkts
                        statusMessage = msg
                    }
                ).also { streamer = it }
            }

            fun startStreamingTo(host: DiscoveredPcHost) {
                if (ContextCompat.checkSelfPermission(this@MainActivity, Manifest.permission.RECORD_AUDIO)
                    != PackageManager.PERMISSION_GRANTED
                ) {
                    audioPermLauncher.launch(Manifest.permission.RECORD_AUDIO)
                    statusMessage = "Grant Mic permission, then streaming starts"
                    return
                }
                audioStreamer.stop()
                audioStreamer.muted = isMuted || (pushToTalk && !isStreaming)
                audioStreamer.gainBoost = gainBoost
                audioStreamer.start(host.ip, host.port, host.useTcp || preferTcp, audioSource)
                isStreaming = true
            }

            DisposableEffect(Unit) {
                val finder = NsdHostFinder(this@MainActivity) { host ->
                    runOnUiThread {
                        if (discoveredHost == null) {
                            discoveredHost = host
                            manualIp = host.ip
                            statusMessage = "Auto-connected to ${host.name} (${host.ip})"
                            if (autoConnect && !isStreaming) {
                                startStreamingTo(host)
                            }
                        }
                    }
                }
                nsdFinder = finder
                finder.start()
                onDispose { finder.stop() }
            }

            StudioMicScreen(
                discoveredHost = discoveredHost,
                manualIp = manualIp,
                onManualIpChange = { manualIp = it },
                preferTcp = preferTcp,
                onPreferTcpChange = { preferTcp = it },
                autoConnect = autoConnect,
                onAutoConnectChange = { autoConnect = it },
                pushToTalk = pushToTalk,
                onPushToTalkChange = { ptt ->
                    pushToTalk = ptt
                },
                audioSource = audioSource,
                onAudioSourceChange = { audioSource = it },
                gainBoost = gainBoost,
                onGainBoostChange = {
                    gainBoost = it
                    audioStreamer.gainBoost = it
                },
                isStreaming = isStreaming,
                isMuted = isMuted,
                peakLevel = peakLevel,
                statusMessage = statusMessage,
                packetsSent = packetsSent,
                onScanQrClick = {
                    scanner.startScan().addOnSuccessListener { barcode ->
                        val raw = barcode.rawValue ?: return@addOnSuccessListener
                        try {
                            val obj = JSONObject(raw)
                            val ip = obj.getString("ip")
                            val port = obj.optInt("port", 49152)
                            val host = DiscoveredPcHost("QR Paired PC", ip, port, useTcp = preferTcp)
                            discoveredHost = host
                            manualIp = ip
                            isMuted = false
                            startStreamingTo(host)
                        } catch (_: Exception) {
                            statusMessage = "Invalid QR code"
                        }
                    }
                },
                onConnectUsbClick = {
                    val usbHost = DiscoveredPcHost("USB ADB Tunnel", "127.0.0.1", 49152, useTcp = true)
                    discoveredHost = usbHost
                    isMuted = false
                    startStreamingTo(usbHost)
                },
                onConnectManualClick = {
                    val trimmed = manualIp.trim()
                    if (trimmed.isNotEmpty()) {
                        val host = DiscoveredPcHost("Direct PC", trimmed, 49152, useTcp = preferTcp)
                        discoveredHost = host
                        isMuted = false
                        startStreamingTo(host)
                    }
                },
                onToggleStream = {
                    if (isStreaming) {
                        audioStreamer.stop()
                        isStreaming = false
                        isMuted = false
                        statusMessage = "Disconnected"
                    } else {
                        val target = discoveredHost ?: if (manualIp.isNotBlank()) {
                            DiscoveredPcHost("Direct PC", manualIp.trim(), 49152, useTcp = preferTcp)
                        } else null
                        if (target != null) {
                            startStreamingTo(target)
                        } else {
                            statusMessage = "Scanning Wi-Fi... or enter PC IP in CONNECT"
                        }
                    }
                },
                onToggleMute = {
                    isMuted = !isMuted
                    audioStreamer.muted = isMuted
                }
            )
        }
    }

    override fun onDestroy() {
        super.onDestroy()
        nsdFinder?.stop()
        streamer?.stop()
    }
}
