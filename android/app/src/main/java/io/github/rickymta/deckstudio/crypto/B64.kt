package io.github.rickymta.deckstudio.crypto

import okio.ByteString.Companion.decodeBase64
import okio.ByteString.Companion.toByteString

/** base64url (RFC 4648 §5) without padding, as used for every byte string on the wire. */
object B64 {
    fun encode(b: ByteArray): String = b.toByteString().base64Url().trimEnd('=')

    /** Returns null for anything that is not unpadded base64url. */
    fun decode(s: String): ByteArray? {
        if (s.isEmpty() || s.any { it !in ALPHABET }) return null
        if (s.length % 4 == 1) return null
        return s.decodeBase64()?.toByteArray()
    }

    private const val ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
}
