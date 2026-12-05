package com.bigsheri.caliber

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.SocketTimeoutException
import java.util.concurrent.atomic.AtomicBoolean

data class DiscoveredPcHost(
    val name: String,
    val ip: String,
    val port: Int,
    val useTcp: Boolean = false
)

class NsdHostFinder(
    context: Context,
    private val onHostResolved: (DiscoveredPcHost) -> Unit
) {
    private val nsdManager = context.getSystemService(Context.NSD_SERVICE) as NsdManager
    private var discovering = false
    private val beaconRunning = AtomicBoolean(false)
    private var beaconThread: Thread? = null

    private val discoveryListener = object : NsdManager.DiscoveryListener {
        override fun onDiscoveryStarted(regType: String) {}
        override fun onDiscoveryStopped(serviceType: String) {}
        override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
            discovering = false
        }
        override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {
            discovering = false
        }
        override fun onServiceLost(serviceInfo: NsdServiceInfo) {}

        override fun onServiceFound(serviceInfo: NsdServiceInfo) {
            if (!serviceInfo.serviceType.contains("_caliber-mic")) return
            resolveService(serviceInfo)
        }
    }

    @Suppress("DEPRECATION")
    private fun resolveService(info: NsdServiceInfo) {
        nsdManager.resolveService(info, object : NsdManager.ResolveListener {
            override fun onResolveFailed(serviceInfo: NsdServiceInfo, errorCode: Int) {}
            override fun onServiceResolved(resolved: NsdServiceInfo) {
                val hostAddr = resolved.host?.hostAddress ?: return
                onHostResolved(
                    DiscoveredPcHost(
                        name = resolved.serviceName,
                        ip = hostAddr,
                        port = resolved.port,
                        useTcp = false
                    )
                )
            }
        })
    }

    private fun startBeaconListener() {
        if (beaconRunning.getAndSet(true)) return
        beaconThread = Thread {
            var sock: DatagramSocket? = null
            try {
                sock = DatagramSocket(49155).apply {
                    broadcast = true
                    soTimeout = 1000
                }
                val buf = ByteArray(512)
                while (beaconRunning.get()) {
                    try {
                        val pkt = DatagramPacket(buf, buf.size)
                        sock.receive(pkt)
                        val msg = String(pkt.data, 0, pkt.length, Charsets.UTF_8)
                        // Format: CALIBER_BEACON|v3.5|<hostname>|<ip>|<port>|<pin>
                        if (msg.startsWith("CALIBER_BEACON|")) {
                            val parts = msg.split("|")
                            if (parts.size >= 5) {
                                val hostName = parts[2]
                                val advertisedIp = parts[3]
                                val senderIp = pkt.address?.hostAddress
                                val targetIp = if (!advertisedIp.isNullOrBlank() && advertisedIp != "127.0.0.1") {
                                    advertisedIp
                                } else {
                                    senderIp ?: continue
                                }
                                val port = parts[4].toIntOrNull() ?: 49152
                                onHostResolved(
                                    DiscoveredPcHost(
                                        name = hostName,
                                        ip = targetIp,
                                        port = port,
                                        useTcp = false
                                    )
                                )
                            }
                        }
                    } catch (_: SocketTimeoutException) {
                        // Continue loop
                    }
                }
            } catch (_: Exception) {
            } finally {
                try { sock?.close() } catch (_: Exception) {}
                beaconRunning.set(false)
            }
        }.apply {
            name = "caliber-auto-beacon"
            isDaemon = true
            start()
        }
    }

    fun start() {
        startBeaconListener()
        if (discovering) return
        discovering = true
        try {
            nsdManager.discoverServices("_caliber-mic._udp.", NsdManager.PROTOCOL_DNS_SD, discoveryListener)
        } catch (_: Exception) {
            discovering = false
        }
    }

    fun stop() {
        beaconRunning.set(false)
        beaconThread?.join(300)
        beaconThread = null
        if (!discovering) return
        discovering = false
        try {
            nsdManager.stopServiceDiscovery(discoveryListener)
        } catch (_: Exception) {}
    }
}
