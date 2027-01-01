package app.qingjian.inputmethod.settings

import org.junit.Assert.assertEquals
import org.junit.Test

/** 分离键盘设置协议回归测试（与 Rust `qingjian-mobile::SplitMode` / `SplitConfig` 对齐）。 */
class SplitSettingsTest {
    @Test
    fun gapSliderCentersTheDefaultAndPreservesBothEnds() {
        assertEquals(50, Settings.splitGapPercent(-Settings.SPLIT_GAP_LIMIT))
        assertEquals(70, Settings.splitGapPercent(0))
        assertEquals(150, Settings.splitGapPercent(Settings.SPLIT_GAP_LIMIT))
    }

    @Test
    fun splitModeOrdinalsAndParsingMatchRustContract() {
        assertEquals(0, Settings.SplitMode.OFF.ordinal)
        assertEquals(1, Settings.SplitMode.AUTO.ordinal)
        assertEquals(2, Settings.SplitMode.ALWAYS.ordinal)

        assertEquals(Settings.SplitMode.OFF, Settings.SplitMode.of("OFF"))
        assertEquals(Settings.SplitMode.AUTO, Settings.SplitMode.of("AUTO"))
        assertEquals(Settings.SplitMode.ALWAYS, Settings.SplitMode.of("ALWAYS"))
        assertEquals(Settings.SplitMode.AUTO, Settings.SplitMode.of(null))
        assertEquals(Settings.SplitMode.AUTO, Settings.SplitMode.of("UNKNOWN"))
    }
}
