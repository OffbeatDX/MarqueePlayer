package com.offbeatdx.marquee.core.net

import okhttp3.HttpUrl
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Response
import java.net.UnknownServiceException

/**
 * The app's rule for every connection but a radio station's stream: https, or this device's own
 * loopback (a test stand-in behind `adb reverse`, which never leaves the phone). Plain http
 * stations are allowed by the release build's network security config, which can only allow
 * cleartext for the whole app; this is what keeps it to the stations' own client.
 */
object HttpsOnly {
    fun isLoopback(host: String): Boolean = host == "127.0.0.1" || host == "localhost" || host == "::1" || host == "[::1]"

    fun allows(url: HttpUrl): Boolean = url.isHttps || isLoopback(url.host)
}

/**
 * Refuses a plain-http request before anything is sent, as Android refuses cleartext: the same
 * [UnknownServiceException], so the sign-in says "Plain http isn't allowed". As an application
 * interceptor it checks the request asked for; as a network interceptor, every hop of a redirect
 * OkHttp follows by itself.
 */
class HttpsOnlyInterceptor : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        val url = chain.request().url
        if (!HttpsOnly.allows(url)) throw UnknownServiceException("CLEARTEXT communication refused: this connection is https only")
        return chain.proceed(chain.request())
    }
}

/** Adds [HttpsOnlyInterceptor] first among the interceptors and among the network interceptors (once). */
fun OkHttpClient.Builder.httpsOnly(): OkHttpClient.Builder = apply {
    if (interceptors().none { it is HttpsOnlyInterceptor }) interceptors().add(0, HttpsOnlyInterceptor())
    if (networkInterceptors().none { it is HttpsOnlyInterceptor }) networkInterceptors().add(0, HttpsOnlyInterceptor())
}
