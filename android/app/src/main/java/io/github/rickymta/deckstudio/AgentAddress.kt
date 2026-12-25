package io.github.rickymta.deckstudio

import okhttp3.HttpUrl

/** Parsing and validation of the agent address typed by the user. Pure JVM, unit tested. */
object AgentAddress {
    sealed interface Result {
        data class Ok(val host: String, val port: Int) : Result
        data object BadHost : Result
        data object BadPort : Result
    }

    /**
     * [hostInput] may be a plain host (`192.168.1.20`), `host:port` (what the desktop window
     * shows), `[v6]:port` or a bare IPv6 literal. A port inside [hostInput] wins over [portInput].
     */
    fun parse(hostInput: String, portInput: String): Result {
        val raw = hostInput.trim()
        var host = raw
        var port: Int? = null
        if (raw.startsWith("[")) {
            val end = raw.indexOf(']')
            if (end < 0) return Result.BadHost
            host = raw.substring(1, end)
            val rest = raw.substring(end + 1)
            if (rest.isNotEmpty()) {
                if (!rest.startsWith(":")) return Result.BadHost
                port = parsePort(rest.substring(1)) ?: return Result.BadPort
            }
        } else if (raw.count { it == ':' } == 1) {
            host = raw.substringBefore(':')
            port = parsePort(raw.substringAfter(':')) ?: return Result.BadPort
        }
        if (host.isEmpty() || host.any { it.isWhitespace() }) return Result.BadHost
        val finalPort = port ?: parsePort(portInput.trim()) ?: return Result.BadPort
        return try {
            HttpUrl.Builder().scheme("http").host(host).port(finalPort).build()
            Result.Ok(host, finalPort)
        } catch (_: IllegalArgumentException) {
            Result.BadHost
        }
    }

    /** WebSocket endpoint URL; throws [IllegalArgumentException] for an invalid host or port. */
    fun wsUrl(host: String, port: Int, path: String = "ws"): String =
        HttpUrl.Builder().scheme("http").host(host).port(port).addPathSegments(path).build().toString()

    private fun parsePort(s: String): Int? = s.toIntOrNull()?.takeIf { it in 1..65535 }
}
