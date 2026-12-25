package io.github.rickymta.deckstudio.microphone

import android.Manifest
import io.github.rickymta.deckstudio.capture.CaptureControl

/** The phone as the computer's microphone. */
object Microphone : CaptureControl<MicrophoneStatus>(
    MicrophoneStatus.OFF, MicrophoneService::class.java, Manifest.permission.RECORD_AUDIO, 9, MicrophoneService.CHANNEL,
    "Allow the microphone for DeckStudio in Android's settings",
)
