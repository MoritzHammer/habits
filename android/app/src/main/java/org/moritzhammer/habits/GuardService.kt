package org.moritzhammer.habits

import android.accessibilityservice.AccessibilityService
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.accessibility.AccessibilityEvent
import android.view.inputmethod.InputMethodManager

/**
 * Merkt sich, welche App vorne ist (nur der Paketname, keine Inhalte), und blendet den Sperrschirm ein,
 * wenn eine Strafregel greift.
 */
class GuardService : AccessibilityService() {
    private val handler = Handler(Looper.getMainLooper())
    private var current: String? = null
    private var since = 0L
    private var ignored: Set<String> = emptySet()

    private val screenOff = object : BroadcastReceiver() {
        override fun onReceive(c: Context, i: Intent) {
            flush()
            current = null
        }
    }

    private val tick = object : Runnable {
        override fun run() {
            current?.let { pkg ->
                flush()
                Guard.refresh(this@GuardService) { handler.post { current?.let { evaluate(it) } } }
                enforce(pkg)
            }
            handler.postDelayed(this, 15_000)
        }
    }

    override fun onServiceConnected() {
        super.onServiceConnected()
        val imes = (getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager).enabledInputMethodList.map { it.packageName }
        ignored = (imes + listOf("com.android.systemui", packageName)).toSet() - packageName
        registerReceiver(screenOff, IntentFilter(Intent.ACTION_SCREEN_OFF))
        Guard.refresh(this, force = true)
        handler.postDelayed(tick, 15_000)
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        val pkg = event?.packageName?.toString() ?: return
        if (pkg in ignored) return
        if (pkg == packageName) {
            // Eigene App (Sperrschirm, Einstellungen): vorherige App abschließen, nichts sperren.
            flush()
            current = null
            return
        }
        if (pkg == current) return
        flush()
        current = pkg
        since = SystemClock.elapsedRealtime()
        Guard.refresh(this) { handler.post { current?.let { evaluate(it) } } }
        enforce(pkg)
    }

    private fun evaluate(pkg: String) = enforce(pkg)

    /** Rechnet die Zeit in der aktuellen App auf das Tageslimit an. */
    private fun flush() {
        val pkg = current ?: return
        val now = SystemClock.elapsedRealtime()
        if (Guard.hasBudget(this, pkg)) Store.addUsage(this, pkg, now - since)
        since = now
    }

    private fun enforce(pkg: String) {
        when (val v = Guard.check(this, pkg)) {
            Verdict.Allow -> Unit
            else -> {
                val i = Intent(this, BlockActivity::class.java)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_NO_ANIMATION)
                    .putExtra("pkg", pkg)
                when (v) {
                    is Verdict.Block -> i.putExtra("rule", v.rule.id).putExtra("reason", v.reason)
                    is Verdict.Wait -> i.putExtra("rule", v.rule.id).putExtra("wait", v.seconds)
                    else -> Unit
                }
                startActivity(i)
            }
        }
    }

    override fun onInterrupt() = Unit

    override fun onDestroy() {
        handler.removeCallbacks(tick)
        runCatching { unregisterReceiver(screenOff) }
        super.onDestroy()
    }
}
