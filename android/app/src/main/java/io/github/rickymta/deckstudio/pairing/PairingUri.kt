package io.github.rickymta.deckstudio.pairing

import io.github.rickymta.deckstudio.AgentAddress
import io.github.rickymta.deckstudio.crypto.B64
import java.net.URLDecoder

/**
 * Contents of a `deckstudio://pair?host=&port=&secret=&fp=` QR / link. [host] is stored without
 * IPv6 brackets. IPv6 zone ids (`%25eth0`) are rejected: they are interface-local and not valid
 * across devices. [secret] is a single-use pairing secret, so [toString] never prints it.
 */
class PairingUri(val host: String, val port: Int, val secret: ByteArray, val agentId: String) {
    override fun equals(other: Any?) = other is PairingUri && host == other.host &&
        port == other.port && secret.contentEquals(other.secret) && agentId == other.agentId

    override fun hashCode() = ((host.hashCode() * 31 + port) * 31 + secret.contentHashCode()) * 31 + agentId.hashCode()

    override fun toString() = "PairingUri(host=$host, port=$port, agentId=$agentId, secret=<redacted>)"

    companion object {
        private const val PREFIX = "deckstudio://pair?"
        private const val SECRET_LEN = 32

        fun parse(s: String): PairingUri? {
            val text = s.trim()
            if (!text.startsWith(PREFIX, ignoreCase = true)) return null
            val params = HashMap<String, String>()
            for (pair in text.substring(PREFIX.length).split('&')) {
                if (pair.isEmpty()) continue
                val eq = pair.indexOf('=')
                if (eq <= 0) return null
                val key = decode(pair.substring(0, eq)) ?: return null
                val value = decode(pair.substring(eq + 1)) ?: return null
                if (params.put(key, value) != null) return null // duplicate parameter
            }
            var host = params["host"] ?: return null
            val port = params["port"]?.toIntOrNull()?.takeIf { it in 1..65535 } ?: return null
            val secret = params["secret"]?.let { B64.decode(it) }?.takeIf { it.size == SECRET_LEN } ?: return null
            val agentId = params["fp"]?.takeIf { it.isNotEmpty() } ?: return null
            if (host.startsWith("[") && host.endsWith("]")) host = host.substring(1, host.length - 1)
            if (host.isEmpty() || '%' in host) return null
            val addr = if (':' in host) "[$host]" else host
            if (AgentAddress.parse(addr, port.toString()) !is AgentAddress.Result.Ok) return null
            return PairingUri(host, port, secret, agentId)
        }

        private fun decode(s: String): String? = try {
            URLDecoder.decode(s.replace("+", "%2B"), "UTF-8")
        } catch (_: IllegalArgumentException) {
            null
        }
    }
}
