package io.github.rickymta.deckstudio.slides

/** What the phone-battery chip on the stats slide shows; pure so thresholds are testable. */
object BatteryChip {
    enum class Role { GREEN, YELLOW, RED }

    data class Model(val pct: Int, val text: String, val role: Role, val bolt: Boolean)

    fun of(level: Int, charging: Boolean): Model {
        val pct = level.coerceIn(0, 100)
        val role = when {
            pct >= 20 -> Role.GREEN
            pct >= 10 -> Role.YELLOW
            else -> Role.RED
        }
        return Model(pct, "$pct%", role, charging)
    }

    fun color(role: Role): Int = when (role) {
        Role.GREEN -> DashTheme.TEMP_OK
        Role.YELLOW -> DashTheme.TEMP_WARM
        Role.RED -> DashTheme.TEMP_HOT
    }
}
