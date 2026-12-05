package com.bigsheri.caliber

import android.annotation.SuppressLint
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import java.io.OutputStream
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.abs

class UdpAudioStreamer(
    private val onPeakUpdate: (Float) -> Unit,
    private val onStatsUpdate: (Long, String) -> Unit
) {
    private val running = AtomicBoolean(false)
    @Volatile var muted: Boolean = false
    @Volatile var gainBoost: Float = 1.0f
    private var workerThread: Thread? = null

    @SuppressLint("MissingPermission")
    fun start(hostIp: String, port: Int = 49152, useTcp: Boolean = false, audioSource: Int = MediaRecorder.AudioSource.MIC) {
        if (running.getAndSet(true)) return

        workerThread = Thread {
            val sampleRate = 48000
            val frameSamples = 240

            // Try Float32 first, fall back cleanly to PCM 16-bit if device HAL rejects float
            var useFloat = true
            var recorder: AudioRecord? = null

            try {
                val minFloat = AudioRecord.getMinBufferSize(
                    sampleRate,
                    AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_FLOAT
                ).coerceAtLeast(frameSamples * 4 * 4)

                val candidate = AudioRecord.Builder()
                    .setAudioSource(audioSource)
                    .setAudioFormat(
                        AudioFormat.Builder()
                            .setEncoding(AudioFormat.ENCODING_PCM_FLOAT)
                            .setSampleRate(sampleRate)
                            .setChannelMask(AudioFormat.CHANNEL_IN_MONO)
                            .build()
                    )
                    .setBufferSizeInBytes(minFloat)
                    .build()

                if (candidate.state == AudioRecord.STATE_INITIALIZED) {
                    recorder = candidate
                } else {
                    candidate.release()
                }
            } catch (_: Exception) {}

            if (recorder == null) {
                useFloat = false
                try {
                    val min16 = AudioRecord.getMinBufferSize(
                        sampleRate,
                        AudioFormat.CHANNEL_IN_MONO,
                        AudioFormat.ENCODING_PCM_16BIT
                    ).coerceAtLeast(frameSamples * 2 * 4)

                    val fallback = AudioRecord.Builder()
                        .setAudioSource(audioSource)
                        .setAudioFormat(
                            AudioFormat.Builder()
                                .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                                .setSampleRate(sampleRate)
                                .setChannelMask(AudioFormat.CHANNEL_IN_MONO)
                                .build()
                        )
                        .setBufferSizeInBytes(min16)
                        .build()

                    if (fallback.state == AudioRecord.STATE_INITIALIZED) {
                        recorder = fallback
                    } else {
                        fallback.release()
                    }
                } catch (_: Exception) {}
            }

            if (recorder == null) {
                onStatsUpdate(0L, "Mic init failed — check RECORD_AUDIO permission")
                running.set(false)
                return@Thread
            }

            var udpSocket: DatagramSocket? = null
            var tcpSocket: Socket? = null
            var tcpOut: OutputStream? = null

            try {
                val targetAddr = InetAddress.getByName(hostIp)
                if (useTcp) {
                    onStatsUpdate(0L, "Connecting TCP $hostIp:$port...")
                    tcpSocket = Socket().apply {
                        tcpNoDelay = true
                        connect(InetSocketAddress(targetAddr, port), 3000)
                    }
                    tcpOut = tcpSocket.getOutputStream()
                } else {
                    udpSocket = DatagramSocket()
                }

                val floatBuf = FloatArray(frameSamples)
                val shortBuf = ShortArray(frameSamples)
                val payloadBytes = frameSamples * 4
                val packetBuf = ByteArray(18 + payloadBytes)
                val headerWrap = ByteBuffer.wrap(packetBuf, 0, 18).order(ByteOrder.BIG_ENDIAN)
                val pcmWrap = ByteBuffer.wrap(packetBuf, 18, payloadBytes).order(ByteOrder.LITTLE_ENDIAN)

                var seq = 0
                var cursor = 0
                var packetsSent = 0L
                val startNanos = System.nanoTime()

                recorder.startRecording()
                onStatsUpdate(0L, if (useTcp) "Streaming TCP ($hostIp)" else "Streaming UDP ($hostIp)")

                while (running.get()) {
                    val read = if (useFloat) {
                        recorder.read(floatBuf, 0, frameSamples, AudioRecord.READ_BLOCKING)
                    } else {
                        val r = recorder.read(shortBuf, 0, frameSamples)
                        for (i in 0 until r.coerceAtLeast(0)) {
                            floatBuf[i] = shortBuf[i] / 32768.0f
                        }
                        r
                    }
                    if (read <= 0) continue

                    var peak = 0f
                    pcmWrap.clear()
                    val boost = gainBoost
                    for (i in 0 until read) {
                        val s = if (muted) 0f else (floatBuf[i] * boost).coerceIn(-1f, 1f)
                        val a = abs(s)
                        if (a > peak) peak = a
                        pcmWrap.putFloat(s)
                    }
                    onPeakUpdate(peak)

                    val tsUs = ((System.nanoTime() - startNanos) / 1000L).toInt()
                    val flags = if (muted) 1 else 0
                    headerWrap.clear()
                    headerWrap.putShort(0x4350.toShort())
                    headerWrap.put(0x12.toByte())
                    headerWrap.put(flags.toByte())
                    headerWrap.putInt(seq)
                    headerWrap.putInt(tsUs)
                    headerWrap.putInt(cursor)
                    headerWrap.putShort((read * 4).toShort())

                    val totalLen = 18 + read * 4
                    if (useTcp) {
                        tcpOut?.write(packetBuf, 0, totalLen)
                    } else {
                        udpSocket?.send(DatagramPacket(packetBuf, totalLen, targetAddr, port))
                    }

                    seq += 1
                    cursor += read
                    packetsSent += 1
                    if (packetsSent % 20L == 0L) {
                        val modeLabel = if (useTcp) "TCP" else "UDP"
                        onStatsUpdate(packetsSent, "Live $modeLabel • $packetsSent pkts")
                    }
                }
            } catch (e: Exception) {
                onStatsUpdate(0L, "Connection error: ${e.message ?: "Check PC IP/Firewall"}")
            } finally {
                try { recorder.stop() } catch (_: Exception) {}
                recorder.release()
                try { udpSocket?.close() } catch (_: Exception) {}
                try { tcpSocket?.close() } catch (_: Exception) {}
                onPeakUpdate(0f)
                running.set(false)
            }
        }.apply {
            name = "caliber-audio-tx"
            priority = Thread.MAX_PRIORITY
            start()
        }
    }

    fun stop() {
        running.set(false)
        workerThread?.join(500)
        workerThread = null
    }
}
