package io.github.rickymta.deckstudio.crypto

import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

private const val HMAC = "HmacSHA256"
private const val HASH_LEN = 32

fun hmacSha256(key: ByteArray, msg: ByteArray): ByteArray {
    // HMAC zero-pads the key, so an empty key is the same as 32 zero bytes; the JCA rejects
    // empty keys, hence the substitution (RFC 5869 §2.2: empty salt = HashLen zeros).
    val k = if (key.isEmpty()) ByteArray(HASH_LEN) else key
    val mac = Mac.getInstance(HMAC)
    mac.init(SecretKeySpec(k, HMAC))
    return mac.doFinal(msg)
}

/** HKDF-SHA256 (RFC 5869). An empty [salt] behaves as 32 zero bytes. */
fun hkdfSha256(ikm: ByteArray, salt: ByteArray, info: ByteArray, length: Int): ByteArray {
    require(length in 1..255 * HASH_LEN) { "bad HKDF length" }
    val prk = hmacSha256(salt, ikm)
    val out = ByteArray(length)
    var t = ByteArray(0)
    var pos = 0
    var i = 1
    while (pos < length) {
        t = hmacSha256(prk, t + info + byteArrayOf(i.toByte()))
        val n = minOf(t.size, length - pos)
        System.arraycopy(t, 0, out, pos, n)
        pos += n
        i++
    }
    return out
}
