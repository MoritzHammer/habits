package org.moritzhammer.habits

import android.app.Activity
import android.app.AlertDialog
import android.app.TimePickerDialog
import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.os.Bundle
import android.provider.Settings
import android.text.InputType
import android.view.ViewGroup
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import java.util.UUID

/** Verbindung zum Server, Sperrdienst und die Liste der Strafregeln. */
class SettingsActivity : Activity() {
    private lateinit var body: LinearLayout
    private lateinit var url: EditText
    private lateinit var token: EditText

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        body = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(dp(18), dp(18), dp(18), dp(30)) }
        val scroll = ScrollView(this).apply { addView(body) }
        scroll.setOnApplyWindowInsetsListener { v, ins ->
            v.setPadding(0, ins.systemWindowInsetTop, 0, ins.systemWindowInsetBottom)
            ins
        }
        setContentView(scroll)
    }

    override fun onResume() {
        super.onResume()
        render()
    }

    private fun render() {
        body.removeAllViews()
        heading("Verbindung")
        text("Adresse deiner Habits-App (https) und ein Schlüssel. Den Schlüssel erzeugst du in der App unter Mehr, Schlüssel für Automationen.")
        url = field("https://habits.example.org", Store.url(this), InputType.TYPE_TEXT_VARIATION_URI)
        token = field("hbt_...", Store.token(this), InputType.TYPE_TEXT_VARIATION_PASSWORD)
        row(
            button("Speichern") {
                val u = url.text.toString().trim().trimEnd('/')
                if (!u.startsWith("https://")) return@button toast("Die Adresse muss mit https:// beginnen.")
                Store.saveConnection(this, u, token.text.toString())
                toast("Gespeichert.")
                Guard.refresh(this, force = true)
            },
            button("Testen") {
                val u = url.text.toString().trim().trimEnd('/')
                val t = token.text.toString().trim()
                Thread {
                    val msg = try {
                        val l = Api.habitsToday(u, t)
                        "Verbunden: ${l.size} Habits, ${l.count { it.open }} offen."
                    } catch (e: Exception) {
                        e.message ?: "Fehlgeschlagen."
                    }
                    runOnUiThread { toast(msg) }
                }.start()
            },
        )

        heading("Sperrdienst")
        val on = serviceOn()
        text(
            if (on) "Der Dienst läuft. Er sieht nur, welche App vorne ist."
            else "Der Dienst ist aus. Ohne ihn werden keine Apps gesperrt. Schalte unter Bedienungshilfen „Habits Sperre“ ein. Bei Android 13 oder neuer musst du vorher in den App-Infos über die drei Punkte „Eingeschränkte Einstellungen zulassen“ wählen.",
        )
        row(
            button(if (on) "Bedienungshilfen öffnen" else "Dienst einschalten") { startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)) },
            button("App-Info") {
                startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, android.net.Uri.parse("package:$packageName")))
            },
        )

        heading("Döner-Kasse")
        text("Für jeden verpassten Tag einer Geldstrafen-Regel kommt der Betrag in die Kasse. Abgerechnet wird beim nächsten Öffnen oder durch den Sperrdienst.")
        body.addView(TextView(this).apply { text = euros(Store.kasseCents(this@SettingsActivity)); textSize = 28f; typeface = Typeface.DEFAULT_BOLD; setTextColor(Color.parseColor("#111111")) })
        Store.kasseLog(this).take(8).forEach { text(it) }
        if (Store.kasseCents(this) > 0) body.addView(button("Bezahlt, Kasse leeren") {
            AlertDialog.Builder(this).setMessage("Kasse auf 0 setzen?").setPositiveButton("Ja") { _, _ -> Store.clearKasse(this); render() }.setNegativeButton("Abbrechen", null).show()
        })

        heading("Benachrichtigungen")
        text(if (Notifier.allowed(this)) "Erlaubt. Habit-Erinnerungen kommen zur eingestellten Zeit mit Knopf Erledigt." else "Nicht erlaubt. Ohne Erlaubnis gibt es weder Erinnerungen noch die hartnäckige Strafe.")
        if (!Notifier.allowed(this)) body.addView(button("Erlauben") { requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 1) })
        if (Store.rules(this).any { it.mode == Mode.GRAY }) {
            text(
                if (checkSelfPermission("android.permission.WRITE_SECURE_SETTINGS") == android.content.pm.PackageManager.PERMISSION_GRANTED) "Graues Display: Freigabe vorhanden."
                else "Graues Display braucht einmalig diese Freigabe am Computer: adb shell pm grant $packageName android.permission.WRITE_SECURE_SETTINGS",
            )
        }

        heading("Strafen")
        text("Solange ein Habit heute offen ist, gilt die Regel für die gewählten Apps. Ist der Zustand unbekannt (kein Netz), wird nichts gesperrt.")
        val rules = Store.rules(this)
        if (rules.isEmpty()) text("Noch keine Regel.")
        rules.forEach { r ->
            val line = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
            line.addView(TextView(this).apply { text = r.describe(); textSize = 15f; setTextColor(Color.parseColor("#111111")) }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            line.addView(button("Löschen") {
                AlertDialog.Builder(this).setMessage("Regel löschen?").setPositiveButton("Löschen") { _, _ ->
                    Store.saveRules(this, Store.rules(this).filter { it.id != r.id })
                    render()
                }.setNegativeButton("Abbrechen", null).show()
            })
            body.addView(line, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) })
        }
        body.addView(button("Neue Regel") { newRule() })
    }

    // ---- Neue Regel: Habit, Art, Wert, Uhrzeit, Apps ----

    private fun newRule() {
        val u = Store.url(this)
        val t = Store.token(this)
        toast("Lade Habits ...")
        Thread {
            try {
                val habits = Api.habitsToday(u, t)
                runOnUiThread { pickHabit(habits) }
            } catch (e: Exception) {
                runOnUiThread { toast(e.message ?: "Habits konnten nicht geladen werden.") }
            }
        }.start()
    }

    private fun pickHabit(habits: List<HabitState>) {
        if (habits.isEmpty()) return toast("Es gibt noch keine Habits.")
        AlertDialog.Builder(this).setTitle("Welches Habit?")
            .setItems(habits.map { it.label }.toTypedArray()) { _, i -> pickMode(habits[i]) }
            .setNegativeButton("Abbrechen", null).show()
    }

    private fun pickMode(h: HabitState) {
        val modes = Mode.entries
        AlertDialog.Builder(this).setTitle("Was passiert, solange es offen ist?")
            .setItems(modes.map { it.label }.toTypedArray()) { _, i ->
                when (modes[i]) {
                    Mode.BLOCK -> pickTime(h, Mode.BLOCK, 0)
                    Mode.WAIT -> askNumber("Wartezeit in Sekunden", 30) { pickTime(h, Mode.WAIT, it) }
                    Mode.BUDGET -> askNumber("Limit in Minuten pro Tag und App", 15) { pickTime(h, Mode.BUDGET, it) }
                    Mode.NAG -> askNumber("Alle wie viele Minuten?", 30) { pickTime(h, Mode.NAG, it) }
                    Mode.GRAY -> pickTime(h, Mode.GRAY, 0)
                    Mode.FEE -> askNumber("Euro pro verpasstem Tag", 5) { save(Rule(UUID.randomUUID().toString(), h.id, h.title, Mode.FEE, it * 100, 0, emptyList())) }
                }
            }.setNegativeButton("Abbrechen", null).show()
    }

    private fun askNumber(title: String, def: Int, then: (Int) -> Unit) {
        val e = EditText(this).apply { inputType = InputType.TYPE_CLASS_NUMBER; setText(def.toString()) }
        AlertDialog.Builder(this).setTitle(title).setView(e)
            .setPositiveButton("Weiter") { _, _ ->
                val n = e.text.toString().toIntOrNull()
                if (n == null || n < 1 || n > 600) toast("Bitte eine Zahl von 1 bis 600.") else then(n)
            }.setNegativeButton("Abbrechen", null).show()
    }

    private fun pickTime(h: HabitState, mode: Mode, param: Int) {
        toast("Ab wann gilt die Regel? 00:00 heißt den ganzen Tag.")
        TimePickerDialog(this, { _, hh, mm ->
            if (mode.needsApps) pickApps(h, mode, param, hh * 60 + mm)
            else save(Rule(UUID.randomUUID().toString(), h.id, h.title, mode, param, hh * 60 + mm, emptyList()))
        }, 0, 0, true).show()
    }

    private fun pickApps(h: HabitState, mode: Mode, param: Int, from: Int) {
        val pm = packageManager
        val launcher = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
        val apps = pm.queryIntentActivities(launcher, 0)
            .map { it.activityInfo.packageName to it.loadLabel(pm).toString() }
            .filter { it.first != packageName }
            .distinctBy { it.first }
            .sortedBy { it.second.lowercase() }
        val checked = BooleanArray(apps.size)
        AlertDialog.Builder(this).setTitle("Welche Apps?")
            .setMultiChoiceItems(apps.map { it.second }.toTypedArray(), checked) { _, i, on -> checked[i] = on }
            .setPositiveButton("Speichern") { _, _ ->
                val pk = apps.filterIndexed { i, _ -> checked[i] }.map { it.first }
                if (pk.isEmpty()) return@setPositiveButton toast("Keine App gewählt.")
                save(Rule(UUID.randomUUID().toString(), h.id, h.title, mode, param, from, pk))
            }.setNegativeButton("Abbrechen", null).show()
    }

    private fun save(rule: Rule) {
        Store.saveRules(this, Store.rules(this) + rule)
        if (rule.mode == Mode.NAG && !Notifier.allowed(this)) requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 1)
        Guard.refresh(this, force = true)
        render()
    }

    // ---- Kleinkram ----

    private fun serviceOn(): Boolean {
        val s = Settings.Secure.getString(contentResolver, Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES) ?: return false
        return s.split(':').any { it.startsWith("$packageName/") }
    }

    private fun heading(t: String) = body.addView(TextView(this).apply {
        text = t; textSize = 22f; typeface = Typeface.DEFAULT_BOLD; setTextColor(Color.parseColor("#111111")); setPadding(0, dp(22), 0, dp(6))
    })

    private fun text(t: String) = body.addView(TextView(this).apply { text = t; textSize = 15f; setTextColor(Color.parseColor("#54504A")); setPadding(0, 0, 0, dp(8)) })

    private fun field(hint: String, value: String, type: Int) = EditText(this).apply {
        this.hint = hint; setText(value); inputType = InputType.TYPE_CLASS_TEXT or type; setSingleLine()
    }.also { body.addView(it) }

    private fun button(t: String, click: () -> Unit) = Button(this).apply { text = t; isAllCaps = false; setOnClickListener { click() } }

    private fun row(vararg b: Button) {
        val r = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        b.forEach { r.addView(it, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)) }
        body.addView(r)
    }

    private fun toast(t: String) = Toast.makeText(this, t, Toast.LENGTH_LONG).show()

    private fun dp(v: Int) = (v * resources.displayMetrics.density).toInt()
}
