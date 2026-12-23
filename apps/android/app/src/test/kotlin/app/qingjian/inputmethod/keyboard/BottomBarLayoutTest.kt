package app.qingjian.inputmethod.keyboard

import org.junit.Assert.assertEquals
import org.junit.Test

/** 键盘底部的摆法：底栏接不接、给导航栏让多少。 */
class BottomBarLayoutTest {
    private fun resolve(
        adapt: Boolean = true,
        cornerKeys: Boolean = true,
        floating: Boolean = false,
        overlap: Int = 0,
        systemBar: Int = 0,
        threeButton: Boolean = false,
    ) = resolveBottomBarLayout(
        fullscreenAdapt = adapt,
        hasCornerKeys = cornerKeys,
        floating = floating,
        overlapInsetPx = overlap,
        systemNavBarHeightPx = systemBar,
        threeButtonNav = threeButton,
        density = 3f,
    )

    private fun chin(inset: Int) = BottomBarMetrics(showChin = true, chinInsetPx = inset, rootBottomPaddingPx = 0)

    private fun padding(px: Int) = BottomBarMetrics(showChin = false, chinInsetPx = 0, rootBottomPaddingPx = px)

    @Test
    fun gestureNavigationKeepsTheBarWithOrWithoutCornerKeys() {
        assertEquals(chin(54), resolve(overlap = 54, systemBar = 54))
        // #943：两个角都不放时仍留出这一截
        assertEquals(chin(54), resolve(cornerKeys = false, overlap = 54, systemBar = 54))
    }

    @Test
    fun cornerKeysStayAboveAButtonBar() {
        // 三键导航，窗口铺到屏幕底边
        assertEquals(chin(144), resolve(overlap = 144, systemBar = 144, threeButton = true))
        // 三键导航，系统已经让过（#771）
        assertEquals(chin(0), resolve(systemBar = 144, threeButton = true))
    }

    @Test
    fun emptyBarIsNotStackedOnAButtonBar() {
        assertEquals(padding(144), resolve(cornerKeys = false, overlap = 144, systemBar = 144))
        assertEquals(padding(0), resolve(cornerKeys = false, systemBar = 144))
        assertEquals(padding(0), resolve(cornerKeys = false, threeButton = true))
    }

    @Test
    fun adaptOffOnlyClearsTheOverlap() {
        assertEquals(padding(54), resolve(adapt = false, overlap = 54, systemBar = 54))
        assertEquals(padding(0), resolve(adapt = false, systemBar = 144, threeButton = true))
    }

    @Test
    fun floatingGameKeyboardNeedsNothing() {
        assertEquals(padding(0), resolve(floating = true, overlap = 144, systemBar = 144))
    }

    @Test
    fun overlapExcludesWhatTheSystemAlreadyCleared() {
        assertEquals(70, computeActualOverlapInset(navBarHeightPx = 70, gapBelowRootOnDisplayPx = 0))
        assertEquals(0, computeActualOverlapInset(navBarHeightPx = 144, gapBelowRootOnDisplayPx = 144))
        assertEquals(0, computeActualOverlapInset(navBarHeightPx = 70, gapBelowRootOnDisplayPx = 144))
    }
}
