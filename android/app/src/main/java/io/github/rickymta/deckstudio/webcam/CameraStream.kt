package io.github.rickymta.deckstudio.webcam

import android.annotation.SuppressLint
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.util.Log
import android.util.Range
import android.view.Surface
import java.io.IOException

/**
 * One camera drawing straight into the input surface of an H.264 encoder, whose output goes to
 * [sender]. Used once. Everything runs on [handler]'s thread, the callbacks too.
 */
class CameraStream(
    private val manager: CameraManager,
    private val settings: CameraSettings,
    private var held: Int,
    private val handler: Handler,
    private val sender: PictureSender,
    /** The camera that is about to run; not the one asked for on a phone without that. */
    private val onCamera: (Facing, canFlip: Boolean) -> Unit,
    private val onProblem: (WebcamProblem) -> Unit,
) {
    private var closed = false
    private var codec: MediaCodec? = null
    private var surface: Surface? = null
    private var camera: CameraDevice? = null
    private var sensor = 0
    private var fpsRange: IntRange? = null
    private var continuousFocus = false

    private val noPicture = Runnable { fail(WebcamProblem.CAMERA, "no picture") }

    fun start() = guarded {
        val all = cameras(manager)
        val (facing, id) = all.entries.find { it.key == settings.facing } ?: all.entries.firstOrNull()
            ?: return@guarded fail(WebcamProblem.CAMERA, "no camera")
        val about = manager.getCameraCharacteristics(id)
        sensor = about[CameraCharacteristics.SENSOR_ORIENTATION] ?: 0
        continuousFocus = about[CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES]
            ?.contains(CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_VIDEO) == true

        // On API 21 the callbacks come on the thread that creates the codec: this one.
        val codec = MediaCodec.createEncoderByType(MIME).also { this.codec = it }
        val can = codec.codecInfo.getCapabilitiesForType(MIME)
        val video = can.videoCapabilities ?: return@guarded fail(WebcamProblem.CAMERA, "no video encoder")
        val size = CameraChoice.size(
            about[CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP]
                ?.getOutputSizes(MediaCodec::class.java).orEmpty()
                .filter { video.isSizeSupported(it.width, it.height) }
                .map { PictureSize(it.width, it.height) },
            settings.width, settings.height,
        ) ?: return@guarded fail(WebcamProblem.CAMERA, "no size that camera and encoder share")
        fpsRange = CameraChoice.fps(
            about[CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES].orEmpty().map { it.lower..it.upper },
            settings.fps,
        )
        val fps = fpsRange?.let(CameraChoice::perSecond) ?: settings.fps

        sender.restart()
        sender.format = PictureFormat(
            size.width, size.height, fps, CameraChoice.rotation(sensor, held, facing), facing,
        )
        configure(codec, can, size, fps)
        surface = codec.createInputSurface()
        codec.start()
        onCamera(facing, all.size > 1)
        handler.postDelayed(noPicture, FIRST_PICTURE_MS)
        @SuppressLint("MissingPermission") // WebcamService checked; without it: SecurityException
        manager.openCamera(id, device, handler)
    }

    private fun configure(codec: MediaCodec, can: MediaCodecInfo.CodecCapabilities, size: PictureSize, fps: Int) {
        try {
            codec.setCallback(encoded)
            codec.configure(format(can, size, fps, live = true), null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        } catch (e: IllegalStateException) {
            Log.w(TAG, "encoder refuses the live options", e)
            codec.reset()
            codec.setCallback(encoded)
            codec.configure(format(can, size, fps, live = false), null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        }
    }

    /** [live] adds what keeps the delay small and steady; not every encoder takes all of it. */
    private fun format(can: MediaCodecInfo.CodecCapabilities, size: PictureSize, fps: Int, live: Boolean) =
        MediaFormat.createVideoFormat(MIME, size.width, size.height).apply {
            setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface)
            setInteger(MediaFormat.KEY_BIT_RATE, can.videoCapabilities?.bitrateRange?.clamp(settings.bitrate) ?: settings.bitrate)
            setInteger(MediaFormat.KEY_FRAME_RATE, fps)
            setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 2)
            if (!live) return@apply
            val cbr = MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_CBR
            if (can.encoderCapabilities?.isBitrateModeSupported(cbr) == true) setInteger(MediaFormat.KEY_BITRATE_MODE, cbr)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) setInteger(MediaFormat.KEY_PRIORITY, 0) // real time
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) setInteger(MediaFormat.KEY_LATENCY, 1)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) setInteger(MediaFormat.KEY_MAX_B_FRAMES, 0)
        }

    fun turned(held: Int) {
        this.held = held
        sender.format = sender.format?.let { it.copy(rotation = CameraChoice.rotation(sensor, held, it.facing)) }
    }

    fun askKeyFrame() = parameter(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0)

    fun setBitrate(bitrate: Int) = parameter(MediaCodec.PARAMETER_KEY_VIDEO_BITRATE, bitrate)

    private fun parameter(key: String, value: Int) = guarded {
        if (!closed) codec?.setParameters(Bundle().apply { putInt(key, value) })
    }

    fun close() {
        if (closed) return
        closed = true
        handler.removeCallbacks(noPicture)
        // The camera first: it draws into the encoder's surface.
        camera?.close()
        try {
            codec?.stop()
        } catch (_: IllegalStateException) {
            // it had failed or never ran
        }
        codec?.release()
        surface?.release()
    }

    private fun fail(problem: WebcamProblem, why: String, e: Exception? = null) {
        if (closed) return
        Log.w(TAG, "camera stopped: $why", e)
        close()
        onProblem(problem)
    }

    /** Camera and encoder throw all kinds of things when they are taken away or broken. */
    private fun guarded(action: () -> Unit) {
        try {
            action()
        } catch (e: CameraAccessException) {
            val taken = e.reason == CameraAccessException.CAMERA_IN_USE ||
                e.reason == CameraAccessException.MAX_CAMERAS_IN_USE
            val banned = e.reason == CameraAccessException.CAMERA_DISABLED
            fail(if (taken) WebcamProblem.TAKEN else if (banned) WebcamProblem.NO_PERMISSION else WebcamProblem.CAMERA, "camera", e)
        } catch (e: SecurityException) {
            fail(WebcamProblem.NO_PERMISSION, "permission", e)
        } catch (e: IOException) {
            fail(WebcamProblem.CAMERA, "encoder", e)
        } catch (e: IllegalArgumentException) {
            fail(WebcamProblem.CAMERA, "argument", e)
        } catch (e: IllegalStateException) { // also MediaCodec.CodecException
            fail(WebcamProblem.CAMERA, "state", e)
        }
    }

    private val device = object : CameraDevice.StateCallback() {
        @Suppress("DEPRECATION") // createCaptureSession(List…): the only one below API 28
        override fun onOpened(camera: CameraDevice) {
            if (closed) return camera.close()
            this@CameraStream.camera = camera
            guarded { camera.createCaptureSession(listOf(surface), session, handler) }
        }

        /** Another app with a higher claim has it now. */
        override fun onDisconnected(camera: CameraDevice) {
            camera.close()
            fail(WebcamProblem.TAKEN, "disconnected")
        }

        override fun onError(camera: CameraDevice, error: Int) {
            camera.close()
            val problem = when (error) {
                ERROR_CAMERA_IN_USE, ERROR_MAX_CAMERAS_IN_USE -> WebcamProblem.TAKEN
                ERROR_CAMERA_DISABLED -> WebcamProblem.NO_PERMISSION
                else -> WebcamProblem.CAMERA
            }
            fail(problem, "camera error $error")
        }
    }

    private val session = object : CameraCaptureSession.StateCallback() {
        override fun onConfigured(session: CameraCaptureSession) {
            if (closed) return
            guarded {
                val request = session.device.createCaptureRequest(CameraDevice.TEMPLATE_RECORD)
                surface?.let(request::addTarget)
                fpsRange?.let { request.set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, Range(it.first, it.last)) }
                if (continuousFocus) {
                    request.set(CaptureRequest.CONTROL_AF_MODE, CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_VIDEO)
                }
                // It holds pictures back to look ahead.
                request.set(
                    CaptureRequest.CONTROL_VIDEO_STABILIZATION_MODE,
                    CameraMetadata.CONTROL_VIDEO_STABILIZATION_MODE_OFF,
                )
                session.setRepeatingRequest(request.build(), null, handler)
            }
        }

        override fun onConfigureFailed(session: CameraCaptureSession) = fail(WebcamProblem.CAMERA, "session refused")
    }

    private val encoded = object : MediaCodec.Callback() {
        override fun onInputBufferAvailable(codec: MediaCodec, index: Int) = Unit // the input is the surface

        override fun onOutputBufferAvailable(codec: MediaCodec, index: Int, info: MediaCodec.BufferInfo) {
            if (closed) return
            guarded {
                val unit = codec.getOutputBuffer(index)
                if (unit != null && info.size > 0) {
                    unit.limit(info.offset + info.size).position(info.offset)
                    if (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) {
                        sender.config = ByteArray(info.size).also(unit::get)
                    } else {
                        handler.removeCallbacks(noPicture)
                        val key = info.flags and MediaCodec.BUFFER_FLAG_KEY_FRAME != 0
                        sender.picture(unit, key, info.presentationTimeUs)
                    }
                }
                codec.releaseOutputBuffer(index, false)
            }
        }

        override fun onOutputFormatChanged(codec: MediaCodec, format: MediaFormat) {
            val sps = format.getByteBuffer("csd-0") ?: return
            val pps = format.getByteBuffer("csd-1") ?: return
            sender.config = ByteArray(sps.remaining() + pps.remaining()).also {
                val n = sps.remaining()
                sps.duplicate().get(it, 0, n)
                pps.duplicate().get(it, n, it.size - n)
            }
        }

        override fun onError(codec: MediaCodec, e: MediaCodec.CodecException) = fail(WebcamProblem.CAMERA, "encoder", e)
    }

    companion object {
        private const val TAG = "CameraStream"
        private const val MIME = MediaFormat.MIMETYPE_VIDEO_AVC

        /** From opening the camera to its first encoded picture, at most. */
        private const val FIRST_PICTURE_MS = 6000L

        /** The main camera of each side; one plugged in counts as a back camera. */
        fun cameras(manager: CameraManager): Map<Facing, String> {
            val found = LinkedHashMap<Facing, String>()
            for (id in manager.cameraIdList) {
                val side = manager.getCameraCharacteristics(id)[CameraCharacteristics.LENS_FACING]
                val facing = if (side == CameraMetadata.LENS_FACING_FRONT) Facing.FRONT else Facing.BACK
                if (facing !in found) found[facing] = id
            }
            return found
        }
    }
}
