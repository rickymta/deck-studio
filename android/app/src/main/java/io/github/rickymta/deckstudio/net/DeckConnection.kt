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

/** WebSocket client for one agent. Listener callbacks run on OkHttp's threads. */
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
    private val closedReported = AtomicBoolean(false)

    fun connect() {
        socket = client.newWebSocket(Request.Builder().url(url).build(), SocketListener())
    }

    fun press(buttonId: String) = send(Press(buttonId))

    fun release(buttonId: String) = send(Release(buttonId))

    fun ping() = send(Ping(clock()))

    fun close() {
        socket?.close(1000, "bye")
    }

    private fun send(m: ClientMessage) {
        socket?.send(Protocol.encode(m))
    }

    private fun reportClosed(reason: String) {
        if (closedReported.compareAndSet(false, true)) listener.onClosed(reason)
    }

    private inner class SocketListener : WebSocketListener() {
        override fun onOpen(webSocket: WebSocket, response: Response) {
            webSocket.send(Protocol.encode(hello))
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
            webSocket.close(code, reason)
            reportClosed(reason)
        }

        override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
            reportClosed(reason)
        }

        override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
            reportClosed(t.message ?: "connection failed")
        }
    }
}
