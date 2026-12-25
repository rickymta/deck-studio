package io.github.rickymta.deckstudio.webcam

import java.nio.ByteBuffer

/**
 * Decides what of the encoder's output goes to the computer: when the network does not keep up,
 * pictures are dropped up to the next key frame, so the delay stays small. One thread.
 *
 * [queued] is how many bytes of what [send] took have not gone out yet.
 */
class PictureSender(
    private val clock: () -> Long,
    private val queued: () -> Long,
    private val send: (ByteArray) -> Boolean,
    private val askKeyFrame: () -> Unit,
) {
    private class Sent(val at: Long, val bytes: Int)

    /** What may still be waiting, oldest first. */
    private val waiting = ArrayDeque<Sent>()
    private var waitingBytes = 0L

    /** SPS and PPS of the running encoder. */
    var config = ByteArray(0)

    /** Of the next picture; announced in front of it when it changed. */
    var format: PictureFormat? = null
    private var announced: PictureFormat? = null

    private var dropping = true // a decoder can only start at a key frame
    private var asked = false
    private var lastKeyUs = 0L

    /** Another encoder starts: its first key frame does not continue what was sent. */
    fun restart() {
        config = ByteArray(0)
        dropping = true
        asked = false
    }

    fun picture(unit: ByteBuffer, key: Boolean, ptsUs: Long) {
        if (key) asked = false
        val late = waitingMs()
        if (late > MAX_WAIT_MS) dropping = true else if (key) dropping = false
        if (dropping) {
            if (late <= RESUME_MS) ask()
            return
        }
        if (key) lastKeyUs = ptsUs else if (ptsUs - lastKeyUs >= KEY_EVERY_US) ask()

        val message = WebcamProtocol.picture(key, ptsUs, if (key && !hasSps(unit)) config else NOTHING, unit)
        if (message.size > MAX_MESSAGE) {
            dropping = true
            return
        }
        val f = format
        if (f != null && f != announced && send(WebcamProtocol.format(f))) announced = f
        if (send(message)) {
            waiting.addLast(Sent(clock(), message.size))
            waitingBytes += message.size
        }
    }

    private fun ask() {
        if (asked) return
        asked = true
        askKeyFrame()
    }

    /** For how long the oldest picture that has not gone out completely has been waiting. */
    private fun waitingMs(): Long {
        val left = queued()
        while (waiting.isNotEmpty() && waitingBytes - waiting.first().bytes >= left) {
            waitingBytes -= waiting.removeFirst().bytes
        }
        return waiting.firstOrNull()?.let { clock() - it.at } ?: 0
    }

    companion object {
        const val MAX_WAIT_MS = 500L

        /** Dropping ends once this little waits: a key frame is asked for then. */
        const val RESUME_MS = 100L

        /** The computer wants one every 2 s, also from encoders that count pictures instead of time. */
        const val KEY_EVERY_US = 1_700_000L

        /** The computer refuses longer messages. */
        const val MAX_MESSAGE = 1 shl 20

        private val NOTHING = ByteArray(0)
        private const val NAL_SPS = 7
        private val NAL_PICTURE = 1..5

        /** Whether an SPS comes before the picture itself in this Annex B [unit]. */
        fun hasSps(unit: ByteBuffer): Boolean {
            var zeros = 0
            for (i in unit.position() until unit.limit() - 1) {
                val b = unit.get(i).toInt()
                if (b == 1 && zeros >= 2) {
                    val type = unit.get(i + 1).toInt() and 0x1f
                    if (type == NAL_SPS) return true
                    if (type in NAL_PICTURE) return false
                }
                zeros = if (b == 0) zeros + 1 else 0
            }
            return false
        }
    }
}
