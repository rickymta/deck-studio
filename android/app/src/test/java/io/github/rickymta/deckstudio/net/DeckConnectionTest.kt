package io.github.rickymta.deckstudio.net

import io.github.rickymta.deckstudio.protocol.Hello
import io.github.rickymta.deckstudio.protocol.Layout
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
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

class DeckConnectionTest {
    private lateinit var server: MockWebServer
    private val received = LinkedBlockingQueue<String>()
    private val events = LinkedBlockingQueue<String>()
    @Volatile private var serverSocket: WebSocket? = null
    private val socketReady = LinkedBlockingQueue<WebSocket>()
    @Volatile private var conn: DeckConnection? = null

    private val hello = Hello(Protocol.VERSION, "dev-1", "0.1.0", Screen(1080, 1920))

    private val listener = object : DeckConnection.Listener {
        override fun onWelcome(m: Welcome) { events.add("welcome:${m.agentName}") }
        override fun onLayout(m: Layout) { events.add("layout:${m.buttons.size}") }
        override fun onLatency(ms: Long) { events.add("latency:$ms") }
        override fun onServerError(code: String, message: String) { events.add("error:$code:$message") }
        override fun onClosed(reason: String) { events.add("closed:$reason") }
    }

    @Before fun setUp() {
        server = MockWebServer()
        server.enqueue(
            MockResponse().withWebSocketUpgrade(object : WebSocketListener() {
                override fun onOpen(webSocket: WebSocket, response: Response) { socketReady.add(webSocket) }
                override fun onMessage(webSocket: WebSocket, text: String) { received.add(text) }
                override fun onClosing(webSocket: WebSocket, code: Int, reason: String) { webSocket.close(code, reason) }
            }),
        )
        server.start()
    }

    @After fun tearDown() {
        conn?.close()
        serverSocket?.close(1000, "done")
        server.shutdown()
    }

    private fun fixture(name: String) = javaClass.classLoader!!.getResource(name)!!.readText().trim()

    private fun start(clock: () -> Long = { 0L }): WebSocket {
        conn = DeckConnection(OkHttpClient(), server.url("/ws").toString(), hello, listener, clock)
        conn!!.connect()
        serverSocket = socketReady.poll(2, TimeUnit.SECONDS)
        return assertNotNull("server never saw the websocket open", serverSocket).let { serverSocket!! }
    }

    private fun nextReceived(): String =
        received.poll(2, TimeUnit.SECONDS).also { assertNotNull("no message received within 2 s", it) }!!
    private fun nextEvent(): String =
        events.poll(2, TimeUnit.SECONDS).also { assertNotNull("no listener event within 2 s", it) }!!

    @Test fun sendsHelloFirst() {
        start()
        val first = Protocol.decodeClient(nextReceived())
        assertTrue(first is Hello)
        assertEquals(1, (first as Hello).protocol)
    }

    @Test fun deliversWelcomeAndLayout() {
        val s = start()
        s.send(fixture("server.welcome.json"))
        s.send(fixture("server.layout.json"))
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertEquals("layout:2", nextEvent())
    }

    @Test fun pressAndReleaseSendButtonId() {
        start()
        nextReceived() // hello
        conn!!.press("copy")
        conn!!.release("copy")
        assertEquals("""{"type":"press","buttonId":"copy"}""", nextReceived())
        assertEquals("""{"type":"release","buttonId":"copy"}""", nextReceived())
    }

    @Test fun pongReportsRoundTrip() {
        val times = ArrayDeque(listOf(1000L, 1037L))
        val s = start { times.removeFirst() }
        nextReceived() // hello
        conn!!.ping()
        assertEquals("""{"type":"ping","t":1000}""", nextReceived())
        s.send("""{"type":"pong","t":1000}""")
        assertEquals("latency:37", nextEvent())
    }

    @Test fun unknownTypeIsIgnored() {
        val s = start()
        s.send("""{"type":"future"}""")
        s.send(fixture("server.welcome.json"))
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertNull(events.poll(200, TimeUnit.MILLISECONDS))
    }

    @Test fun serverErrorIsForwarded() {
        val s = start()
        s.send(fixture("server.error.json"))
        assertEquals("error:unknownButton:No button 'abc'", nextEvent())
    }

    @Test fun serverCloseReportsClosedOnce() {
        val s = start()
        s.close(1000, "bye")
        assertEquals("closed:bye", nextEvent())
        assertNull(events.poll(500, TimeUnit.MILLISECONDS))
    }

    @Test fun serverCloseWithoutReasonIsReportedSensibly() {
        val s = start()
        s.close(1001, null)
        assertEquals("closed:closed by agent (1001)", nextEvent())
        assertNull(events.poll(500, TimeUnit.MILLISECONDS))
    }

    @Test fun clientCloseReportsClosedOnce() {
        start()
        conn!!.close()
        assertTrue(nextEvent().startsWith("closed:"))
        assertNull(events.poll(500, TimeUnit.MILLISECONDS))
    }

    @Test fun abruptDropReportsClosedOnce() {
        start()
        server.shutdown()
        assertTrue(nextEvent().startsWith("closed:"))
        assertNull(events.poll(500, TimeUnit.MILLISECONDS))
    }

    @Test fun helloIsFirstEvenIfSendsAreAttemptedBeforeOpen() {
        conn = DeckConnection(OkHttpClient(), server.url("/ws").toString(), hello, listener, { 5L })
        conn!!.connect()
        conn!!.ping()
        conn!!.press("copy")
        serverSocket = socketReady.poll(2, TimeUnit.SECONDS)
        assertTrue(Protocol.decodeClient(nextReceived()) is Hello)
    }

    @Test fun sendsReturnFalseBeforeOpenAndAfterClose() {
        conn = DeckConnection(OkHttpClient(), server.url("/ws").toString(), hello, listener, { 5L })
        assertFalse(conn!!.press("copy"))
        conn!!.connect()
        serverSocket = socketReady.poll(2, TimeUnit.SECONDS)
        conn!!.close()
        nextEvent()
        assertFalse(conn!!.release("copy"))
    }

    @Test(expected = IllegalStateException::class) fun connectTwiceThrows() {
        start()
        conn!!.connect()
    }
}
