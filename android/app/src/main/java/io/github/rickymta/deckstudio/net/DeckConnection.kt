package io.github.rickymta.deckstudio.net

import android.os.SystemClock
import io.github.rickymta.deckstudio.protocol.ClientMessage
import io.github.rickymta.deckstudio.protocol.ErrorMsg
import io.github.rickymta.deckstudio.protocol.Hello
import io.github.rickymta.deckstudio.protocol.Layout
import io.github.rickymta.deckstudio.protocol.Ping
import io.github.rickymta.deckstudio.protocol.Pong
import io.github.rickymta.deckstudio.protocol.Press
import io.github.rickymta.deckstudio.protocol.Protocol
import io.github.rickymta.deckstudio.protocol.Release
import io.github.rickymta.deckstudio.protocol.Welcome
import java.util.concurrent.atomic.AtomicBoolean
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener

/**
 * WebSocket client for one agent. Single-use: [connect] may be called once; reconnecting means
 * creating a new instance. Listener callbacks run on OkHttp's threads.
 * press/release/ping return false (and send nothing) until the hello has been sent, so hello is
 * always the first frame, and after the socket is closed.
 */
class DeckConnection(
    private val client: OkHttpClient,
    private val url: String,
    private val hello: Hello,
    private val listener: Listener,
    private val clock: () -> Long = SystemClock::elapsedRealtime,
) {
    interface Listener {
        fun onWelcome(m: Welcome)
        fun onLayout(m: Layout)
        fun onLatency(ms: Long)
        fun onServerError(code: String, message: String)
        fun onClosed(reason: String)
    }

    @Volatile private var socket: WebSocket? = null
    @Volatile private var opened = false
    private val connected = AtomicBoolean(false)
    private val closedReported = AtomicBoolean(false)

    fun connect() {
        check(connected.compareAndSet(false, true)) { "DeckConnection is single-use; create a new instance" }
        socket = client.newWebSocket(Request.Builder().url(url).build(), SocketListener())
    }

    fun press(buttonId: String): Boolean = send(Press(buttonId))

    fun release(buttonId: String): Boolean = send(Release(buttonId))

    fun ping(): Boolean = send(Ping(clock()))

    fun close() {
        socket?.close(1000, "bye")
    }

    private fun send(m: ClientMessage): Boolean {
        if (!opened) return false
        return socket?.send(Protocol.encode(m)) ?: false
    }

    private fun reportClosed(reason: String) {
        if (closedReported.compareAndSet(false, true)) listener.onClosed(reason)
    }

    private inner class SocketListener : WebSocketListener() {
        override fun onOpen(webSocket: WebSocket, response: Response) {
            webSocket.send(Protocol.encode(hello))
            opened = true
        }

        override fun onMessage(webSocket: WebSocket, text: String) {
            when (val m = Protocol.decodeServer(text)) {
                is Welcome -> listener.onWelcome(m)
                is Layout -> listener.onLayout(m)
                is Pong -> listener.onLatency(clock() - m.t)
                is ErrorMsg -> listener.onServerError(m.code, m.message)
                null -> Unit
            }
        }

        override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
            // The peer's code may be reserved (1005 when it sent no status); always reply 1000.
            opened = false
            reportClosed(reason.ifEmpty { "closed by agent ($code)" })
            webSocket.close(1000, null)
        }

        override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
            opened = false
            reportClosed(reason.ifEmpty { "closed by agent ($code)" })
        }

        override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
            opened = false
            reportClosed(t.message ?: "connection failed")
        }
    }
}
