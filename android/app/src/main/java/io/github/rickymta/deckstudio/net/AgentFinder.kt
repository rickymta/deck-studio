package io.github.rickymta.deckstudio.net

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Handler
import android.os.Looper
import java.net.Inet4Address

data class FoundService(val host: String, val port: Int, val txt: Map<String, String>)

object AgentMatcher {
    /** The advertisement whose TXT `id` equals [agentId] and whose `v` is "2". */
    fun pick(found: List<FoundService>, agentId: String): FoundService? =
        found.firstOrNull { it.txt["id"] == agentId && it.txt["v"] == "2" }
}

/**
 * Looks for the agent on the LAN via mDNS (`_deckstudio._tcp`). Main-thread only: NsdManager
 * callbacks are delivered on its own thread and re-posted to the main looper. Services are
 * resolved one at a time because concurrent resolveService calls fail on older Android.
 * No multicast permission is needed: NsdManager talks to the system mDNS daemon (INTERNET only).
 */
class AgentFinder(context: Context) : AgentDiscovery {
    private val nsd = context.applicationContext.getSystemService(Context.NSD_SERVICE) as NsdManager
    private val main = Handler(Looper.getMainLooper())
    private var run: Run? = null

    /** Starts one search; any earlier one is stopped. [callback] fires once on the main thread. */
    override fun find(agentId: String, timeoutMs: Long, callback: (FoundService?) -> Unit) {
        stop()
        val r = Run(agentId, callback)
        run = r
        val timeout = Runnable { r.finish(null) }
        r.timeout = timeout
        main.postDelayed(timeout, timeoutMs)
        r.start()
    }

    override fun stop() {
        run?.finish(null, notify = false)
        run = null
    }

    private inner class Run(val agentId: String, val callback: (FoundService?) -> Unit) {
        var done = false
        var timeout: Runnable? = null
        private val pending = ArrayDeque<NsdServiceInfo>()
        private var resolving = false
        private val retried = mutableSetOf<NsdServiceInfo>()
        private val found = mutableListOf<FoundService>()

        private val discovery = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(serviceType: String) = Unit
            override fun onDiscoveryStopped(serviceType: String) = Unit
            override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
                main.post { finish(null) }
            }
            override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) = Unit
            override fun onServiceLost(info: NsdServiceInfo) = Unit
            override fun onServiceFound(info: NsdServiceInfo) {
                main.post {
                    if (done) return@post
                    pending.addLast(info)
                    resolveNext()
                }
            }
        }

        fun start() {
            try {
                nsd.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, discovery)
            } catch (e: IllegalArgumentException) {
                finish(null)
            }
        }

        @Suppress("DEPRECATION") // resolveService(NsdServiceInfo, ResolveListener): only API for minSdk 21
        private fun resolveNext() {
            if (resolving || pending.isEmpty()) return
            resolving = true
            val info = pending.removeFirst()
            val listener = object : NsdManager.ResolveListener {
                override fun onResolveFailed(serviceInfo: NsdServiceInfo, errorCode: Int) {
                    main.post {
                        if (done) return@post
                        if (errorCode == NsdManager.FAILURE_ALREADY_ACTIVE && retried.add(info)) {
                            // A leftover resolve (API < 34) is still running: try this one again shortly.
                            main.postDelayed({
                                if (done) return@postDelayed
                                resolving = false
                                pending.addFirst(info)
                                resolveNext()
                            }, RETRY_MS)
                        } else {
                            resolving = false
                            resolveNext()
                        }
                    }
                }
                override fun onServiceResolved(serviceInfo: NsdServiceInfo) {
                    main.post {
                        resolving = false
                        if (done) return@post
                        toFound(serviceInfo)?.let { found += it }
                        AgentMatcher.pick(found, agentId)?.let { finish(it) } ?: resolveNext()
                    }
                }
            }
            try {
                nsd.resolveService(info, listener)
            } catch (e: IllegalArgumentException) {
                resolving = false
                resolveNext()
            }
        }

        private fun toFound(info: NsdServiceInfo): FoundService? {
            // IPv4 only: an IPv6 link-local literal (with %scope) is not usable in the ws:// URL.
            val host = (info.host as? Inet4Address)?.hostAddress ?: return null
            val txt = info.attributes.mapValues { (_, v) -> v?.toString(Charsets.UTF_8).orEmpty() }
            return FoundService(host, info.port, txt)
        }

        fun finish(result: FoundService?, notify: Boolean = true) {
            if (done) return
            done = true
            pending.clear()
            timeout?.let { main.removeCallbacks(it) }
            try {
                nsd.stopServiceDiscovery(discovery)
            } catch (e: IllegalArgumentException) {
                // discovery never started or already stopped
            }
            if (run === this) run = null
            if (notify) callback(result)
        }
    }

    companion object {
        private const val RETRY_MS = 500L
        const val SERVICE_TYPE = "_deckstudio._tcp."
    }
}
