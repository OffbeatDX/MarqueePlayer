package com.offbeatdx.marquee.player.session

import androidx.annotation.StringRes
import com.offbeatdx.marquee.core.subsonic.SubsonicError
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.AppText
import java.net.UnknownServiceException

/** A message for the screen: its string resource and, for some, one argument (a code, an endpoint). */
data class Message(@StringRes val id: Int, val arg: String? = null) {
    /** In the app's language. */
    fun text(): String = if (arg == null) AppText.get(id) else AppText.get(id, arg)
}

/** What the user reads for each client error. Never includes the address or credentials. */
fun errorText(e: SubsonicError): Message = when (e) {
    is SubsonicError.InvalidUrl -> Message(if (e.hasCredentials) R.string.error_credentials_in_url else R.string.error_invalid_url)
    is SubsonicError.Network -> Message(
        when {
            !com.offbeatdx.marquee.player.net.NetworkMonitor.online -> R.string.error_offline
            e.cause is UnknownServiceException -> R.string.error_plain_http
            e.kind == SubsonicError.Network.Kind.UnknownHost -> R.string.error_unknown_host
            e.kind == SubsonicError.Network.Kind.Timeout -> R.string.error_timeout
            e.kind == SubsonicError.Network.Kind.Tls -> R.string.error_tls
            else -> R.string.error_unreachable
        },
    )
    is SubsonicError.AuthFailed -> when (e.code) {
        40 -> Message(R.string.error_wrong_credentials)
        41 -> Message(R.string.error_no_token_auth)
        else -> Message(R.string.error_sign_in_refused, e.code.toString())
    }
    is SubsonicError.NotSubsonic -> Message(R.string.error_not_subsonic)
    is SubsonicError.Server -> when {
        e.code != null -> Message(R.string.error_server_code, e.code.toString())
        e.httpStatus != null -> Message(R.string.error_server_code, "HTTP ${e.httpStatus}")
        else -> Message(R.string.error_server)
    }
    is SubsonicError.RefusedReadOnly -> Message(R.string.error_read_only, e.endpoint)
}

/** [errorText] in the app's language. */
fun errorMessage(e: SubsonicError): String = errorText(e).text()
