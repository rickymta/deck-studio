package io.github.rickymta.deckstudio.net

import java.net.InetAddress
import java.net.Socket
import javax.net.SocketFactory

/**
 * Sockets with little room in the system's own send buffer: what waits there, the sender cannot see
 * and so cannot drop when the network does not keep up.
 */
class PromptSockets(private val sendBuffer: Int) : SocketFactory() {
    override fun createSocket() = Socket().apply {
        tcpNoDelay = true
        sendBufferSize = sendBuffer
    }

    // OkHttp uses the one above.
    override fun createSocket(host: String, port: Int) = throw UnsupportedOperationException()
    override fun createSocket(host: String, port: Int, local: InetAddress, localPort: Int) =
        throw UnsupportedOperationException()
    override fun createSocket(host: InetAddress, port: Int) = throw UnsupportedOperationException()
    override fun createSocket(host: InetAddress, port: Int, local: InetAddress, localPort: Int) =
        throw UnsupportedOperationException()
}
