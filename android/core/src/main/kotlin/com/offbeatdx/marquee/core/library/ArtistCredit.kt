package com.offbeatdx.marquee.core.library

/**
 * What an album's track list says of a track's artist: nothing when it is the album's artist (the
 * header already says it), the guests as "feat. …" when the track credits the album's artist with
 * others ("Mira Okafor feat. Seven Rooms", "Mira Okafor & Seven Rooms"), and the track's own artist
 * otherwise (a compilation's).
 */
object ArtistCredit {
    /** How a credit joins the album's artist to guests, longest first so " feat. " wins over " & ". */
    private val joiners = listOf(" featuring ", " feat. ", " feat ", " ft. ", " ft ", " with ", " & ", " and ", " x ", ", ", "; ", " / ")

    fun extra(trackArtist: String?, albumArtist: String?): String? {
        val track = trackArtist?.trim().orEmpty()
        if (track.isEmpty()) return null
        val album = albumArtist?.trim().orEmpty()
        if (album.isEmpty()) return track
        if (track.equals(album, ignoreCase = true)) return null
        if (track.length > album.length && track.startsWith(album, ignoreCase = true)) {
            val rest = track.substring(album.length)
            for (j in joiners) {
                if (rest.startsWith(j, ignoreCase = true)) {
                    val guests = rest.substring(j.length).trim().trimEnd(')')
                    if (guests.isNotEmpty()) return "feat. $guests"
                }
            }
            // "Artist (feat. Guest)"
            val paren = rest.trim()
            if (paren.startsWith("(") && paren.endsWith(")")) {
                val inner = paren.substring(1, paren.length - 1).trim()
                for (j in joiners) {
                    val lead = j.trimStart()
                    if (inner.startsWith(lead, ignoreCase = true)) return "feat. ${inner.substring(lead.length).trim()}"
                }
            }
        }
        return track
    }
}
