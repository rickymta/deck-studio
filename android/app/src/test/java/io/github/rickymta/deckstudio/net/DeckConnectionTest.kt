package io.github.rickymta.deckstudio.net

import io.github.rickymta.deckstudio.crypto.B64
import io.github.rickymta.deckstudio.crypto.FrameCipher
import io.github.rickymta.deckstudio.crypto.SessionCrypto
import io.github.rickymta.deckstudio.protocol.Agenda
import io.github.rickymta.deckstudio.protocol.Auth
import io.github.rickymta.deckstudio.protocol.Stats
import io.github.rickymta.deckstudio.protocol.Challenge
import io.github.rickymta.deckstudio.protocol.Hello
import io.github.rickymta.deckstudio.protocol.Layout
import io.github.rickymta.deckstudio.protocol.Media
import io.github.rickymta.deckstudio.protocol.Panel
import io.github.rickymta.deckstudio.protocol.PluginMessage
import io.github.rickymta.deckstudio.protocol.Plugins
import io.github.rickymta.deckstudio.protocol.Procs
import io.github.rickymta.deckstudio.protocol.Paired
import io.github.rickymta.deckstudio.protocol.Protocol
import io.github.rickymta.deckstudio.protocol.Screen
import io.github.rickymta.deckstudio.protocol.SpeakerFormat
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

    /** What the fake agent does when it receives `pair`; true = reply `paired`. */
    @Volatile private var pairBehavior: (WebSocket) -> Boolean = { true }
    @Volatile private var forceAuthFailed = false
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
        override fun onPanel(m: Panel) { events.add("panel:${m.pages.size}") }
        override fun onProcs(m: Procs) { events.add("procs:${m.byCpu[0].name}:${m.byMem[0].name}") }
        override fun onMedia(m: Media) { events.add("media:${m.none}:${m.title}") }
        override fun onStats(m: Stats) { events.add("stats:${m.cpu.name}:${m.gpu}") }
        override fun onAgenda(m: Agenda) { events.add("agenda:${m.todos.size}") }
        override fun onState(m: io.github.rickymta.deckstudio.protocol.State) { events.add("state:${m.buttons.size}") }
        override fun onSpeaker(m: SpeakerFormat) { events.add("speaker:${m.sampleRate}:${m.channels}:${m.frameMs}") }
        override fun onSpeakerStart() { events.add("speakerStart") }
        override fun onSpeakerStop() { events.add("speakerStop") }
        override fun onData(message: ByteArray) { events.add("data:${message.toList()}") }
        override fun onPlugins(m: Plugins) { events.add("plugins:${m.ids}") }
        override fun onPluginMessage(m: PluginMessage) { events.add("pluginMessage:${m.plugin}:${m.data}") }
        override fun onIcon(m: io.github.rickymta.deckstudio.protocol.Icon) { events.add("icon:${m.hash}:${m.png}") }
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
                    if (pairBehavior(webSocket)) webSocket.send(Protocol.encodeServer(Paired(agentId)))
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
                    if (macOk != true || forceAuthFailed) {
                        // Like the Rust agent: plaintext error, then close; no welcome.
                        webSocket.send("""{"type":"error","code":"authFailed","message":"Authentication failed"}""")
                        webSocket.close(1008, "auth failed")
                        return
                    }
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

    private fun fixture(name: String) =
        java.io.File(javaClass.classLoader!!.getResource(name)!!.toURI()).readText()

    @Test fun stats_and_agenda_reach_listener() {
        startPaired()
        nextAgentSaw(); nextAgentSaw()
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertEquals("layout:0", nextEvent())
        agentSocket!!.send(sealS2c(fixture("server.stats-nulls.json")))
        agentSocket!!.send(sealS2c(fixture("server.agenda.json")))
        assertEquals("stats:Generic CPU:null", nextEvent())
        assertEquals("agenda:3", nextEvent())
    }

    @Test fun panel_procs_and_media_reach_listener() {
        startPaired()
        nextAgentSaw(); nextAgentSaw()
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertEquals("layout:0", nextEvent())
        for (name in listOf("server.panel.json", "server.procs.json", "server.media.json", "server.mediaNone.json")) {
            agentSocket!!.send(sealS2c(fixture(name)))
        }
        assertEquals("panel:2", nextEvent())
        assertEquals("procs:code.exe:chrome.exe", nextEvent())
        assertEquals("media:false:Northern Lights", nextEvent())
        assertEquals("media:true:", nextEvent())
    }

    @Test fun mediaCmd_and_procs_subscribe_are_encrypted_binary() {
        startPaired()
        nextAgentSaw(); nextAgentSaw()
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertTrue(conn!!.subscribe(stats = true, procs = true))
        assertTrue(conn!!.mediaCmd("playPause"))
        assertEquals(fixtureCompact("client.subscribe.json"), String(nextAgentSaw() as ByteArray))
        assertEquals(fixtureCompact("client.mediaCmd.json"), String(nextAgentSaw() as ByteArray))
        assertTrue(conn!!.deckPage("office"))
        assertTrue(conn!!.deckPage(null))
        assertEquals(fixtureCompact("client.deckPage.json"), String(nextAgentSaw() as ByteArray))
        assertEquals("""{"type":"deckPage"}""", String(nextAgentSaw() as ByteArray))
    }

    @Test fun cancel_subscribe_todoSet_are_encrypted_binary() {
        startPaired()
        nextAgentSaw(); nextAgentSaw()
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertTrue(conn!!.cancel("copy"))
        assertTrue(conn!!.subscribe(true))
        assertTrue(conn!!.todoSet("a1b2c3", true))
        assertEquals("""{"type":"cancel","buttonId":"copy"}""", String(nextAgentSaw() as ByteArray))
        assertEquals("""{"type":"subscribe","stats":true}""", String(nextAgentSaw() as ByteArray))
        assertEquals("""{"type":"todoSet","id":"a1b2c3","done":true}""", String(nextAgentSaw() as ByteArray))
    }

    @Test fun battery_is_encrypted_binary() {
        startPaired()
        nextAgentSaw(); nextAgentSaw()
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertTrue(conn!!.battery(18, false))
        assertEquals("""{"type":"battery","pct":18,"charging":false}""", String(nextAgentSaw() as ByteArray))
    }

    @Test fun press_release_cancel_carry_pageId_and_iconGet_is_sent() {
        startPaired()
        nextAgentSaw(); nextAgentSaw()
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertTrue(conn!!.press("copy", "main"))
        assertTrue(conn!!.release("copy", "main"))
        assertTrue(conn!!.cancel("copy", "main"))
        assertTrue(conn!!.iconGet("0123456789abcdef"))
        assertEquals(fixtureCompact("client.press.json"), String(nextAgentSaw() as ByteArray))
        assertEquals(fixtureCompact("client.release.json"), String(nextAgentSaw() as ByteArray))
        assertEquals(fixtureCompact("client.cancel.json"), String(nextAgentSaw() as ByteArray))
        assertEquals(fixtureCompact("client.iconGet.json"), String(nextAgentSaw() as ByteArray))
    }

    @Test fun setLevelEncodesPageId() {
        startPaired()
        nextAgentSaw(); nextAgentSaw()
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertTrue(conn!!.setLevel("vol", "main", 35))
        assertTrue(conn!!.setLevel("vol", null, 7))
        assertEquals(fixtureCompact("client.setLevel.json"), String(nextAgentSaw() as ByteArray))
        assertEquals("""{"type":"setLevel","buttonId":"vol","value":7}""", String(nextAgentSaw() as ByteArray))
    }

    @Test fun state_reaches_listener() {
        startPaired()
        nextAgentSaw(); nextAgentSaw()
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertEquals("layout:0", nextEvent())
        agentSocket!!.send(sealS2c(fixture("server.state.json")))
        assertEquals("state:3", nextEvent())
    }

    @Test fun icon_reaches_listener() {
        startPaired()
        nextAgentSaw(); nextAgentSaw()
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertEquals("layout:0", nextEvent())
        agentSocket!!.send(sealS2c(fixture("server.icon.json")))
        assertEquals("icon:0123456789abcdef:iVBORw0KGgo", nextEvent())
    }

    private fun fixtureCompact(name: String) =
        kotlinx.serialization.json.Json.parseToJsonElement(fixture(name)).toString()

    @Test fun unknown_encrypted_type_is_ignored() {
        startPaired()
        nextAgentSaw(); nextAgentSaw()
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertEquals("layout:0", nextEvent())
        agentSocket!!.send(sealS2c("""{"type":"futureThing","x":1}"""))
        agentSocket!!.send(sealS2c(fixture("server.agenda.json")))
        assertEquals("agenda:3", nextEvent()) // connection survived, no close
        assertTrue(conn!!.ping())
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
        pairBehavior = { ws ->
            ws.send("""{"type":"error","code":"pairingFailed","message":"Pairing failed"}""")
            ws.close(1008, "pairing failed")
            false
        }
        start(Credentials.Pairing(secret, "Pixel 7"))
        assertEquals("rejected:pairingFailed", nextEvent())
        assertTrue(nextEvent().startsWith("closed:"))
        assertNoMoreEvents()
        assertTrue(Protocol.decodeClient(nextAgentSaw() as String) is io.github.rickymta.deckstudio.protocol.Pair)
        assertNull("hello must not follow a rejected pair", agentSaw.poll(300, TimeUnit.MILLISECONDS))
        assertFalse("onPaired must not be called", "paired" in eventLog)
    }

    @Test fun auth_failed_reports_auth_rejected() {
        forceAuthFailed = true
        startPaired()
        assertEquals("rejected:authFailed", nextEvent())
        assertTrue(nextEvent().startsWith("closed:"))
        assertNoMoreEvents()
    }

    @Test fun wrong_token_reports_auth_failed_not_protocol_violation() {
        start(Credentials.Paired(ByteArray(32) { 0x55 })) // a token the agent does not accept
        assertEquals("rejected:authFailed", nextEvent())
        val closed = nextEvent()
        assertTrue(closed, closed.startsWith("closed:") && !closed.contains("protocol violation"))
        assertNoMoreEvents()
        assertEquals(false, macOk)
    }

    @Test fun challenge_with_short_nonce_is_a_protocol_violation() {
        nonceS = ByteArray(8) { 1 }
        startPaired()
        assertEquals("closed:protocol violation", nextEvent())
        assertNoMoreEvents()
        assertEquals(null, macOk) // no auth was ever sent
    }

    @Test fun challenge_with_long_nonce_is_a_protocol_violation() {
        nonceS = ByteArray(17) { 1 }
        startPaired()
        assertEquals("closed:protocol violation", nextEvent())
        assertNoMoreEvents()
        assertEquals(null, macOk)
    }

    @Test fun frames_after_violation_reach_no_listener_callback() {
        afterAuth = { ws ->
            ws.send(sealS2c(Protocol.encodeServer(Welcome("DESKTOP-DEV", "0.2.0", agentId))))
            ws.send("""{"type":"pong","t":1}""") // violation
            // A genuine, valid encrypted frame right behind it.
            ws.send(sealS2c("""{"type":"layout","pageId":"main","rows":1,"cols":1,"buttons":[]}"""))
        }
        startPaired()
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertEquals("closed:protocol violation", nextEvent())
        assertNoMoreEvents()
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
        assertFalse(conn!!.battery(18, false))
        assertFalse(conn!!.sendData(byteArrayOf(1, 7)))
        assertNull(agentSaw.poll(300, TimeUnit.MILLISECONDS))
    }

    @Test fun soundAndItsMessagesReachTheListener() {
        afterAuth = { ws ->
            ws.send(sealS2c(Protocol.encodeServer(Welcome("PC", "0.2.0", agentId))))
            ws.send(sealS2c("""{"type":"speakerStart"}"""))
            ws.send(sealS2c("""{"type":"speaker","sampleRate":48000,"channels":2,"frameMs":10}"""))
            ws.send(s2c!!.seal(byteArrayOf(1, 5, 0, -5, -1)).toByteString())
            ws.send(sealS2c("""{"type":"speakerStop"}"""))
        }
        startPaired()
        assertEquals("welcome:PC", nextEvent())
        assertEquals("speakerStart", nextEvent())
        assertEquals("speaker:48000:2:10", nextEvent())
        assertEquals("data:[1, 5, 0, -5, -1]", nextEvent())
        assertEquals("speakerStop", nextEvent())
    }

    @Test fun pluginsAndTheirMessagesReachTheListener() {
        afterAuth = { ws ->
            ws.send(sealS2c(Protocol.encodeServer(Welcome("PC", "0.2.0", agentId))))
            ws.send(sealS2c("""{"type":"plugins","ids":["obs","webcam"]}"""))
            ws.send(sealS2c("""{"type":"pluginMessage","plugin":"webcam","data":{"type":"start"}}"""))
        }
        startPaired()
        assertEquals("welcome:PC", nextEvent())
        assertEquals("plugins:[obs, webcam]", nextEvent())
        assertEquals("""pluginMessage:webcam:{"type":"start"}""", nextEvent())
    }

    @Test fun pluginDataGoesOutAsItIs() {
        startPaired()
        nextAgentSaw() // hello
        nextAgentSaw() // auth
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertTrue(conn!!.sendData(byteArrayOf(1, 7, 8)))
        assertEquals(listOf<Byte>(1, 7, 8), (nextAgentSaw() as ByteArray).toList())
    }

    @Test fun soundBeforeTheWelcomeIsAViolation() {
        afterAuth = { ws -> ws.send(s2c!!.seal(byteArrayOf(1, 5, 0)).toByteString()) }
        startPaired()
        assertEquals("closed:protocol violation", nextEvent())
        assertNoMoreEvents()
    }

    @Test fun anAgentWithoutTheAddressIsToldApart() {
        val old = MockWebServer()
        old.enqueue(MockResponse().setResponseCode(404))
        conn = DeckConnection(
            OkHttpClient(), old.url("/audio").toString(), deviceId, "0.2.0", Screen(1, 1),
            Credentials.Paired(token), listener, { 0L },
        )
        conn!!.connect()
        assertEquals("closed:${DeckConnection.NO_ENDPOINT}", nextEvent())
        old.shutdown()
    }

    @Test fun abortReportsClosedOnceAtOnce() {
        startPaired()
        assertEquals("welcome:DESKTOP-DEV", nextEvent())
        assertEquals("layout:0", nextEvent())
        conn!!.abort()
        assertTrue(nextEvent().startsWith("closed:"))
        assertNoMoreEvents()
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
