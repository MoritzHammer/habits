package org.moritzhammer.habits

import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

data class HabitState(val id: Long, val title: String, val label: String, val open: Boolean)

/** Spricht mit /api/hook des Habits-Servers (Schlüssel hbt_..., nur lesen und abhaken). */
object Api {
    /** Alle Habits von heute mit Zustand. Wirft bei Netz- oder Schlüsselfehlern. */
    fun habitsToday(url: String, token: String): List<HabitState> {
        if (!url.startsWith("https://")) throw IllegalStateException("Die Adresse muss mit https:// beginnen.")
        if (token.isBlank()) throw IllegalStateException("Der Schlüssel fehlt.")
        val conn = URL("$url/api/hook").openConnection() as HttpURLConnection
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
                HabitState(o.getLong("id"), o.getString("title"), o.optString("label", o.getString("title")), o.getBoolean("open"))
            }
        } finally {
            conn.disconnect()
        }
    }
}
