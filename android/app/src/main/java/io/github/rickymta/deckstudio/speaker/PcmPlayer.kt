package io.github.rickymta.deckstudio.speaker

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioTrack
import android.os.Process
import android.os.SystemClock
import android.util.Log

/**
 * Plays 16-bit PCM on a thread of its own, from [start] until [close]. [onFailed] is called on
 * that thread when this phone cannot play the format.
 */
class PcmPlayer(
    private val sampleRate: Int,
    private val channels: Int,
    frameMs: Int,
    private val onFailed: () -> Unit,
) {
    private val channelMask = if (channels == 1) AudioFormat.CHANNEL_OUT_MONO else AudioFormat.CHANNEL_OUT_STEREO
    private val frameBytes = channels * 2
    private val bytesPerMs = sampleRate * frameBytes / 1000
    private val bufferBytes = maxOf(
        AudioTrack.getMinBufferSize(sampleRate, channelMask, AudioFormat.ENCODING_PCM_16BIT),
        BUFFER_MS * bytesPerMs,
    )
    private val queue = JitterQueue(frameMs, (bufferBytes / bytesPerMs).toLong(), SystemClock::elapsedRealtime)

    /** 0 silent to 1 full. */
    @Volatile var gain = 1f

    fun start() {
        Thread(::run, "speaker").start()
    }

    /** [message] is a decrypted sound message: its type byte, then the PCM. */
    fun offer(message: ByteArray) {
        val pcm = message.size - 1
        if (pcm > 0 && pcm % frameBytes == 0) queue.offer(message)
    }

    fun close() = queue.close()

    private fun run() {
        Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
        var track: AudioTrack? = null
        try {
            track = open()
            var applied = 1f
            val silence = ByteArray(bufferBytes)
            while (true) {
                val next = queue.take() ?: break
                if (gain != applied) {
                    applied = gain
                    track!!.setVolume(applied)
                }
                val written = if (next === JitterQueue.DRAINED) {
                    // Android holds back a part of its buffer until it is full: push the end out.
                    track!!.write(silence, 0, silence.size)
                } else {
                    track!!.write(next, 1, next.size - 1)
                }
                if (written < 0) {
                    Log.w(TAG, "AudioTrack.write: $written; opening it again")
                    track.release()
                    track = null
                    Thread.sleep(REOPEN_MS)
                    track = open()
                    applied = 1f
                }
            }
        } catch (e: RuntimeException) { // bad format, no free track, media server gone
            Log.w(TAG, "cannot play", e)
            onFailed()
        } finally {
            track?.release()
        }
    }

    private fun open(): AudioTrack {
        val attributes = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
            .build()
        val format = AudioFormat.Builder()
            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
            .setSampleRate(sampleRate)
            .setChannelMask(channelMask)
            .build()
        val track = AudioTrack(
            attributes, format, bufferBytes, AudioTrack.MODE_STREAM, AudioManager.AUDIO_SESSION_ID_GENERATE,
        )
        if (track.state != AudioTrack.STATE_INITIALIZED) {
            track.release()
            throw IllegalStateException("AudioTrack not initialized")
        }
        track.play()
        return track
    }

    private companion object {
        const val TAG = "PcmPlayer"
        const val BUFFER_MS = 40
        const val REOPEN_MS = 200L
    }
}
