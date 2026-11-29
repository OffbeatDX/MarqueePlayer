package com.offbeatdx.marquee.core.settings

import org.junit.Assert.assertEquals
import org.junit.Test

class LibraryGridTest {
    @Test
    fun libraryGridColumns() {
        assertEquals(3, LibraryGrid.DEFAULT.columns(360))
        assertEquals(3, LibraryGrid.Small.columns(411))
        assertEquals(2, LibraryGrid.Large.columns(411))
        assertEquals(4, LibraryGrid.Small.columns(720))
        assertEquals(3, LibraryGrid.Large.columns(LibraryGrid.WIDE_DP))
        assertEquals(LibraryGrid.Large, LibraryGrid.decode("large"))
        assertEquals(LibraryGrid.Small, LibraryGrid.decode(null))
        assertEquals(LibraryGrid.Small, LibraryGrid.decode("huge"))
    }
}
