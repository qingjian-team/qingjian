package app.qingjian.inputmethod.core.store

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.ByteBuffer

class ThemesTest {
    @Test
    fun decodePreviewPixelsReturnsDirectZeroPositionBuffer() {
        val width = 2
        val height = 2
        val pixelPayload = ByteArray(width * height * 4) { (it + 1).toByte() }
        val encoded = ByteBuffer.allocate(8 + pixelPayload.size)
            .putInt(width)
            .putInt(height)
            .put(pixelPayload)
            .array()

        val decoded = Themes.decodePreviewPixels(encoded)
        assertNotNull(decoded)
        decoded!!
        assertEquals(width, decoded.width)
        assertEquals(height, decoded.height)
        assertTrue(decoded.pixels.isDirect)
        assertEquals(0, decoded.pixels.position())
        assertEquals(pixelPayload.size, decoded.pixels.remaining())

        val actual = ByteArray(pixelPayload.size)
        decoded.pixels.get(actual)
        assertArrayEquals(pixelPayload, actual)
    }

    @Test
    fun decodePreviewPixelsRejectsInvalidOrTruncatedPayload() {
        assertNull(Themes.decodePreviewPixels(ByteArray(0)))
        assertNull(Themes.decodePreviewPixels(ByteArray(7)))

        val zeroWidth = ByteBuffer.allocate(12).putInt(0).putInt(1).array()
        assertNull(Themes.decodePreviewPixels(zeroWidth))

        val negativeHeight = ByteBuffer.allocate(12).putInt(1).putInt(-2).array()
        assertNull(Themes.decodePreviewPixels(negativeHeight))

        val truncated = ByteBuffer.allocate(16).putInt(2).putInt(2).array()
        assertNull(Themes.decodePreviewPixels(truncated))
    }
}
