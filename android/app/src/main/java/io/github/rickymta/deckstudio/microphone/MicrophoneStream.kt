package io.github.rickymta.deckstudio.microphone

import android.annotation.SuppressLint
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaRecorder
import android.media.audiofx.AcousticEchoCanceler
import android.media.audiofx.AudioEffect
import android.media.audiofx.NoiseSuppressor
import android.os.Build
import android.os.Process
import android.util.Log
import io.github.rickymta.deckstudio.microphone.MicrophoneProtocol.FRAME_BYTES
import io.github.rickymta.deckstudio.microphone.MicrophoneProtocol.FRAME_MS
import io.github.rickymta.deckstudio.microphone.MicrophoneProtocol.SAMPLE_RATE

/**
 * Records until [close] and hands every frame to [sender]. [run] blocks its thread for that long;
 * [onProblem] is called there.
 */
class MicrophoneStream(
    private val audio: AudioManager,
    private val sender: SoundSender,
    /** May change while it runs. */
    @Volatile var noiseSuppression: Boolean,
    private val onProblem: (MicrophoneProblem) -> Unit,
) : Runnable {
    @Volatile private var closed = false
    @Volatile private var record: AudioRecord? = null

    fun close() {
        closed = true
        try {
            record?.stop() // ends a read that waits
        } catch (_: IllegalStateException) { // already released
        }
    }

    override fun run() {
        val before = Process.getThreadPriority(Process.myTid())
        Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
        try {
            var problem: MicrophoneProblem? = null
            while (!closed && problem == null) problem = record(noiseSuppression)
            if (!closed) problem?.let(onProblem)
        } catch (e: RuntimeException) { // no such format, no free input, media server gone
            Log.w(TAG, "cannot record", e)
            if (!closed) onProblem(MicrophoneProblem.MICROPHONE)
        } finally {
            Process.setThreadPriority(before)
        }
    }

    /** Until [close], a change of [noiseSuppression] (both null) or a problem. */
    private fun record(suppress: Boolean): MicrophoneProblem? {
        val record = open(suppress)
        val effects = ArrayList<AudioEffect>()
        try {
            this.record = record
            effects += effects(record.audioSessionId, suppress)
            record.startRecording()
            // Before Android 10 the first app to record keeps the microphone.
            if (record.recordingState != AudioRecord.RECORDSTATE_RECORDING) return MicrophoneProblem.TAKEN
            return read(record, suppress)
        } finally {
            this.record = null
            effects.forEach(AudioEffect::release)
            record.release()
        }
    }

    private fun read(record: AudioRecord, suppress: Boolean): MicrophoneProblem? {
        val clock = SoundClock(FRAME_MS * 1000L)
        var frames = 0
        var taken = 0
        while (true) {
            val frame = ByteArray(FRAME_BYTES)
            var have = 0
            while (have < FRAME_BYTES) {
                val n = record.read(frame, have, FRAME_BYTES - have)
                if (closed) return null
                if (n <= 0) {
                    Log.w(TAG, "AudioRecord.read: $n")
                    return MicrophoneProblem.MICROPHONE
                }
                have += n
            }
            sender.frame(frame, clock.next(System.nanoTime() / 1000))
            if (noiseSuppression != suppress) return null
            if (++frames % CHECK_EVERY == 0) {
                // Twice, so that a moment in between does not count.
                taken = if (isTaken(record)) taken + 1 else 0
                if (taken == 2) return MicrophoneProblem.TAKEN
            }
        }
    }

    /** A call, or another app that Android gives the microphone to: from here on there is only silence. */
    private fun isTaken(record: AudioRecord): Boolean {
        val mode = audio.mode
        if (mode == AudioManager.MODE_IN_CALL || mode == AudioManager.MODE_IN_COMMUNICATION) return true
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q &&
            record.activeRecordingConfiguration?.isClientSilenced == true
    }

    /**
     * The source for calls is the one that phones clean of echo and noise; without noise suppression
     * the plain one, which leaves the sound as it is.
     */
    private fun open(suppress: Boolean): AudioRecord =
        (if (suppress) open(MediaRecorder.AudioSource.VOICE_COMMUNICATION) else null)
            ?: open(MediaRecorder.AudioSource.MIC)
            ?: throw IllegalStateException("AudioRecord not initialized")

    @SuppressLint("MissingPermission") // MicrophoneService does not start without it
    private fun open(source: Int): AudioRecord? {
        val channel = AudioFormat.CHANNEL_IN_MONO
        val encoding = AudioFormat.ENCODING_PCM_16BIT
        val bytes = maxOf(AudioRecord.getMinBufferSize(SAMPLE_RATE, channel, encoding), BUFFER_MS / FRAME_MS * FRAME_BYTES)
        val record = AudioRecord(source, SAMPLE_RATE, channel, encoding, bytes)
        if (record.state == AudioRecord.STATE_INITIALIZED) return record
        record.release()
        return null
    }

    /** What this phone has: the computer's sound may come out of its speaker right next to the microphone. */
    private fun effects(session: Int, suppress: Boolean): List<AudioEffect> = listOfNotNull(
        effect(true) { if (AcousticEchoCanceler.isAvailable()) AcousticEchoCanceler.create(session) else null },
        effect(suppress) { if (NoiseSuppressor.isAvailable()) NoiseSuppressor.create(session) else null },
    )

    private fun effect(on: Boolean, create: () -> AudioEffect?): AudioEffect? = try {
        create()?.also {
            it.enabled = on
            Log.i(TAG, "${it.descriptor.name}: ${it.enabled}")
        }
    } catch (e: RuntimeException) { // sound without it is better than none
        Log.w(TAG, "no effect", e)
        null
    }

    private companion object {
        const val TAG = "MicrophoneStream"

        /** Room for a moment in which the thread does not run. */
        const val BUFFER_MS = 100

        /** Frames: every half second. */
        const val CHECK_EVERY = 50
    }
}
