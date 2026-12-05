package com.bigsheri.caliber

import android.media.MediaRecorder
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private val ObsidianBg = Color(0xFF0A0D10)
private val SurfaceCard = Color(0xFF11161C)
private val HairlineBorder = Color(0xFF1F2833)
private val ChampagneGold = Color(0xFFD8B978)
private val EmeraldLive = Color(0xFF10B981)
private val AmberWarn = Color(0xFFF59E0B)
private val CrimsonClip = Color(0xFFEF4444)
private val MutedText = Color(0xFF9CA3AF)

enum class AndroidTab(val label: String) {
    STUDIO("STUDIO"),
    CONNECT("CONNECT"),
    SETTINGS("SETTINGS"),
    ABOUT("ABOUT")
}

@Composable
fun StudioMicScreen(
    discoveredHost: DiscoveredPcHost?,
    manualIp: String,
    onManualIpChange: (String) -> Unit,
    preferTcp: Boolean,
    onPreferTcpChange: (Boolean) -> Unit,
    autoConnect: Boolean,
    onAutoConnectChange: (Boolean) -> Unit,
    pushToTalk: Boolean,
    onPushToTalkChange: (Boolean) -> Unit,
    audioSource: Int,
    onAudioSourceChange: (Int) -> Unit,
    gainBoost: Float,
    onGainBoostChange: (Float) -> Unit,
    isStreaming: Boolean,
    isMuted: Boolean,
    peakLevel: Float,
    statusMessage: String,
    packetsSent: Long,
    onScanQrClick: () -> Unit,
    onConnectUsbClick: () -> Unit,
    onConnectManualClick: () -> Unit,
    onToggleStream: () -> Unit,
    onToggleMute: () -> Unit
) {
    var activeTab by remember { mutableStateOf(AndroidTab.STUDIO) }

    val animatedPeak by animateFloatAsState(
        targetValue = if (isMuted || !isStreaming) 0f else peakLevel.coerceIn(0f, 1f),
        animationSpec = tween(durationMillis = 40, easing = LinearEasing),
        label = "peakMeter"
    )

    val meterColor = when {
        animatedPeak > 0.90f -> CrimsonClip
        animatedPeak > 0.70f -> AmberWarn
        else -> EmeraldLive
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(ObsidianBg)
            .statusBarsPadding()
            .navigationBarsPadding()
    ) {
        // Top Header Bar
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(SurfaceCard)
                .border(1.dp, HairlineBorder)
                .padding(horizontal = 16.dp, vertical = 14.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Column {
                Text(
                    text = "CALIBER STUDIO MIC PRO",
                    color = Color.White,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.Bold,
                    fontFamily = FontFamily.Monospace
                )
                Text(
                    text = statusMessage,
                    color = if (isStreaming) EmeraldLive else MutedText,
                    fontSize = 10.sp,
                    fontFamily = FontFamily.Monospace
                )
            }
            Text(
                text = "v4.0",
                color = ChampagneGold,
                fontSize = 11.sp,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
                modifier = Modifier
                    .clip(RoundedCornerShape(6.dp))
                    .background(ChampagneGold.copy(alpha = 0.14f))
                    .padding(horizontal = 8.dp, vertical = 3.dp)
            )
        }

        // Main Tab Body
        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .padding(16.dp)
        ) {
            when (activeTab) {
                AndroidTab.STUDIO -> {
                    Column(
                        modifier = Modifier.fillMaxSize(),
                        verticalArrangement = Arrangement.SpaceBetween,
                        horizontalAlignment = Alignment.CenterHorizontally
                    ) {
                        // Target PC Pill
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(10.dp))
                                .background(SurfaceCard)
                                .border(1.dp, HairlineBorder, RoundedCornerShape(10.dp))
                                .padding(12.dp),
                            horizontalArrangement = Arrangement.SpaceBetween
                        ) {
                            Text(
                                text = discoveredHost?.let { "${it.name} (${it.ip})" }
                                    ?: "No PC paired — open CONNECT tab",
                                color = if (discoveredHost != null) EmeraldLive else AmberWarn,
                                fontSize = 11.sp,
                                fontFamily = FontFamily.Monospace
                            )
                            Text(
                                text = "${packetsSent} pkts",
                                color = ChampagneGold,
                                fontSize = 11.sp,
                                fontFamily = FontFamily.Monospace
                            )
                        }

                        // Center Studio Mic Ring
                        Box(
                            contentAlignment = Alignment.Center,
                            modifier = Modifier.size(240.dp)
                        ) {
                            Canvas(modifier = Modifier.fillMaxSize()) {
                                val baseR = size.minDimension * 0.34f
                                val pulseR = baseR + (animatedPeak * size.minDimension * 0.15f)
                                drawCircle(
                                    color = meterColor.copy(alpha = 0.28f),
                                    radius = pulseR,
                                    style = Stroke(width = 10.dp.toPx())
                                )
                                drawCircle(
                                    color = HairlineBorder,
                                    radius = baseR,
                                    style = Stroke(width = 1.5.dp.toPx())
                                )
                            }

                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .size(156.dp)
                                    .clip(CircleShape)
                                    .background(if (isMuted) Color(0xFF231114) else SurfaceCard)
                                    .border(
                                        width = 2.dp,
                                        color = if (!isStreaming) ChampagneGold else if (isMuted) CrimsonClip else EmeraldLive,
                                        shape = CircleShape
                                    )
                                    .clickable { if (isStreaming) onToggleMute() else onToggleStream() }
                            ) {
                                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                                    Text(
                                        text = when {
                                            !isStreaming -> "GO LIVE"
                                            isMuted -> "MUTED"
                                            else -> "ON AIR"
                                        },
                                        color = when {
                                            !isStreaming -> ChampagneGold
                                            isMuted -> CrimsonClip
                                            else -> EmeraldLive
                                        },
                                        fontSize = 18.sp,
                                        fontWeight = FontWeight.Bold,
                                        letterSpacing = 1.5.sp
                                    )
                                    Spacer(Modifier.height(4.dp))
                                    Text(
                                        text = if (isStreaming) "Tap to Mute" else "Tap to Stream",
                                        color = MutedText,
                                        fontSize = 11.sp
                                    )
                                }
                            }
                        }

                        // Gain Boost + Stop Control
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(12.dp))
                                .background(SurfaceCard)
                                .border(1.dp, HairlineBorder, RoundedCornerShape(12.dp))
                                .padding(14.dp)
                        ) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween
                            ) {
                                Text("MIC PREAMP BOOST", color = MutedText, fontSize = 11.sp, fontFamily = FontFamily.Monospace)
                                Text("${String.format("%.1f", gainBoost)}x", color = ChampagneGold, fontSize = 11.sp, fontFamily = FontFamily.Monospace)
                            }
                            Slider(
                                value = gainBoost,
                                onValueChange = onGainBoostChange,
                                valueRange = 0.5f..3.0f,
                                colors = SliderDefaults.colors(
                                    thumbColor = ChampagneGold,
                                    activeTrackColor = ChampagneGold,
                                    inactiveTrackColor = HairlineBorder
                                )
                            )
                            if (isStreaming) {
                                Spacer(Modifier.height(6.dp))
                                Box(
                                    contentAlignment = Alignment.Center,
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(CrimsonClip.copy(alpha = 0.15f))
                                        .border(1.dp, CrimsonClip.copy(alpha = 0.6f), RoundedCornerShape(8.dp))
                                        .clickable { onToggleStream() }
                                        .padding(vertical = 10.dp)
                                ) {
                                    Text("DISCONNECT STREAM", color = CrimsonClip, fontSize = 12.sp, fontWeight = FontWeight.Bold, fontFamily = FontFamily.Monospace)
                                }
                            }
                        }
                    }
                }

                AndroidTab.CONNECT -> {
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .verticalScroll(rememberScrollState()),
                        verticalArrangement = Arrangement.spacedBy(12.dp)
                    ) {
                        Text("INSTANT PAIRING", color = ChampagneGold, fontSize = 12.sp, fontFamily = FontFamily.Monospace)

                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(10.dp)
                        ) {
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .weight(1f)
                                    .clip(RoundedCornerShape(12.dp))
                                    .background(ChampagneGold)
                                    .clickable {
                                        onScanQrClick()
                                        activeTab = AndroidTab.STUDIO
                                    }
                                    .padding(vertical = 16.dp)
                            ) {
                                Text("SCAN PC QR", color = ObsidianBg, fontSize = 12.sp, fontWeight = FontWeight.Bold, fontFamily = FontFamily.Monospace)
                            }

                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .weight(1f)
                                    .clip(RoundedCornerShape(12.dp))
                                    .background(EmeraldLive.copy(alpha = 0.15f))
                                    .border(1.dp, EmeraldLive, RoundedCornerShape(12.dp))
                                    .clickable {
                                        onConnectUsbClick()
                                        activeTab = AndroidTab.STUDIO
                                    }
                                    .padding(vertical = 16.dp)
                            ) {
                                Text("USB ADB (TCP)", color = EmeraldLive, fontSize = 12.sp, fontWeight = FontWeight.Bold, fontFamily = FontFamily.Monospace)
                            }
                        }

                        // Manual Wi-Fi IP Card
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(12.dp))
                                .background(SurfaceCard)
                                .border(1.dp, HairlineBorder, RoundedCornerShape(12.dp))
                                .padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(10.dp)
                        ) {
                            Text("MANUAL WI-FI IP", color = MutedText, fontSize = 11.sp, fontFamily = FontFamily.Monospace)
                            Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .weight(1f)
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(SurfaceCard)
                                    .border(1.dp, ChampagneGold.copy(alpha = 0.5f), RoundedCornerShape(10.dp))
                                    .clickable {
                                        onManualIpChange("192.168.137.1")
                                    }
                                    .padding(vertical = 10.dp)
                            ) {
                                Text("WIN HOTSPOT (.137.1)", color = ChampagneGold, fontSize = 10.sp, fontFamily = FontFamily.Monospace)
                            }
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .weight(1f)
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(SurfaceCard)
                                    .border(1.dp, EmeraldLive.copy(alpha = 0.5f), RoundedCornerShape(10.dp))
                                    .clickable {
                                        onManualIpChange("172.20.10.1")
                                    }
                                    .padding(vertical = 10.dp)
                            ) {
                                Text("PHONE HOTSPOT (.10.1)", color = EmeraldLive, fontSize = 10.sp, fontFamily = FontFamily.Monospace)
                            }
                        }
                        OutlinedTextField(
                                value = manualIp,
                                onValueChange = onManualIpChange,
                                singleLine = true,
                                placeholder = { Text("192.168.1.50", color = MutedText) },
                                colors = OutlinedTextFieldDefaults.colors(
                                    focusedTextColor = Color.White,
                                    unfocusedTextColor = Color.White,
                                    focusedBorderColor = ChampagneGold,
                                    unfocusedBorderColor = HairlineBorder
                                ),
                                modifier = Modifier.fillMaxWidth()
                            )

                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Column {
                                    Text("Use Reliable TCP over Wi-Fi", color = Color.White, fontSize = 12.sp)
                                    Text("Enable if your router blocks UDP packets", color = MutedText, fontSize = 10.sp)
                                }
                                Switch(
                                    checked = preferTcp,
                                    onCheckedChange = onPreferTcpChange,
                                    colors = SwitchDefaults.colors(checkedThumbColor = ChampagneGold)
                                )
                            }

                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Column {
                                    Text("Instant Auto-Connect on Discovery", color = Color.White, fontSize = 12.sp)
                                    Text("Automatically pairs & streams when PC is found", color = MutedText, fontSize = 10.sp)
                                }
                                Switch(
                                    checked = autoConnect,
                                    onCheckedChange = onAutoConnectChange,
                                    colors = SwitchDefaults.colors(checkedThumbColor = EmeraldLive)
                                )
                            }

                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(SurfaceCard)
                                    .border(1.dp, ChampagneGold.copy(alpha = 0.6f), RoundedCornerShape(10.dp))
                                    .clickable {
                                        onConnectManualClick()
                                        activeTab = AndroidTab.STUDIO
                                    }
                                    .padding(vertical = 12.dp)
                            ) {
                                Text("CONNECT TO PC", color = ChampagneGold, fontSize = 12.sp, fontWeight = FontWeight.Bold, fontFamily = FontFamily.Monospace)
                            }
                        }
                    }
                }

                AndroidTab.SETTINGS -> {
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .verticalScroll(rememberScrollState()),
                        verticalArrangement = Arrangement.spacedBy(12.dp)
                    ) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(10.dp))
                                .background(SurfaceCard)
                                .border(1.dp, HairlineBorder, RoundedCornerShape(10.dp))
                                .padding(14.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Column {
                                Text("Push-to-Talk Mode", color = Color.White, fontSize = 12.sp)
                                Text("Hold center dial to speak; release to mute", color = MutedText, fontSize = 10.sp)
                            }
                            Switch(
                                checked = pushToTalk,
                                onCheckedChange = onPushToTalkChange,
                                colors = SwitchDefaults.colors(checkedThumbColor = ChampagneGold)
                            )
                        }

                        Text("MICROPHONE INPUT SOURCE", color = ChampagneGold, fontSize = 12.sp, fontFamily = FontFamily.Monospace)

                        val sources = listOf(
                            MediaRecorder.AudioSource.MIC to "Standard Studio Mic (Recommended)",
                            MediaRecorder.AudioSource.UNPROCESSED to "Unprocessed Raw Capsule",
                            MediaRecorder.AudioSource.VOICE_COMMUNICATION to "Voice Call (Hardware AEC)",
                            MediaRecorder.AudioSource.CAMCORDER to "High-Sensitivity Camcorder Mic"
                        )

                        sources.forEach { (srcId, label) ->
                            val selected = audioSource == srcId
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(if (selected) ChampagneGold.copy(alpha = 0.14f) else SurfaceCard)
                                    .border(
                                        1.dp,
                                        if (selected) ChampagneGold else HairlineBorder,
                                        RoundedCornerShape(10.dp)
                                    )
                                    .clickable { onAudioSourceChange(srcId) }
                                    .padding(14.dp),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Text(label, color = if (selected) ChampagneGold else Color.White, fontSize = 12.sp)
                                if (selected) {
                                    Text("ACTIVE", color = EmeraldLive, fontSize = 10.sp, fontFamily = FontFamily.Monospace)
                                }
                            }
                        }
                    }
                }

                AndroidTab.ABOUT -> {
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .verticalScroll(rememberScrollState()),
                        verticalArrangement = Arrangement.spacedBy(12.dp)
                    ) {
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(12.dp))
                                .background(SurfaceCard)
                                .border(1.dp, ChampagneGold.copy(alpha = 0.4f), RoundedCornerShape(12.dp))
                                .padding(16.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            Text("CREATIVE ENGINEERING & AUDIO SYSTEMS", color = ChampagneGold, fontSize = 10.sp, fontFamily = FontFamily.Monospace)
                            Text("Bigsheri Tech & Motion Studio", color = Color.White, fontSize = 18.sp, fontWeight = FontWeight.Bold)
                            Text(
                                "Caliber Studio Mic Pro is a flagship portfolio build demonstrating low-latency audio engineering (48 kHz Float32 UDP/TCP, adaptive jitter buffer, Rust DSP) paired with modern studio UI design.",
                                color = MutedText,
                                fontSize = 12.sp,
                                lineHeight = 18.sp
                            )
                        }

                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(12.dp))
                                .background(SurfaceCard)
                                .border(1.dp, HairlineBorder, RoundedCornerShape(12.dp))
                                .padding(16.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            Text("PORTFOLIO CAPABILITIES", color = ChampagneGold, fontSize = 11.sp, fontFamily = FontFamily.Monospace)
                            Text("• Full-Stack & Native Apps (Rust, Tauri, Kotlin, TypeScript)", color = Color.White, fontSize = 12.sp)
                            Text("• Interactive 3D WebGL & GLSL Shaders (Next.js, R3F)", color = Color.White, fontSize = 12.sp)
                            Text("• 6 Cisco Verified Credentials (Cybersecurity & Networking)", color = Color.White, fontSize = 12.sp)
                            Text("• Commercial Brand UI, Photography & Motion Production", color = Color.White, fontSize = 12.sp)
                            Spacer(Modifier.height(6.dp))
                            Text("linktr.ee/BigsheriStudio • @bigsheristudio", color = EmeraldLive, fontSize = 11.sp, fontFamily = FontFamily.Monospace)
                        }
                    }
                }
            }
        }

        // Bottom Studio Navigation Bar
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(SurfaceCard)
                .border(1.dp, HairlineBorder)
                .padding(vertical = 8.dp, horizontal = 6.dp),
            horizontalArrangement = Arrangement.SpaceAround
        ) {
            AndroidTab.entries.forEach { tab ->
                val selected = activeTab == tab
                Box(
                    contentAlignment = Alignment.Center,
                    modifier = Modifier
                        .weight(1f)
                        .padding(horizontal = 4.dp)
                        .clip(RoundedCornerShape(8.dp))
                        .background(if (selected) ChampagneGold.copy(alpha = 0.16f) else Color.Transparent)
                        .clickable { activeTab = tab }
                        .padding(vertical = 10.dp)
                ) {
                    Text(
                        text = tab.label,
                        color = if (selected) ChampagneGold else MutedText,
                        fontSize = 11.sp,
                        fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
                        fontFamily = FontFamily.Monospace
                    )
                }
            }
        }
    }
}
