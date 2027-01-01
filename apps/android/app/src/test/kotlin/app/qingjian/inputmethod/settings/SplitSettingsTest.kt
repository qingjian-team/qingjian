//! 分离键盘设置枚举与留白比例边界测试。

package app.qingjian.inputmethod.settings

import org.junit.Assert.assertEquals
import org.junit.Test

/** 分离键盘设置枚举与留白比例边界测试（确保与 Rust `qingjian-mobile::SplitMode` / `SplitConfig` 协议一致）。 */
class SplitSettingsTest {
    @Test
    fun splitModeOrdinalsAndNamesMatchRustContract() {
        assertEquals(0, Settings.SplitMode.OFF.ordinal)
        assertEquals(1, Settings.SplitMode.AUTO.ordinal)
        assertEquals(2, Settings.SplitMode.ALWAYS.ordinal)
        assertEquals("OFF", Settings.SplitMode.OFF.name)
        assertEquals("AUTO", Settings.SplitMode.AUTO.name)
        assertEquals("ALWAYS", Settings.SplitMode.ALWAYS.name)

        assertEquals(Settings.SplitMode.OFF, Settings.SplitMode.of("OFF"))
        assertEquals(Settings.SplitMode.AUTO, Settings.SplitMode.of("AUTO"))
        assertEquals(Settings.SplitMode.ALWAYS, Settings.SplitMode.of("ALWAYS"))
        assertEquals(Settings.SplitMode.AUTO, Settings.SplitMode.of(null))
        assertEquals(Settings.SplitMode.AUTO, Settings.SplitMode.of("UNKNOWN"))
    }

    @Test
    fun splitGapBoundsAndKeysMatchRustContract() {
        assertEquals("split_mode", Settings.KEY_SPLIT_MODE)
        assertEquals("split_duplicate_keys", Settings.KEY_SPLIT_DUPLICATE_KEYS)
        assertEquals("split_gap_percent", Settings.KEY_SPLIT_GAP_PERCENT)

        assertEquals(50, Settings.SPLIT_GAP_MIN)
        assertEquals(100, Settings.SPLIT_GAP_DEFAULT)
        assertEquals(150, Settings.SPLIT_GAP_MAX)

        assertEquals(50, Settings.clampSplitGap(0))
        assertEquals(50, Settings.clampSplitGap(50))
        assertEquals(100, Settings.clampSplitGap(100))
        assertEquals(150, Settings.clampSplitGap(150))
        assertEquals(150, Settings.clampSplitGap(240))
    }
}
