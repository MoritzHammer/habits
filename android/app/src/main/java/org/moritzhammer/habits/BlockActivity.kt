package org.moritzhammer.habits

import android.app.Activity
import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView

/** Der Sperrschirm: zeigt, warum die App zu ist, und bietet den Weg zum Habit. */
class BlockActivity : Activity() {
    private val handler = Handler(Looper.getMainLooper())
    private lateinit var pkg: String
    private lateinit var title: TextView
    private lateinit var info: TextView
    private lateinit var pass: Button
    private var waitLeft = 0
    private var waiting = false

    private val poll = object : Runnable {
        override fun run() {
            Guard.refresh(this@BlockActivity, force = true) { handler.post { recheck() } }
            handler.postDelayed(this, 6_000)
        }
    }

    private val countdown = object : Runnable {
        override fun run() {
            if (waitLeft > 0) {
                waitLeft--
                renderWait()
                handler.postDelayed(this, 1_000)
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val ink = Color.parseColor("#111111")
        val yellow = Color.parseColor("#F2C200")
        val col = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(ink)
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(28), dp(28), dp(28), dp(28))
        }
        title = TextView(this).apply { setTextColor(yellow); textSize = 30f; typeface = Typeface.DEFAULT_BOLD }
        info = TextView(this).apply { setTextColor(Color.WHITE); textSize = 17f; setPadding(0, dp(14), 0, dp(28)) }
        val open = button("Habit erledigen", true).apply { setOnClickListener { openHabits() } }
        val again = button("Neu prüfen", false).apply { setOnClickListener { Guard.refresh(this@BlockActivity, force = true) { handler.post { recheck() } } } }
        pass = button("", false).apply { setOnClickListener { releaseFor5() } }
        val home = button("Zurück zum Startbildschirm", false).apply { setOnClickListener { goHome() } }
        listOf(title, info, open, again, pass, home).forEach { col.addView(it) }
        setContentView(col)
        apply(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        apply(intent)
    }

    private fun apply(i: Intent) {
        pkg = i.getStringExtra("pkg") ?: ""
        val label = runCatching { packageManager.getApplicationLabel(packageManager.getApplicationInfo(pkg, 0)).toString() }.getOrDefault(pkg)
        handler.removeCallbacks(countdown)
        val wait = i.getIntExtra("wait", 0)
        waiting = wait > 0
        if (waiting) {
            title.text = "$label ausbremsen"
            waitLeft = wait
            renderWait()
            handler.postDelayed(countdown, 1_000)
        } else {
            title.text = "$label ist gesperrt"
            info.text = i.getStringExtra("reason") ?: "Erledige zuerst dein Habit."
            pass.visibility = android.view.View.GONE
        }
    }

    private fun renderWait() {
        val name = Store.rules(this).firstOrNull { pkg in it.packages }?.habitTitle ?: "dein Habit"
        info.text = "„$name“ ist heute noch offen. Atme durch und überlege, ob du es nicht lieber jetzt machst."
        pass.visibility = android.view.View.VISIBLE
        pass.isEnabled = waitLeft <= 0
        pass.text = if (waitLeft > 0) "Noch $waitLeft s warten" else "Trotzdem öffnen (5 Minuten)"
    }

    private fun recheck() {
        if (isFinishing || pkg.isEmpty()) return
        if (Guard.check(this, pkg) == Verdict.Allow) launchTarget()
    }

    private fun releaseFor5() {
        Guard.pass(pkg, 5)
        launchTarget()
    }

    private fun launchTarget() {
        packageManager.getLaunchIntentForPackage(pkg)?.let { startActivity(it) }
        finish()
    }

    private fun openHabits() {
        startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP))
        finish()
    }

    private fun goHome() {
        startActivity(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        finish()
    }

    @Deprecated("Zurück führt zum Startbildschirm, nicht in die gesperrte App")
    override fun onBackPressed() = goHome()

    override fun onResume() {
        super.onResume()
        handler.postDelayed(poll, 6_000)
    }

    override fun onPause() {
        handler.removeCallbacks(poll)
        super.onPause()
    }

    override fun onDestroy() {
        handler.removeCallbacksAndMessages(null)
        super.onDestroy()
    }

    private fun button(text: String, primary: Boolean) = Button(this).apply {
        this.text = text
        isAllCaps = false
        textSize = 16f
        setTextColor(if (primary) Color.parseColor("#111111") else Color.WHITE)
        setBackgroundColor(if (primary) Color.parseColor("#F2C200") else Color.parseColor("#2B2926"))
        layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(56)).apply { topMargin = dp(10) }
    }

    private fun dp(v: Int) = (v * resources.displayMetrics.density).toInt()
}
