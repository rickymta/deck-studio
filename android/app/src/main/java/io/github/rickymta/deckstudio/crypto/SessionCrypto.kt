package io.github.rickymta.deckstudio.crypto

import java.nio.ByteBuffer
import java.security.GeneralSecurityException
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/** Byte-exact counterpart of `deckstudio-core::crypto` (see protocol/PROTOCOL.md, v2). */
object SessionCrypto {
    private val random = SecureRandom()

    fun pairProof(secret: ByteArray, deviceId: String, nonce: ByteArray): ByteArray =
        hmacSha256(secret, deviceId.toByteArray(Charsets.UTF_8) + nonce)

    fun deriveToken(secret: ByteArray, deviceId: String): ByteArray =
        hkdfSha256(secret, ByteArray(0), "deckstudio/v2/token/$deviceId".toByteArray(Charsets.UTF_8), 32)

    fun authMac(token: ByteArray, nonceC: ByteArray, nonceS: ByteArray): ByteArray =
        hmacSha256(token, nonceC + nonceS)

    /** Returns (c2s, s2c). */
    fun sessionKeys(token: ByteArray, nonceC: ByteArray, nonceS: ByteArray): Pair<ByteArray, ByteArray> {
        val salt = nonceC + nonceS
        return hkdfSha256(token, salt, "deckstudio/v2/c2s".toByteArray(Charsets.UTF_8), 32) to
            hkdfSha256(token, salt, "deckstudio/v2/s2c".toByteArray(Charsets.UTF_8), 32)
    }

    fun randomBytes(n: Int): ByteArray = ByteArray(n).also { random.nextBytes(it) }
}

/**
 * One direction of the encrypted phase: AES-256-GCM, nonce = 4 zero bytes ‖ u64 BE counter,
 * AAD = "deckstudio/v2", wire = ciphertext ‖ 16-byte tag. The counter only advances on success.
 */
class FrameCipher(key: ByteArray) {
    private val keySpec = SecretKeySpec(key, "AES")
    private var counter = 0L

    init {
        require(key.size == 32) { "key must be 32 bytes" }
    }

    private fun nonce(c: Long): ByteArray = ByteBuffer.allocate(12).putInt(0).putLong(c).array()

    private fun cipher(mode: Int, c: Long): Cipher =
        Cipher.getInstance("AES/GCM/NoPadding").apply {
            init(mode, keySpec, GCMParameterSpec(128, nonce(c)))
            updateAAD(AAD)
        }

    @Synchronized
    fun seal(plain: ByteArray): ByteArray {
        val out = cipher(Cipher.ENCRYPT_MODE, counter).doFinal(plain)
        counter++
        return out
    }

    /** Null on any failure (bad tag, short frame, wrong/replayed counter); the counter stays put. */
    @Synchronized
    fun open(frame: ByteArray): ByteArray? {
        if (frame.size < 16) return null
        return try {
            val plain = cipher(Cipher.DECRYPT_MODE, counter).doFinal(frame)
            counter++
            plain
        } catch (_: GeneralSecurityException) {
            null
        }
    }

    private companion object {
        val AAD = "deckstudio/v2".toByteArray(Charsets.UTF_8)
    }
}
