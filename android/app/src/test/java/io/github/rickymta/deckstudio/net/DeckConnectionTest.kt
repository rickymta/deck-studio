package io.github.rickymta.deckstudio.net

import io.github.rickymta.deckstudio.crypto.B64
import io.github.rickymta.deckstudio.crypto.FrameCipher
import io.github.rickymta.deckstudio.crypto.SessionCrypto
import io.github.rickymta.deckstudio.protocol.Auth
import io.github.rickymta.deckstudio.protocol.Challenge
import io.github.rickymta.deckstudio.protocol.Hello
import io.github.rickymta.deckstudio.protocol.Layout
import io.github.rickymta.deckstudio.protocol.Paired
import io.github.rickymta.deckstudio.protocol.Protocol
import io.github.rickymta.deckstudio.protocol.Screen
import io.github.rickymta.deckstudio.protocol.Welcome
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import okhttp3.OkHttpClient
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okio.ByteString
import okio.ByteString.Companion.toByteString
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** MockWebServer plays the agent, using [SessionCrypto] exactly as the Rust agent would. */
class DeckConnectionTest {
    private val deviceId = "dev-1"
    private val secret = ByteArray(32) { (it + 1).toByte() }
    private val token = SessionCrypto.deriveToken(secret, deviceId)
    private val agentId = B64.encode(ByteArray(16) { it.toByte() })

    private lateinit var server: MockWebServer
    private val events = LinkedBlockingQueue<String>()
    private val eventLog = java.util.concurrent.CopyOnWriteArrayList<String>() // never drained
    private val agentSaw = LinkedBlockingQueue<Any>() // String (text) or ByteArray (decrypted c2s)
    private val socketReady = LinkedBlockingQueue<WebSocket>()
    @Volatile private var conn: DeckConnection? = null
    @Volatile private var agentSocket: WebSocket? = null

    // Agent-side per-connection state.
    @Volatile private var nonceC: ByteArray? = null
    @Volatile private var nonceS = ByteArray(16) { (0xc0 + it).toByte() }
    @Volatile private var c2s: FrameCipher? = null
    @Volatile private var s2c: FrameCipher? = null
    @Volatile private var pairedEventSeenAtHello: Boolean? = null
    @Volatile private var pairProofOk: Boolean? = null
    @Volatile private var macOk: Boolean? = null

    /** What the fake agent does when it receives `hello`. */
    @Volatile private var helloBehavior: (WebSocket) -> Boolean = { true } // true = continue handshake
    /** What the fake agent does right after a correct `auth`. */
    @Volatile private var afterAuth: (WebSocket) -> Unit = { ws ->
        ws.send(sealS2c(Protocol.encodeServer(Welcome("DESKTOP-DEV", "0.2.0", agentId))))
        ws.send(sealS2c("""{"type":"layout","pageId":"main","rows":1,"cols":1,"buttons":[]}"""))
    }

    private fun sealS2c(json: String): ByteString = s2c!!.seal(json.toByteArray()).toByteString()

    private val listener = object : DeckConnection.Listener {
        override fun onPaired(agentId: String, token: ByteArray) {
            eventLog.add("paired"); events.add("paired:$agentId:${B64.encode(token)}")
        }
        override fun onWelcome(m: Welcome) { events.add("welcome:${m.agentName}") }
        override fun onLayout(m: Layout) { events.add("layout:${m.buttons.size}") }
        override fun onLatency(ms: Long) { events.add("latency:$ms") }
        override fun onServerError(code: String, message: String) { events.add("error:$code:$message") }
        override fun onAuthRejected(code: String) { events.add("rejected:$code") }
        override fun onClosed(reason: String) { events.add("closed:$reason") }
    }

    private val agentListener = object : WebSocketListener() {
        override fun onOpen(webSocket: WebSocket, response: Response) { socketReady.add(webSocket) }

        override fun onMessage(webSocket: WebSocket, text: String) {
            agentSaw.add(text)
            when (val m = Protocol.decodeClient(text)) {
                is io.github.rickymta.deckstudio.protocol.Pair -> {
                    pairProofOk = B64.decode(m.proof)!!.contentEquals(
                        SessionCrypto.pairProof(secret, m.deviceId, B64.decode(m.nonce)!!),
                    )
                    webSocket.send(Protocol.encodeServer(Paired(agentId)))
                }
                is Hello -> {
                    pairedEventSeenAtHello = "paired" in eventLog
                    nonceC = B64.decode(m.nonceC)
                    if (helloBehavior(webSocket)) {
                        webSocket.send(Protocol.encodeServer(Challenge(B64.encode(nonceS))))
                    }
                }
                is Auth -> {
                    macOk = B64.decode(m.mac)!!.contentEquals(SessionCrypto.authMac(token, nonceC!!, nonceS))
                    val (ck, sk) = SessionCrypto.sessionKeys(token, nonceC!!, nonceS)
                    c2s = FrameCipher(ck)
                    s2c = FrameCipher(sk)
                    afterAuth(webSocket)
                }
                else -> Unit
            }
        }

        override fun onMessage(webSocket: WebSocket, bytes: ByteString) {
            val plain = c2s!!.open(bytes.toByteArray())
            agentSaw.add(plain ?: "UNDECRYPTABLE".toByteArray())
        }

        override fun onClosing(webSocket: WebSocket, code: Int, reason: String) { webSocket.close(code, reason) }
    }

    @Before fun setUp() {
        server = MockWebServer()
        server.enqueue(MockResponse().withWebSocketUpgrade(agentListener))
        server.start()
    }

    @After fun tearDown() {
        conn?.close()
        agentSocket?.close(1000, "done")
        server.shutdown()
    }

    private fun start(credentials: Credentials, clock: () -> Long = { 0L }) {
        conn = DeckConnection(
            OkHttpClient(), server.url("/ws").toString(), deviceId, "0.2.0", Screen(1080, 1920),
            credentials, listener, clock,
        )
        conn!!.connect()
        agentSocket = socketReady.poll(2, TimeUnit.SECONDS)
        assertNotNull("agent never saw the websocket open", agentSocket)
    }

    private fun startPaired(clock: () -> Long = { 0L }) = start(Credentials.Paired(token), clock)

    private fun nextEvent(): String =
        events.poll(2, TimeUnit.SECONDS).also { assertNotNull("no listener event within 2 s", it) }!!

    private fun nextAgentSaw(): Any =
        agentSaw.poll(2, TimeUnit.SECONDS).also { assertNotNull("agent saw nothing within 2 s", it) }!!

    private fun assertNoMoreEvents() = assertNull(events.poll(400, TimeUnit.MILLISECONDS))

    @Test fun pairing_flow_reports_paired_then_welcome() {
        start(Credentials.Pairing(secret, "Pixel 7"))
        val pair = Protocol.decodeClient(nextAgentSaw() as String) as io.github.rickymta.deckstudio.protocol.Pair
        assertEquals(deviceId, pair.deviceId)
        assertEquals("Pixel 7", pair.deviceName)
        assertEquals("paired:$agentId:${B64.encode(token)}", nextEvent())
        val hello = Protocol.decodeClient(nextAgentSaw() as String) as Hello
        assertEquals(2, hello.protocol)
        assertEquals(16, B64.decode(hello.nonceC)!!.size)
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertEquals("layout:0", nextEvent())
        assertEquals(true, pairProofOk)
        assertEquals(true, macOk)
        assertEquals("onPaired must run before hello is sent", true, pairedEventSeenAtHello)
        assertNoMoreEvents()
    }

    @Test fun paired_flow_authenticates_and_decrypts_layout() {
        startPaired()
        val hello = Protocol.decodeClient(nextAgentSaw() as String) as Hello
        assertEquals(2, hello.protocol)
        assertEquals(deviceId, hello.deviceId)
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertEquals("layout:0", nextEvent())
        assertEquals(true, macOk)
        assertNoMoreEvents()
    }

    @Test fun sends_are_encrypted_binary_frames() {
        startPaired(clock = { 1000L })
        nextAgentSaw() // hello
        nextAgentSaw() // auth
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertTrue(conn!!.press("copy"))
        assertTrue(conn!!.release("copy"))
        assertTrue(conn!!.ping())
        assertEquals("""{"type":"press","buttonId":"copy"}""", String(nextAgentSaw() as ByteArray))
        assertEquals("""{"type":"release","buttonId":"copy"}""", String(nextAgentSaw() as ByteArray))
        assertEquals("""{"type":"ping","t":1000}""", String(nextAgentSaw() as ByteArray))
        assertNull(agentSaw.poll(200, TimeUnit.MILLISECONDS)) // nothing was sent as text
        agentSocket!!.send(sealS2c("""{"type":"pong","t":1000}"""))
        events.poll(2, TimeUnit.SECONDS) // layout
        var latency: String? = null
        repeat(3) { val e = events.poll(1, TimeUnit.SECONDS); if (e != null && e.startsWith("latency")) latency = e }
        assertEquals("latency:0", latency)
    }

    @Test fun unknown_device_reports_auth_rejected() {
        helloBehavior = { ws ->
            ws.send("""{"type":"error","code":"unknownDevice","message":"Not paired"}""")
            ws.close(1008, "unknown device")
            false
        }
        startPaired()
        assertEquals("rejected:unknownDevice", nextEvent())
        assertTrue(nextEvent().startsWith("closed:"))
        assertNoMoreEvents()
    }

    @Test fun pairing_failed_reports_auth_rejected() {
        helloBehavior = { true }
        start(Credentials.Pairing(secret, "Pixel 7"))
        // Replace the agent's reply by closing instead of paired: simulated via a bad server below.
        events.clear()
        agentSocket!!.send("""{"type":"error","code":"pairingFailed","message":"Pairing failed"}""")
        agentSocket!!.close(1008, "pairing failed")
        val seen = generateSequence { events.poll(2, TimeUnit.SECONDS) }.takeWhile { true }.take(3).toList()
        assertTrue(seen.toString(), "rejected:pairingFailed" in seen)
        assertEquals(1, seen.count { it.startsWith("closed:") })
    }

    @Test fun text_frame_after_auth_closes() {
        afterAuth = { ws ->
            ws.send(sealS2c(Protocol.encodeServer(Welcome("DESKTOP-DEV", "0.2.0", agentId))))
            ws.send("""{"type":"pong","t":1}""")
        }
        startPaired()
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertEquals("closed:protocol violation", nextEvent())
        assertNoMoreEvents()
        assertFalse(conn!!.press("copy"))
    }

    @Test fun undecryptable_frame_after_auth_closes() {
        afterAuth = { ws ->
            ws.send(sealS2c(Protocol.encodeServer(Welcome("DESKTOP-DEV", "0.2.0", agentId))))
            ws.send(ByteArray(40) { 9 }.toByteString())
        }
        startPaired()
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertEquals("closed:protocol violation", nextEvent())
        assertNoMoreEvents()
    }

    @Test fun replayed_frame_closes() {
        afterAuth = { ws ->
            val welcome = sealS2c(Protocol.encodeServer(Welcome("DESKTOP-DEV", "0.2.0", agentId)))
            ws.send(welcome)
            ws.send(welcome) // same counter again
        }
        startPaired()
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertEquals("closed:protocol violation", nextEvent())
        assertNoMoreEvents()
    }

    @Test fun press_before_welcome_returns_false() {
        // Agent finishes the handshake but never sends welcome.
        afterAuth = { }
        startPaired()
        nextAgentSaw() // hello
        nextAgentSaw() // auth
        assertFalse(conn!!.press("copy"))
        assertFalse(conn!!.release("copy"))
        assertFalse(conn!!.ping())
        assertNull(agentSaw.poll(300, TimeUnit.MILLISECONDS))
    }

    @Test fun serverCloseReportsClosedOnce() {
        startPaired()
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        events.poll(2, TimeUnit.SECONDS) // layout
        agentSocket!!.close(1000, "bye")
        assertEquals("closed:bye", nextEvent())
        assertNoMoreEvents()
    }

    @Test fun clientCloseReportsClosedOnce() {
        startPaired()
        conn!!.close()
        val seen = generateSequence { events.poll(1, TimeUnit.SECONDS) }.toList()
        assertEquals(seen.toString(), 1, seen.count { it.startsWith("closed:") })
    }

    @Test fun abruptDropReportsClosedOnce() {
        startPaired()
        server.shutdown()
        val seen = generateSequence { events.poll(1, TimeUnit.SECONDS) }.toList()
        assertEquals(seen.toString(), 1, seen.count { it.startsWith("closed:") })
    }

    @Test fun sendsReturnFalseBeforeOpenAndAfterClose() {
        conn = DeckConnection(
            OkHttpClient(), server.url("/ws").toString(), deviceId, "0.2.0", Screen(1, 1),
            Credentials.Paired(token), listener, { 5L },
        )
        assertFalse(conn!!.press("copy"))
        conn!!.connect()
        assertFalse(conn!!.ping())
        agentSocket = socketReady.poll(2, TimeUnit.SECONDS)
        conn!!.close()
        assertFalse(conn!!.release("copy"))
    }

    @Test(expected = IllegalStateException::class) fun connectTwiceThrows() {
        startPaired()
        conn!!.connect()
    }

    @Test fun nonceCIsSixteenBytes() {
        startPaired()
        val first = (Protocol.decodeClient(nextAgentSaw() as String) as Hello).nonceC
        assertEquals(16, B64.decode(first)!!.size)
    }
}
