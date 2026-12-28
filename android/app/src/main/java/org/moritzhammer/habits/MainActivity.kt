package org.moritzhammer.habits

import android.app.Activity
import android.content.ContentValues
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.provider.MediaStore
import android.view.Gravity
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView

/** Die Habits-Seite im Vollbild plus ein Knopf zu den Strafen. Die Web-App selbst bleibt unverändert. */
class MainActivity : Activity() {
    private lateinit var web: WebView
    private var loadedUrl = ""
    private var chooser: ValueCallback<Array<Uri>>? = null
    private var cameraUri: Uri? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val root = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val bar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(Color.parseColor("#F2C200"))
            setPadding(dp(16), 0, dp(8), 0)
        }
        val name = TextView(this).apply { text = "Habits"; textSize = 18f; setTextColor(Color.parseColor("#111111")); typeface = android.graphics.Typeface.DEFAULT_BOLD }
        val pen = Button(this).apply {
            text = "Strafen"
            isAllCaps = false
            setBackgroundColor(Color.TRANSPARENT)
            setTextColor(Color.parseColor("#111111"))
            setOnClickListener { startActivity(Intent(this@MainActivity, SettingsActivity::class.java)) }
        }
        bar.addView(name, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        bar.addView(pen, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(48)))
        web = WebView(this)
        root.addView(bar, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(48)))
        root.addView(web, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
        setContentView(root)
        window.decorView.setOnApplyWindowInsetsListener { v, ins ->
            root.setPadding(0, ins.systemWindowInsetTop, 0, ins.systemWindowInsetBottom)
            ins
        }

        web.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            allowFileAccess = false
            allowContentAccess = false
        }
        CookieManager.getInstance().setAcceptCookie(true)
        CookieManager.getInstance().setAcceptThirdPartyCookies(web, false)
        web.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                val scheme = request.url.scheme ?: return true
                if (scheme == "https") return false
                runCatching { startActivity(Intent(Intent.ACTION_VIEW, request.url)) }
                return true
            }
        }
        web.webChromeClient = object : WebChromeClient() {
            override fun onShowFileChooser(view: WebView, cb: ValueCallback<Array<Uri>>, params: FileChooserParams): Boolean {
                chooser?.onReceiveValue(null)
                chooser = cb
                val pick = params.createIntent()
                val camera = newCameraIntent()
                val i = Intent.createChooser(pick, "Foto wählen")
                if (camera != null) i.putExtra(Intent.EXTRA_INITIAL_INTENTS, arrayOf(camera))
                return try {
                    startActivityForResult(i, REQ_FILE)
                    true
                } catch (e: Exception) {
                    chooser = null
                    false
                }
            }
        }
    }

    private fun newCameraIntent(): Intent? {
        val v = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, "habit-${System.currentTimeMillis()}.jpg")
            put(MediaStore.Images.Media.MIME_TYPE, "image/jpeg")
            put(MediaStore.Images.Media.RELATIVE_PATH, "Pictures/Habits")
        }
        cameraUri = contentResolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, v) ?: return null
        return Intent(MediaStore.ACTION_IMAGE_CAPTURE).putExtra(MediaStore.EXTRA_OUTPUT, cameraUri)
    }

    @Deprecated("Framework-Activity")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (requestCode != REQ_FILE) return super.onActivityResult(requestCode, resultCode, data)
        val result: Array<Uri>? = if (resultCode != RESULT_OK) {
            cameraUri?.let { contentResolver.delete(it, null, null) }
            null
        } else {
            // Kamera schreibt in cameraUri und liefert keinen Intent; die Galerie liefert data.
            val picked = data?.data
            if (picked != null) {
                cameraUri?.let { contentResolver.delete(it, null, null) }
                arrayOf(picked)
            } else {
                cameraUri?.let { arrayOf(it) }
            }
        }
        chooser?.onReceiveValue(result)
        chooser = null
        cameraUri = null
    }

    override fun onResume() {
        super.onResume()
        val url = Store.url(this)
        if (url.isEmpty()) {
            startActivity(Intent(this, SettingsActivity::class.java))
            return
        }
        if (url != loadedUrl) {
            loadedUrl = url
            web.loadUrl(url)
        }
        web.onResume()
        Guard.refresh(this, force = true)
    }

    override fun onPause() {
        web.onPause()
        // Frischer Zustand, falls du gleich in eine gesperrte App wechselst.
        Guard.refresh(this, force = true)
        super.onPause()
    }

    @Deprecated("Framework-Activity")
    override fun onBackPressed() {
        if (web.canGoBack()) web.goBack() else super.onBackPressed()
    }

    private fun dp(v: Int) = (v * resources.displayMetrics.density).toInt()

    companion object {
        private const val REQ_FILE = 7
    }
}
