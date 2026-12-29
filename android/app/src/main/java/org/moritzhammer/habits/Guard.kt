package org.moritzhammer.habits

import android.content.Context
import android.os.SystemClock
import java.time.LocalDate
import java.time.LocalTime

/** Was mit einer App gerade passieren soll. */
sealed class Verdict {
    data object Allow : Verdict()
    data class Block(val rule: Rule, val reason: String) : Verdict()
    data class Wait(val rule: Rule, val seconds: Int) : Verdict()
}

/**
 * Hält den Zustand der Habits (offen oder erledigt) und entscheidet über Apps.
 * Grundsatz: Ist der Zustand unbekannt (kein Netz, noch nie geladen), wird nichts gesperrt.
 */
object Guard {
    private const val FRESH_MS = 60_000L
    private val open = HashMap<Long, Boolean>()
    @Volatile var habits: List<HabitState> = emptyList()
        private set
    private var loadedAt = 0L
    private var loading = false
    private val passes = HashMap<String, Long>()

    @Volatile var lastError: String? = null
        private set

    @Synchronized
    fun isOpen(habitId: Long): Boolean? = open[habitId]

    @Synchronized
    fun ageMs(): Long = if (loadedAt == 0L) Long.MAX_VALUE else SystemClock.elapsedRealtime() - loadedAt

    /** Lädt den Zustand im Hintergrund neu, höchstens einmal pro Minute, außer mit [force]. */
    fun refresh(c: Context, force: Boolean = false, done: (() -> Unit)? = null) {
        val app = c.applicationContext
        synchronized(this) {
            if (loading || (!force && ageMs() < FRESH_MS)) {
                return
            }
            loading = true
        }
        Thread {
            try {
                val list = Api.habitsToday(Store.url(app), Store.token(app))
                synchronized(this) {
                    open.clear()
                    list.forEach { open[it.id] = it.open }
                    habits = list
                    loadedAt = SystemClock.elapsedRealtime()
                }
                lastError = null
                settle(app)
            } catch (e: Exception) {
                lastError = e.message ?: e.javaClass.simpleName
            } finally {
                synchronized(this) { loading = false }
                done?.invoke()
            }
        }.start()
    }

    /** Rechnet verpasste Tage seit der letzten Abrechnung in die Döner-Kasse ein (höchstens 7 Tage zurück). */
    private fun settle(c: Context) {
        val today = LocalDate.now()
        val yesterday = today.minusDays(1)
        val last = Store.settledDay(c)
        if (last == null) {
            Store.setSettled(c, yesterday)
            return
        }
        val fees = Store.rules(c).filter { it.mode == Mode.FEE }
        var day = maxOf(last.plusDays(1), today.minusDays(7))
        while (!day.isAfter(yesterday)) {
            val rules = fees.filter { it.since <= day.toEpochDay() }
            if (rules.isNotEmpty()) {
                val list = try {
                    Api.habitsToday(Store.url(c), Store.token(c), day.toString())
                } catch (e: Exception) {
                    return
                }
                rules.forEach { r ->
                    if (list.firstOrNull { it.id == r.habitId }?.open == true) Store.addFine(c, day, r.habitTitle, r.param)
                }
            }
            Store.setSettled(c, day)
            day = day.plusDays(1)
        }
    }

    /** Regeln einer Art, die jetzt gelten (Habit offen, Uhrzeit erreicht). */
    fun active(c: Context, mode: Mode): List<Rule> {
        val now = LocalTime.now().let { it.hour * 60 + it.minute }
        return Store.rules(c).filter { it.mode == mode && it.fromMinutes <= now && isOpen(it.habitId) == true }
    }

    /** Kurzzeitig freigeben (nach der Wartezeit). */
    @Synchronized
    fun pass(pkg: String, minutes: Int) {
        passes[pkg] = SystemClock.elapsedRealtime() + minutes * 60_000L
    }

    @Synchronized
    private fun passed(pkg: String): Boolean = (passes[pkg] ?: 0L) > SystemClock.elapsedRealtime()

    fun check(c: Context, pkg: String): Verdict {
        val now = LocalTime.now().let { it.hour * 60 + it.minute }
        val rules = Store.rules(c).filter { pkg in it.packages && it.fromMinutes <= now && isOpen(it.habitId) == true }
        if (rules.isEmpty()) return Verdict.Allow
        rules.firstOrNull { it.mode == Mode.BLOCK }?.let {
            return Verdict.Block(it, "„${it.habitTitle}“ ist heute noch offen.")
        }
        rules.firstOrNull { it.mode == Mode.BUDGET }?.let {
            if (Store.usageMs(c, pkg) >= it.param * 60_000L) {
                return Verdict.Block(it, "Dein Limit von ${it.param} Minuten ist heute aufgebraucht, weil „${it.habitTitle}“ noch offen ist.")
            }
        }
        if (passed(pkg)) return Verdict.Allow
        rules.firstOrNull { it.mode == Mode.WAIT }?.let { return Verdict.Wait(it, it.param) }
        return Verdict.Allow
    }

    /** Hat irgendeine Regel mit Zeitlimit diese App? Dann zählt der Dienst die Vordergrundzeit. */
    fun hasBudget(c: Context, pkg: String): Boolean =
        Store.rules(c).any { it.mode == Mode.BUDGET && pkg in it.packages && isOpen(it.habitId) == true }
}
