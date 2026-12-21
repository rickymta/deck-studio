package io.github.rickymta.deckstudio.crypto

import java.io.File
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class SessionCryptoTest {
    private fun hex(s: String) = ByteArray(s.length / 2) { s.substring(it * 2, it * 2 + 2).toInt(16).toByte() }
    private fun hexOf(b: ByteArray) = b.joinToString("") { "%02x".format(it) }

    @Test fun hkdfMatchesRfc5869Case1() {
        val okm = hkdfSha256(
            ikm = ByteArray(22) { 0x0b },
            salt = hex("000102030405060708090a0b0c"),
            info = hex("f0f1f2f3f4f5f6f7f8f9"),
            length = 42,
        )
        assertEquals(
            "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865",
            hexOf(okm),
        )
    }

    @Test fun hkdfEmptySaltEqualsThirtyTwoZeroBytes() {
        val a = hkdfSha256(ByteArray(32) { 7 }, ByteArray(0), "i".toByteArray(), 32)
        val b = hkdfSha256(ByteArray(32) { 7 }, ByteArray(32), "i".toByteArray(), 32)
        assertArrayEquals(a, b)
    }

    @Test fun hmacMatchesRfc4231Case2() {
        val mac = hmacSha256("Jefe".toByteArray(), "what do ya want for nothing?".toByteArray())
        assertEquals("5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843", hexOf(mac))
    }

    @Test fun sharedVectorsMatch() {
        val text = File("../../protocol/fixtures/crypto.vectors.json").readText()
        val root = Json.parseToJsonElement(text).jsonObject
        val i = root["inputs"]!!.jsonObject
        val o = root["outputs"]!!.jsonObject
        fun inp(k: String) = B64.decode(i[k]!!.jsonPrimitive.content)!!
        fun out(k: String) = o[k]!!.jsonPrimitive.content
        val deviceId = i["deviceId"]!!.jsonPrimitive.content
        val secret = inp("secret")
        val token = SessionCrypto.deriveToken(secret, deviceId)
        assertEquals(out("proof"), B64.encode(SessionCrypto.pairProof(secret, deviceId, inp("pairNonce"))))
        assertEquals(out("token"), B64.encode(token))
        assertEquals(out("mac"), B64.encode(SessionCrypto.authMac(token, inp("nonceC"), inp("nonceS"))))
        val (c2s, s2c) = SessionCrypto.sessionKeys(token, inp("nonceC"), inp("nonceS"))
        assertEquals(out("c2sKey"), B64.encode(c2s))
        assertEquals(out("s2cKey"), B64.encode(s2c))

        // Rust-produced frames decrypt; our own sealing reproduces them byte for byte.
        val frames = root["frames"]!!.jsonArray.map { it as JsonObject }
        for (dir in listOf("c2s" to c2s, "s2c" to s2c)) {
            val opener = FrameCipher(dir.second)
            val sealer = FrameCipher(dir.second)
            for (f in frames.filter { it["dir"]!!.jsonPrimitive.content == dir.first }) {
                val wire = B64.decode(f["frame"]!!.jsonPrimitive.content)!!
                val plain = f["plaintext"]!!.jsonPrimitive.content
                assertEquals(plain, String(opener.open(wire)!!, Charsets.UTF_8))
                assertEquals(f["frame"]!!.jsonPrimitive.content, B64.encode(sealer.seal(plain.toByteArray())))
            }
        }
    }

    @Test fun frameCipherRejectsReplayAndTamper() {
        val key = ByteArray(32) { it.toByte() }
        val tx = FrameCipher(key)
        val rx = FrameCipher(key)
        val f0 = tx.seal("a".toByteArray())
        val f1 = tx.seal("b".toByteArray())
        assertEquals(17, f0.size) // 1 byte + 16-byte tag
        assertNull(rx.open(f1)) // out of order
        assertEquals("a", String(rx.open(f0)!!))
        assertNull(rx.open(f0)) // replay
        val bad = f1.clone().also { it[0] = (it[0].toInt() xor 1).toByte() }
        assertNull(rx.open(bad)) // tampered
        assertNull(rx.open(ByteArray(5))) // too short
        assertEquals("b", String(rx.open(f1)!!)) // failures did not advance the counter
    }

    @Test fun b64IsUrlSafeWithoutPadding() {
        val bytes = byteArrayOf(0xfb.toByte(), 0xff.toByte(), 0xfe.toByte(), 0x01)
        val s = B64.encode(bytes)
        assertEquals("-__-AQ", s)
        assertFalse(s.contains('='))
        assertArrayEquals(bytes, B64.decode(s))
        assertNotNull(B64.decode("AQID"))
        assertNull(B64.decode("-__-AQ=="))
        assertNull(B64.decode("a+b/"))
        assertNull(B64.decode("A"))
    }
}
