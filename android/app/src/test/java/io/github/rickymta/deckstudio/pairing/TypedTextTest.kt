package io.github.rickymta.deckstudio.pairing

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TypedTextTest {
    @Test fun plainTextIsFine() {
        assertNull(TypedText.foreignLetter("deckstudio://pair?host=%5Bfd00%3A%3A1%5D&port=1&secret=aaddowas-_&fp=A"))
        assertNull(TypedText.foreignLetter(" 192.168.1.20:8787 "))
        assertNull(TypedText.foreignLetter(""))
    }

    @Test fun theFirstChangedLetterIsNamed() {
        assertEquals("â", TypedText.foreignLetter("deckstudio://pair?host=1.2.3.4&secret=xâđơá"))
        assertEquals("đ", TypedText.foreignLetter("đesktop.local"))
        assertEquals("ơ", TypedText.foreignLetter("windơs"))
    }

    @Test fun anAccentOfItsOwnIsNamedWithItsLetter() {
        assertEquals("ấ", TypedText.foreignLetter("xa\u0302\u0301"))
        assertEquals("q\u0301", TypedText.foreignLetter("xq\u0301"))
        assertEquals("\u0301", TypedText.foreignLetter("\u0301"))
    }

    /** These would otherwise pass: a host may have accents elsewhere, and any id is taken as it is. */
    @Test fun changedLettersAreFoundWhereTheLinkStillParses() {
        val secret = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc"
        for (link in listOf(
            "deckstudio://pair?host=máy.local&port=1&secret=$secret&fp=A",
            "deckstudio://pair?host=1.2.3.4&port=1&secret=$secret&fp=xâ",
        )) {
            assertEquals(false, PairingUri.parse(link) == null)
            assertEquals(false, TypedText.foreignLetter(link) == null)
        }
    }
}
