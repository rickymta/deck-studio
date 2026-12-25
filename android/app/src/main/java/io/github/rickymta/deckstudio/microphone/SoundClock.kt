package io.github.rickymta.deckstudio.microphone

/**
 * When each frame was recorded, in µs. Android hands the frames over late and in bursts, so they
 * are counted; the system's clock only corrects the count, when sound was lost or when the
 * microphone's own clock runs a little faster or slower.
 */
class SoundClock(private val frameUs: Long) {
    private var next: Long? = null
    private var seen = 0

    /** The least a frame of the current window came after its counted time; negative: before it. */
    private var late = Long.MAX_VALUE

    /** How far the count is ahead. Taken back in small steps, so that the time never runs backwards. */
    private var ahead = 0L

    /** Of the frame that has just been read completely, at [nowUs]. */
    fun next(nowUs: Long): Long {
        val taken = nowUs - frameUs
        val pts = next ?: taken
        late = minOf(late, taken - (pts - ahead))
        val back = minOf(ahead, frameUs / 2)
        ahead -= back
        var step = frameUs - back
        if (++seen == WINDOW) {
            ahead -= late
            if (ahead < 0) {
                step -= ahead
                ahead = 0
            }
            seen = 0
            late = Long.MAX_VALUE
        }
        next = pts + step
        return pts
    }

    private companion object {
        const val WINDOW = 50
    }
}
