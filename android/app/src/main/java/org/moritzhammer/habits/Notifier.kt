package org.moritzhammer.habits

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import java.time.LocalDate
import java.time.LocalTime

/** Eigene Benachrichtigungen: normale Habit-Erinnerungen mit "Erledigt" und die hartnäckige Strafe. */
object Notifier {
    private const val CH_REMIND = "remind"
    private const val CH_NAG = "nag"
    private const val NAG_UNTIL_HOUR = 22
    private val firedToday = HashSet<String>()
    private var firedDay: LocalDate? = null
    private val lastNag = HashMap<String, Long>()

    private fun manager(c: Context) = c.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager

    fun allowed(c: Context) = Build.VERSION.SDK_INT < 33 || c.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

    private fun channels(c: Context) {
        val m = manager(c)
        m.createNotificationChannel(NotificationChannel(CH_REMIND, "Erinnerungen", NotificationManager.IMPORTANCE_HIGH))
        m.createNotificationChannel(NotificationChannel(CH_NAG, "Hartnäckige Erinnerung (Strafe)", NotificationManager.IMPORTANCE_HIGH))
    }

    /** Wird vom Sperrdienst alle 15 Sekunden gerufen. */
    fun tick(c: Context) {
        if (!allowed(c)) return
        channels(c)
        val today = LocalDate.now()
        if (firedDay != today) {
            firedToday.clear()
            firedDay = today
        }
        val now = LocalTime.now()
        val nowMin = now.hour * 60 + now.minute
        val habits = Guard.habits
        if (habits.isEmpty()) return

        // Erledigte Habits räumen ihre Benachrichtigung weg.
        habits.filter { !it.open }.forEach { manager(c).cancel(idOf("r", it.id)); manager(c).cancel(idOf("n", it.id)) }

        // 1. Normale Erinnerungen: zur Zeit des Habits, einmal pro Zeit und Tag, höchstens 3 Stunden zu spät.
        val dayBit = 1 shl (today.dayOfWeek.value - 1)
        for (h in habits) {
            if (!h.open || h.via == "calendar" || h.remindDays and dayBit == 0) continue
            for (t in h.remindTimes) {
                val tMin = t.substring(0, 2).toInt() * 60 + t.substring(3, 5).toInt()
                val key = "${h.id}@$t"
                if (nowMin < tMin || nowMin - tMin > 180 || key in firedToday) continue
                firedToday.add(key)
                post(c, CH_REMIND, idOf("r", h.id), h, "Noch offen heute", withDone = h.kind != "count")
            }
        }

        // 2. Hartnäckige Erinnerung als Strafe.
        val rules = Guard.active(c, Mode.NAG)
        val activeIds = rules.map { it.habitId }.toSet()
        habits.filter { it.id !in activeIds }.forEach { manager(c).cancel(idOf("n", it.id)) }
        if (now.hour >= NAG_UNTIL_HOUR) return
        val tickNow = System.currentTimeMillis()
        for (r in rules) {
            if (tickNow - (lastNag[r.id] ?: 0L) < r.param * 60_000L) continue
            lastNag[r.id] = tickNow
            val h = habits.firstOrNull { it.id == r.habitId } ?: continue
            post(c, CH_NAG, idOf("n", h.id), h, "Strafe: Ich nerve, bis du es erledigt hast.", withDone = h.kind != "count")
        }
    }

    private fun idOf(kind: String, habitId: Long) = (kind + habitId).hashCode()

    private fun post(c: Context, channel: String, id: Int, h: HabitState, text: String, withDone: Boolean) {
        val open = PendingIntent.getActivity(c, id, Intent(c, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val b = Notification.Builder(c, channel)
            .setSmallIcon(R.drawable.ic_stat)
            .setContentTitle(h.title)
            .setContentText(text)
            .setContentIntent(open)
            .setAutoCancel(true)
        if (withDone) {
            val done = PendingIntent.getBroadcast(
                c, id, Intent(c, DoneReceiver::class.java).putExtra("habit", h.id).putExtra("nid", id),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            b.addAction(Notification.Action.Builder(null, "Erledigt", done).build())
        }
        manager(c).notify(id, b.build())
    }
}

/** Knopf "Erledigt" in der Benachrichtigung. */
class DoneReceiver : BroadcastReceiver() {
    override fun onReceive(c: Context, i: Intent) {
        val habit = i.getLongExtra("habit", -1)
        val nid = i.getIntExtra("nid", 0)
        val app = c.applicationContext
        val pending = goAsync()
        Thread {
            try {
                Api.check(Store.url(app), Store.token(app), habit)
                (app.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).cancel(nid)
                Guard.refresh(app, force = true)
            } catch (e: Exception) {
                android.os.Handler(android.os.Looper.getMainLooper()).post {
                    android.widget.Toast.makeText(app, e.message ?: "Abhaken fehlgeschlagen.", android.widget.Toast.LENGTH_LONG).show()
                }
            } finally {
                pending.finish()
            }
        }.start()
    }
}
