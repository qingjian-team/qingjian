package app.qingjian.inputmethod.panel.base

import app.qingjian.inputmethod.theme.Palette
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * 面板的方角逻辑：主题把「面板圆角」写成 0（墨岩就是），所有面板块必须画成直角。
 *
 * 这里只测纯判断，不碰 Canvas —— 走 JVM 单元测试，CI 里就能跑，不用设备。
 */
class InkCornerTest {

    private fun ink(boardRadius: Float?) = Ink(
        Palette(
            dark = true,
            board = 0,
            surface = 0,
            functionalKey = 0,
            accent = 0,
            brand = 0,
            onBrand = 0,
            keyShadow = 0,
            text = 0,
            gloss = 0,
            faint = 0,
            fresh = 0,
            cloud = 0,
            keyRadius = null,
            boardRadius = boardRadius,
        ),
        density = 2f,
    )

    /** 墨岩：面板圆角 0 → 调用点写的 12f / 16f / 9f 一律被抹成 0。 */
    @Test
    fun square_theme_flattens_every_corner() {
        val ink = ink(0f)
        assertEquals(0f, ink.corner(12f), 0.001f)
        assertEquals(0f, ink.corner(16f), 0.001f)
        assertEquals(0f, ink.corner(1.5f), 0.001f)
        assertEquals(true, ink.square)
    }

    /** 主题没写圆角：保留调用点自己的缺省。 */
    @Test
    fun themes_without_a_radius_keep_the_call_site_default() {
        val ink = ink(null)
        assertEquals(12f, ink.corner(12f), 0.001f)
        assertEquals(false, ink.square)
    }

    /** 主题写了非 0 圆角：用主题的值原样透传（调用点仍按自己的缺省画）。 */
    @Test
    fun rounded_theme_is_not_flattened() {
        val ink = ink(6f)
        assertEquals(12f, ink.corner(12f), 0.001f)
        assertEquals(false, ink.square)
    }
}
