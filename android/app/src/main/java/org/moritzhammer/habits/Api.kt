package org.moritzhammer.habits

import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

data class HabitState(
    val id: Long, val title: String, val label: String, val open: Boolean,
    val kind: String = "", val remindTimes: List<String> = emptyList(), val remindDays: Int = 127, val via: String = "all",
)

/** Spricht mit /api/hook des Habits-Servers (Schlüssel hbt_..., nur lesen und abhaken). */
object Api {
    /** Alle Habits von heute mit Zustand. Wirft bei Netz- oder Schlüsselfehlern. */
    fun habitsToday(url: String, token: String, date: String? = null): List<HabitState> {
        if (!url.startsWith("https://")) throw IllegalStateException("Die Adresse muss mit https:// beginnen.")
        if (token.isBlank()) throw IllegalStateException("Der Schlüssel fehlt.")
        val conn = URL(if (date == null) "$url/api/hook" else "$url/api/hook?date=$date").openConnection() as HttpURLConnection
        try {
            conn.connectTimeout = 8000
            conn.readTimeout = 8000
            conn.setRequestProperty("Authorization", "Bearer $token")
            conn.setRequestProperty("Accept", "application/json")
            val code = conn.responseCode
            if (code == 401) throw IllegalStateException("Der Schlüssel ist ungültig.")
            if (code !in 200..299) throw IllegalStateException("Der Server antwortet mit $code.")
            val body = conn.inputStream.bufferedReader().use { it.readText() }
            val arr = JSONObject(body).getJSONArray("habits")
            return List(arr.length()) {
                val o = arr.getJSONObject(it)
                val times = (listOf(o.optString("reminder_time", "")) + o.optString("reminder_extra", "").split(',')).map { t -> t.trim() }.filter { t -> Regex("\\d\\d:\\d\\d").matches(t) }.distinct()
                HabitState(
                    o.getLong("id"), o.getString("title"), o.optString("label", o.getString("title")), o.getBoolean("open"),
                    o.optString("kind"), times, o.optInt("reminder_days", 127), o.optString("remind_via", "all"),
                )
            }
        } finally {
            conn.disconnect()
        }
    }

    /** Hakt ein Habit für heute ab ("Erledigt" in der Benachrichtigung). */
    fun check(url: String, token: String, habitId: Long) {
        val conn = URL("$url/api/hook").openConnection() as HttpURLConnection
        try {
            conn.requestMethod = "POST"
            conn.connectTimeout = 8000
            conn.readTimeout = 8000
            conn.doOutput = true
            conn.setRequestProperty("Authorization", "Bearer $token")
            conn.setRequestProperty("Content-Type", "application/json")
            conn.outputStream.use { it.write("""{"habit":$habitId,"done":true}""".toByteArray()) }
            val code = conn.responseCode
            if (code !in 200..299) throw IllegalStateException(if (code == 400) "Dieses Habit lässt sich nicht so abhaken." else "Der Server antwortet mit $code.")
        } finally {
            conn.disconnect()
        }
    }
}
