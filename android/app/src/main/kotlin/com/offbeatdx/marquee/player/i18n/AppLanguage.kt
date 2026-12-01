package com.offbeatdx.marquee.player.i18n

import android.app.Application
import android.app.LocaleManager
import android.content.Context
import android.content.SharedPreferences
import android.content.res.Configuration
import android.content.res.Resources
import android.os.Build
import android.os.LocaleList
import androidx.annotation.PluralsRes
import androidx.annotation.StringRes
import androidx.appcompat.app.AppCompatDelegate
import androidx.core.os.LocaleListCompat
import com.offbeatdx.marquee.core.text.Plural
import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.text.Words
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.diag.AppLog
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.xmlpull.v1.XmlPullParser
import java.util.Locale

/**
 * The language the app is shown in: the system's, or one chosen in Settings > Interface > Language
 * (or, on Android 13+, in the system's per-app language screen: both are the same setting).
 *
 * The choice is the per-app locale ([AppCompatDelegate.setApplicationLocales]). On Android 13+ the
 * system keeps it and applies it to the whole process, so the activity, the playback service (the
 * notification, Android Auto), the widgets and the workers all get it from their own resources. On
 * Android 12 (the minSdk) AppCompat applies it to the activity only, so it is also kept here (`ui`
 * prefs, `language`) and the other entry points ask [localized] for a context in that language.
 *
 * The languages offered are `res/xml/locales_config.xml`'s, in its order; each is named in its own
 * language by its `language_name` string. Adding one: a `values-xx` folder and one line there.
 */
object AppLanguage {
    private const val TAG = "MarqueeLanguage"
    private const val KEY = "language"
    private const val KEY_DRAWN = "language_drawn"

    private lateinit var app: Application
    private lateinit var prefs: SharedPreferences

    /** The tag chosen (`fr`, `en-US`), or null for the system's language. */
    private val _chosen = MutableStateFlow<String?>(null)
    val chosen: StateFlow<String?> = _chosen.asStateFlow()

    /**
     * Counts the times the language the app is shown in changed while it ran. What draws outside the
     * activity collects it: the widgets (WidgetFollow), the notification's button and Android Auto's
     * lists (PlaybackService).
     */
    private val _changes = MutableStateFlow(0)
    val changes: StateFlow<Int> = _changes.asStateFlow()

    fun init(application: Application) {
        app = application
        prefs = application.getSharedPreferences("ui", Context.MODE_PRIVATE)
        if (Build.VERSION.SDK_INT < 33) {
            // AppCompat keeps the choice in memory only: give it the stored one before any activity starts.
            val tag = prefs.getString(KEY, null)
            setAppCompatLocales(tag)
            applyDefault(tag)
        }
        _chosen.value = readChosen()
    }

    /** The chosen tag, or null for the system's. */
    private fun readChosen(): String? = if (Build.VERSION.SDK_INT >= 33) {
        // The framework's own: AppCompat's answers empty until an activity exists (at start).
        app.getSystemService(LocaleManager::class.java)?.applicationLocales?.takeUnless { it.isEmpty }?.toLanguageTags()
    } else {
        prefs.getString(KEY, null)
    }

    /** Chooses [tag] (null: the system's language). The activity is recreated in it; everything else redraws. */
    fun choose(tag: String?) {
        if (tag == _chosen.value) return
        AppLog.i(TAG, "language: ${tag ?: "system"}")
        if (Build.VERSION.SDK_INT < 33) {
            prefs.edit().apply { if (tag == null) remove(KEY) else putString(KEY, tag) }.apply()
            applyDefault(tag)
        }
        _chosen.value = tag
        setAppCompatLocales(tag)
        // Android 13+ applies it to the process as a configuration change: [configurationChanged] follows.
        if (Build.VERSION.SDK_INT < 33) configurationChanged()
    }

    /**
     * The process's configuration changed (Application.onConfigurationChanged, or the system's
     * LOCALE_CHANGED broadcast, which Android 13+ also sends to an app whose own language was set in
     * system Settings): when the language is another, what draws outside the activity redraws.
     * Returns true when the active language differed from the last drawn language.
     */
    fun configurationChanged(): Boolean {
        if (!::app.isInitialized) return false
        _chosen.value = readChosen()
        val now = locale(localized(app)).toLanguageTag()
        val drawn = prefs.getString(KEY_DRAWN, null)
        if (now == drawn) return false
        prefs.edit().putString(KEY_DRAWN, now).apply()
        if (drawn == null) return false // the first run: nothing was drawn in another language
        AppLog.i(TAG, "language: now $now (was $drawn), redrawing the widgets, the notification and Auto's lists")
        _changes.value++
        return true
    }

    /**
     * [base] in the app's language. On Android 13+ every context already is; on Android 12 one
     * outside the activity (a service, a receiver, a widget, a worker) is the system's, so it is
     * wrapped when a language is chosen.
     */
    fun localized(base: Context): Context {
        if (Build.VERSION.SDK_INT >= 33) return base
        val tag = if (::prefs.isInitialized) prefs.getString(KEY, null) else
            base.applicationContext.getSharedPreferences("ui", Context.MODE_PRIVATE).getString(KEY, null)
        tag ?: return base
        if (base.resources.configuration.locales[0].toLanguageTag() == Locale.forLanguageTag(tag).toLanguageTag()) return base
        val config = Configuration(base.resources.configuration).apply { setLocales(LocaleList.forLanguageTags(tag)) }
        return base.createConfigurationContext(config)
    }

    /** The locale [context] shows text in: the one to format numbers, dates and durations with. */
    fun locale(context: Context): Locale = context.resources.configuration.locales[0]

    /** The languages offered, as tags, in `locales_config.xml`'s order. */
    fun offered(context: Context): List<String> {
        val tags = ArrayList<String>()
        context.resources.getXml(R.xml.locales_config).use { xml ->
            while (xml.next() != XmlPullParser.END_DOCUMENT) {
                if (xml.eventType == XmlPullParser.START_TAG && xml.name == "locale") {
                    xml.getAttributeValue("http://schemas.android.com/apk/res/android", "name")?.let(tags::add)
                }
            }
        }
        return tags
    }

    /** [tag]'s name in its own language ("Français", "English (US)"), from its `language_name`. */
    fun nativeName(context: Context, tag: String): String {
        val locale = Locale.forLanguageTag(tag)
        val config = Configuration(context.resources.configuration).apply { setLocales(LocaleList(locale)) }
        val name = context.createConfigurationContext(config).getString(R.string.language_name)
        // A language without its folder (a pseudo-locale) would say "English (UK)": its own name instead.
        if (name == baseName(context) && !tag.equals("en-GB", ignoreCase = true)) {
            return locale.getDisplayName(locale).replaceFirstChar { it.titlecase(locale) }
        }
        return name
    }

    /** The name of the language the system's own list resolves to here: what "System default" shows. */
    fun systemName(context: Context): String {
        val config = Configuration(context.resources.configuration).apply { setLocales(systemLocales(context)) }
        return context.createConfigurationContext(config).getString(R.string.language_name)
    }

    /**
     * The system's own language list. On Android 13+ the process's configuration, Resources.getSystem()'s
     * included, already carries the app's language once one is chosen, so it is asked of LocaleManager.
     */
    private fun systemLocales(context: Context): LocaleList =
        if (Build.VERSION.SDK_INT >= 33) {
            context.getSystemService(LocaleManager::class.java)?.systemLocales ?: Resources.getSystem().configuration.locales
        } else {
            Resources.getSystem().configuration.locales
        }

    private fun baseName(context: Context): String {
        val config = Configuration(context.resources.configuration).apply { setLocales(LocaleList(Locale.UK)) }
        return context.createConfigurationContext(config).getString(R.string.language_name)
    }

    /** Text and numbers outside a composition (snackbars, the notification, the widgets) take the JVM's default from it on Android 12. */
    private fun applyDefault(tag: String?) {
        val list = if (tag == null) Resources.getSystem().configuration.locales else LocaleList.forLanguageTags(tag)
        LocaleList.setDefault(list)
        Locale.setDefault(list[0])
    }

    private fun setAppCompatLocales(tag: String?) {
        if (Build.VERSION.SDK_INT >= 33) {
            // Straight to the system, which keeps it and applies it to the whole process.
            app.getSystemService(LocaleManager::class.java)?.applicationLocales = if (tag == null) LocaleList.getEmptyLocaleList() else LocaleList.forLanguageTags(tag)
            return
        }
        AppCompatDelegate.setApplicationLocales(if (tag == null) LocaleListCompat.getEmptyLocaleList() else LocaleListCompat.forLanguageTags(tag))
    }
}

/** [Words] from the app's string resources, in [context]'s language. */
class AndroidWords(val context: Context) : Words {
    override val locale: Locale = AppLanguage.locale(context)

    override fun get(text: Text, vararg args: Any): String =
        if (args.isEmpty()) context.getString(stringRes(text)) else context.getString(stringRes(text), *args)

    override fun plural(plural: Plural, count: Int, vararg args: Any): String =
        context.resources.getQuantityString(pluralsRes(plural), count, *(if (args.isEmpty()) arrayOf<Any>(count) else args))
}

/**
 * The app's text outside a composition (snackbars, the notification, workers, view models), in its
 * language: [AppLanguage.localized] of the application context.
 */
object AppText {
    private lateinit var app: Context

    fun init(context: Context) {
        app = context.applicationContext
    }

    val context: Context get() = AppLanguage.localized(app)

    val words: Words get() = AndroidWords(context)

    /** English (UK), whatever the app's language: for the log and the diagnostics report. */
    val english: AndroidWords
        get() = AndroidWords(app.createConfigurationContext(Configuration(app.resources.configuration).apply { setLocales(LocaleList(Locale.UK)) }))

    fun get(@StringRes id: Int): String = context.getString(id)

    fun get(@StringRes id: Int, vararg args: Any): String = context.getString(id, *args)

    fun plural(@PluralsRes id: Int, count: Int): String = context.resources.getQuantityString(id, count, count)

    fun plural(@PluralsRes id: Int, count: Int, vararg args: Any): String = context.resources.getQuantityString(id, count, *args)
}
