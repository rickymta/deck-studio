package io.github.rickymta.deckstudio

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.widget.Button
import android.widget.EditText

class ConnectActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_connect)
        val prefs = getSharedPreferences(Prefs.NAME, MODE_PRIVATE)
        val host = findViewById<EditText>(R.id.host)
        val port = findViewById<EditText>(R.id.port)
        host.setText(prefs.getString(Prefs.HOST, ""))
        port.setText(prefs.getString(Prefs.PORT, DEFAULT_PORT))
        findViewById<Button>(R.id.connect).setOnClickListener {
            val parsed = AgentAddress.parse(host.text.toString(), port.text.toString())
            val (h, p) = when (parsed) {
                is AgentAddress.Result.Ok -> parsed.host to parsed.port
                AgentAddress.Result.BadHost -> {
                    host.error = getString(R.string.error_host)
                    return@setOnClickListener
                }
                AgentAddress.Result.BadPort -> {
                    port.error = getString(R.string.error_port)
                    return@setOnClickListener
                }
            }
            host.setText(h)
            port.setText(p.toString())
            prefs.edit().putString(Prefs.HOST, h).putString(Prefs.PORT, p.toString()).apply()
            startActivity(
                Intent(this, DeckActivity::class.java)
                    .putExtra(DeckActivity.EXTRA_HOST, h)
                    .putExtra(DeckActivity.EXTRA_PORT, p),
            )
        }
    }

    private companion object {
        const val DEFAULT_PORT = "8787"
    }
}
