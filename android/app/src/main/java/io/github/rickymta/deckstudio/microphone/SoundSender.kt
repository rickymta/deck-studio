package io.github.rickymta.deckstudio.microphone

/**
 * Passes the recorded frames on to the connection only as fast as the network takes them. What has
 * waited here for too long is dropped, oldest first: after a stall the computer hears what is said
 * now. One thread.
 *
 * [queued] is how many bytes of what [send] took have not gone out yet.
 */
class SoundSender(
    private val clock: () -> Long,
    private val queued: () -> Long,
    private val send: (ByteArray) -> Boolean,
) {
    private class Waiting(val since: Long, val message: ByteArray)

    private val waiting = ArrayDeque<Waiting>()
    private var announced = false

    fun frame(samples: ByteArray, ptsUs: Long) {
        val now = clock()
        waiting.addLast(Waiting(now, MicrophoneProtocol.sound(ptsUs, samples)))
        while (queued() <= ROOM_BYTES) {
            val next = waiting.firstOrNull() ?: return
            if (!announced) announced = send(MicrophoneProtocol.FORMAT)
            if (!announced || !send(next.message)) break
            waiting.removeFirst()
        }
        while (waiting.isNotEmpty() && now - waiting.first().since >= MAX_WAIT_MS) waiting.removeFirst()
    }

    companion object {
        /**
         * The computer allows 200 ms in all. The rest is for what cannot be taken back any more:
         * two frames in the connection and [SEND_BUFFER] in the system.
         */
        const val MAX_WAIT_MS = 80L
        const val SEND_BUFFER = 8 * 1024
        const val ROOM_BYTES = 1500L
    }
}
