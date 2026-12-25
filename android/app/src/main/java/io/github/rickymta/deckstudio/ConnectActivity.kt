package io.github.rickymta.deckstudio

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Typeface
import android.os.Build
import android.os.Bundle
import android.view.View
import android.widget.Button
import android.widget.EditText
import android.widget.TextView
import android.widget.Toast
import io.github.rickymta.deckstudio.pairing.AgentStore
import io.github.rickymta.deckstudio.pairing.PairingUri
import io.github.rickymta.deckstudio.pairing.PrefsAgentStore
import io.github.rickymta.deckstudio.pairing.TypedText
import io.github.rickymta.deckstudio.webcam.Webcam

class ConnectActivity : Activity() {
    private lateinit var store: AgentStore

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_connect)
        store = PrefsAgentStore(getSharedPreferences(PrefsAgentStore.FILE, MODE_PRIVATE))

        val link = findViewById<EditText>(R.id.link)
        findViewById<Button>(R.id.scan).setOnClickListener { startScan() }
        findViewById<Button>(R.id.pair_link).setOnClickListener {
            val text = link.text.toString()
            when {
                hasForeignLetter(link, R.string.foreign_letter_link) -> Unit
                PairingUri.parse(text) == null -> link.error = getString(R.string.invalid_pairing_link)
                else -> startPairing(text.trim())
            }
        }
        findViewById<Button>(R.id.connect).setOnClickListener {
            startActivity(Intent(this, DeckActivity::class.java))
        }
        findViewById<Button>(R.id.pair_again).setOnClickListener {
            // Re-pairing replaces the stored agent only once pairing succeeds.
            findViewById<View>(R.id.paired).visibility = View.GONE
            findViewById<View>(R.id.unpaired).visibility = View.VISIBLE
        }
        val host = findViewById<EditText>(R.id.host)
        val port = findViewById<EditText>(R.id.port)
        // Their input type is the one for visible passwords, so that keyboards take every key as it is
        // (Vietnamese ones write "â" for "aa" otherwise, also in fields for links). It has another font.
        for (field in listOf(link, host)) field.typeface = Typeface.DEFAULT
        findViewById<Button>(R.id.edit_address).setOnClickListener {
            store.load()?.let {
                host.setText(it.host)
                port.setText(it.port.toString())
            }
            findViewById<View>(R.id.edit_box).visibility = View.VISIBLE
        }
        findViewById<Button>(R.id.save_address).setOnClickListener {
            if (hasForeignLetter(host, R.string.foreign_letter_host)) return@setOnClickListener
            when (val parsed = AgentAddress.parse(host.text.toString(), port.text.toString())) {
                is AgentAddress.Result.Ok -> {
                    store.updateAddress(parsed.host, parsed.port)
                    findViewById<View>(R.id.edit_box).visibility = View.GONE
                    refresh()
                }
                AgentAddress.Result.BadHost -> host.error = getString(R.string.error_host)
                AgentAddress.Result.BadPort -> port.error = getString(R.string.error_port)
            }
        }
    }

    /** Shows [message] at [field] if a letter in it cannot be right. */
    private fun hasForeignLetter(field: EditText, message: Int): Boolean {
        val letter = TypedText.foreignLetter(field.text.toString()) ?: return false
        field.requestFocus() // the text of an error only shows at the field in use
        field.error = getString(message, letter)
        return true
    }

    override fun onResume() {
        super.onResume()
        refresh()
    }

    private fun refresh() {
        val agent = store.load()
        findViewById<View>(R.id.paired).visibility = if (agent != null) View.VISIBLE else View.GONE
        findViewById<View>(R.id.unpaired).visibility = if (agent != null) View.GONE else View.VISIBLE
        if (agent != null) {
            findViewById<TextView>(R.id.agent_name).text =
                getString(R.string.paired_agent, agent.agentName ?: getString(R.string.unnamed_agent))
            findViewById<TextView>(R.id.agent_addr).text = "${agent.host}:${agent.port}"
        }
    }

    private fun startScan() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M &&
            checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED
        ) {
            requestPermissions(arrayOf(Manifest.permission.CAMERA), REQ_CAMERA)
            return
        }
        Webcam.stop() // the scanner needs the camera
        @Suppress("DEPRECATION") // startActivityForResult: no AndroidX Activity Result API available
        startActivityForResult(Intent(this, ScanActivity::class.java), REQ_SCAN)
    }

    override fun onRequestPermissionsResult(code: Int, permissions: Array<out String>, results: IntArray) {
        super.onRequestPermissionsResult(code, permissions, results)
        if (code != REQ_CAMERA) return
        if (results.firstOrNull() == PackageManager.PERMISSION_GRANTED) {
            startScan()
        } else {
            Toast.makeText(this, R.string.camera_permission_denied, Toast.LENGTH_LONG).show()
        }
    }

    @Suppress("DEPRECATION") // paired with startActivityForResult above
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != REQ_SCAN || resultCode != RESULT_OK) return
        val raw = data?.getStringExtra(ScanActivity.EXTRA_LINK).orEmpty()
        if (PairingUri.parse(raw) == null) {
            Toast.makeText(this, R.string.invalid_pairing_link, Toast.LENGTH_LONG).show()
        } else {
            startPairing(raw)
        }
    }

    // The pairing link travels in an explicit in-app intent extra (DeckActivity is not exported).
    private fun startPairing(link: String) {
        startActivity(Intent(this, DeckActivity::class.java).putExtra(DeckActivity.EXTRA_PAIRING, link))
    }

    private companion object {
        const val REQ_CAMERA = 1
        const val REQ_SCAN = 2
    }
}
