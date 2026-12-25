package io.github.rickymta.deckstudio.pairing

import java.text.Normalizer

/** Links and addresses are plain ASCII; some keyboards turn what is typed into other letters. */
object TypedText {
    /** The first letter in [s] that cannot be in a link or an address, null if there is none. */
    fun foreignLetter(s: String): String? {
        val text = Normalizer.normalize(s, Normalizer.Form.NFC) // letter and accent may come apart
        var i = 0
        while (i < text.length) {
            val c = text.codePointAt(i)
            val end = i + Character.charCount(c)
            if (c > 0x7f && Character.isLetter(c)) return text.substring(i, end)
            if (Character.getType(c) == Character.NON_SPACING_MARK.toInt()) {
                return text.substring((i - 1).coerceAtLeast(0), end)
            }
            i = end
        }
        return null
    }
}
