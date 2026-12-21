package io.github.rickymta.deckstudio

import android.app.Activity
import android.content.Intent
import android.graphics.Color
import android.hardware.Camera
import android.os.Bundle
import android.view.Gravity
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.TextView
import android.widget.Toast
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import io.github.rickymta.deckstudio.pairing.PairingUri
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Scans a pairing QR with the legacy camera API. `android.hardware.Camera` is deprecated but it is
 * the only camera API on API 21 without AndroidX (camera2 needs far more plumbing, CameraX is
 * AndroidX), hence the file-wide suppression. Returns the raw link via [EXTRA_LINK].
 */
@Suppress("DEPRECATION")
class ScanActivity : Activity(), SurfaceHolder.Callback, Camera.PreviewCallback {
    private lateinit var surface: SurfaceView
    private var camera: Camera? = null
    private var previewW = 0
    private var previewH = 0
    private val decoder = Executors.newSingleThreadExecutor()
    private val decoding = AtomicBoolean(false)
    private val done = AtomicBoolean(false)
    private val reader = QRCodeReader()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val root = FrameLayout(this)
        root.setBackgroundColor(Color.BLACK)
        surface = SurfaceView(this)
        root.addView(
            surface,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT),
        )
        root.addView(
            TextView(this).apply {
                setText(R.string.scan_hint)
                setTextColor(Color.WHITE)
                setBackgroundColor(0x99000000.toInt())
                gravity = Gravity.CENTER
                setPadding(24, 24, 24, 24)
            },
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM,
            ),
        )
        setContentView(root)
        surface.holder.addCallback(this)
    }

    override fun onResume() {
        super.onResume()
        if (surface.holder.surface?.isValid == true) startCamera(surface.holder)
    }

    override fun onPause() {
        stopCamera()
        super.onPause()
    }

    override fun onDestroy() {
        decoder.shutdownNow()
        super.onDestroy()
    }

    override fun surfaceCreated(holder: SurfaceHolder) = startCamera(holder)
    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) = Unit
    override fun surfaceDestroyed(holder: SurfaceHolder) = stopCamera()

    private fun startCamera(holder: SurfaceHolder) {
        if (camera != null || done.get()) return
        val cam = try {
            Camera.open()
        } catch (_: RuntimeException) {
            null
        }
        if (cam == null) {
            fail(R.string.no_camera)
            return
        }
        try {
            val params = cam.parameters
            val size = params.supportedPreviewSizes?.minByOrNull { kotlin.math.abs(it.width * it.height - TARGET_PIXELS) }
            if (size != null) params.setPreviewSize(size.width, size.height)
            if (params.supportedFocusModes?.contains(Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE) == true) {
                params.focusMode = Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE
            }
            cam.parameters = params
            previewW = cam.parameters.previewSize.width
            previewH = cam.parameters.previewSize.height
            cam.setDisplayOrientation(PORTRAIT_ROTATION)
            cam.setPreviewDisplay(holder)
            cam.setPreviewCallback(this)
            cam.startPreview()
            camera = cam
        } catch (_: Exception) {
            cam.release()
            fail(R.string.no_camera)
        }
    }

    private fun stopCamera() {
        camera?.let {
            it.setPreviewCallback(null)
            try {
                it.stopPreview()
            } catch (_: RuntimeException) {
                // already stopped
            }
            it.release()
        }
        camera = null
    }

    @Suppress("OVERRIDE_DEPRECATION") // Camera.PreviewCallback follows the deprecated Camera class
    override fun onPreviewFrame(data: ByteArray, cam: Camera) {
        // At most one frame is decoded at a time; frames arriving meanwhile are dropped.
        if (done.get() || !decoding.compareAndSet(false, true)) return
        val w = previewW
        val h = previewH
        try {
            decoder.execute {
                try {
                    decode(data, w, h)
                } finally {
                    decoding.set(false)
                }
            }
        } catch (_: java.util.concurrent.RejectedExecutionException) {
            decoding.set(false)
        }
    }

    private fun decode(data: ByteArray, w: Int, h: Int) {
        if (w <= 0 || h <= 0 || data.size < w * h * 3 / 2) return // frame/size mismatch: drop it
        val text = try {
            // The sensor image is landscape; zxing's QR detector is rotation-invariant, so no rotation.
            val src = PlanarYUVLuminanceSource(data, w, h, 0, 0, w, h, false)
            reader.decode(BinaryBitmap(HybridBinarizer(src)), mapOf(DecodeHintType.TRY_HARDER to true)).text
        } catch (_: ReaderException) {
            return
        } catch (_: RuntimeException) {
            return // e.g. IllegalArgumentException from a bad crop: never kill the process, drop the frame
        } finally {
            reader.reset()
        }
        if (PairingUri.parse(text) == null) return // not ours: keep scanning
        if (!done.compareAndSet(false, true)) return
        runOnUiThread {
            setResult(RESULT_OK, Intent().putExtra(EXTRA_LINK, text))
            finish()
        }
    }

    private fun fail(msg: Int) {
        if (!done.compareAndSet(false, true)) return
        Toast.makeText(this, msg, Toast.LENGTH_LONG).show()
        setResult(RESULT_CANCELED)
        finish()
    }

    companion object {
        const val EXTRA_LINK = "link"
        private const val TARGET_PIXELS = 1280 * 720
        private const val PORTRAIT_ROTATION = 90 // activity is locked to portrait
    }
}
