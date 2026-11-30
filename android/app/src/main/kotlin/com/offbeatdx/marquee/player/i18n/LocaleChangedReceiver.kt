package com.offbeatdx.marquee.player.i18n

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/**
 * LOCALE_CHANGED: the system's language changed, or (Android 13+) this app's own was set in system
 * Settings. The process may have just been started for it; [AppLanguage] redraws what shows outside
 * the activity when the language it is drawn in is another.
 */
class LocaleChangedReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == Intent.ACTION_LOCALE_CHANGED) AppLanguage.configurationChanged()
    }
}
