package org.moritzhammer.habits

import android.content.Context
import android.content.SharedPreferences
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate

/** Art der Strafe, solange das Habit offen ist. */
enum class Mode(val key: String, val label: String) {
    BLOCK("block", "Komplett sperren"),
    WAIT("wait", "Bremse: erst warten, dann 5 Minuten frei"),
    BUDGET("budget", "Zeitlimit pro Tag");

    companion object {
        fun of(key: String) = entries.firstOrNull { it.key == key } ?: BLOCK
    }
}

/**
 * Eine Strafregel: Solange [habitId] heute offen ist (und es nach [fromMinutes] Uhr ist),
 * gilt [mode] für alle [packages]. [param] ist die Wartezeit in Sekunden (WAIT) oder das Limit in Minuten (BUDGET).
 */
data class Rule(
    val id: String,
    val habitId: Long,
    val habitTitle: String,
    val mode: Mode,
    val param: Int,
    val fromMinutes: Int,
    val packages: List<String>,
) {
    fun toJson() = JSONObject()
        .put("id", id).put("habitId", habitId).put("habitTitle", habitTitle)
        .put("mode", mode.key).put("param", param).put("from", fromMinutes)
        .put("packages", JSONArray(packages))

    fun describe(): String {
        val what = when (mode) {
            Mode.BLOCK -> "gesperrt"
            Mode.WAIT -> "${param} s Wartezeit"
            Mode.BUDGET -> "${param} Min pro Tag"
        }
        val from = if (fromMinutes > 0) " ab %02d:%02d".format(fromMinutes / 60, fromMinutes % 60) else ""
        return "$habitTitle offen: ${packages.size} Apps $what$from"
    }

    companion object {
        fun fromJson(o: JSONObject): Rule {
            val p = o.getJSONArray("packages")
            return Rule(
                o.getString("id"), o.getLong("habitId"), o.optString("habitTitle"),
                Mode.of(o.optString("mode")), o.optInt("param"), o.optInt("from"),
                List(p.length()) { p.getString(it) },
            )
        }
    }
}

/** Alles, was die App speichert: Verbindung, Regeln, Tagesnutzung. Liegt nur auf dem Gerät. */
object Store {
    private fun prefs(c: Context): SharedPreferences = c.applicationContext.getSharedPreferences("habits", Context.MODE_PRIVATE)

    fun url(c: Context): String = prefs(c).getString("url", "") ?: ""
    fun token(c: Context): String = prefs(c).getString("token", "") ?: ""

    fun saveConnection(c: Context, url: String, token: String) {
        prefs(c).edit().putString("url", url.trim().trimEnd('/')).putString("token", token.trim()).apply()
    }

    fun rules(c: Context): List<Rule> {
        val raw = prefs(c).getString("rules", "[]") ?: "[]"
        return try {
            val a = JSONArray(raw)
            List(a.length()) { Rule.fromJson(a.getJSONObject(it)) }
        } catch (e: Exception) {
            emptyList()
        }
    }

    fun saveRules(c: Context, rules: List<Rule>) {
        val a = JSONArray()
        rules.forEach { a.put(it.toJson()) }
        prefs(c).edit().putString("rules", a.toString()).apply()
    }

    /** Heutige Vordergrundzeit einer App in Millisekunden (nur für Zeitlimits). */
    fun usageMs(c: Context, pkg: String): Long = prefs(c).getLong("use_${LocalDate.now()}_$pkg", 0L)

    fun addUsage(c: Context, pkg: String, ms: Long) {
        if (ms <= 0) return
        val key = "use_${LocalDate.now()}_$pkg"
        val p = prefs(c)
        val e = p.edit().putLong(key, p.getLong(key, 0L) + ms)
        // Alte Tage aufräumen.
        val today = "use_${LocalDate.now()}_"
        p.all.keys.filter { it.startsWith("use_") && !it.startsWith(today) }.forEach { e.remove(it) }
        e.apply()
    }
}
