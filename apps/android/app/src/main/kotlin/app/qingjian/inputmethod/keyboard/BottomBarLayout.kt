package app.qingjian.inputmethod.keyboard

import android.content.Context
import android.graphics.Point
import android.os.Build
import android.provider.Settings as AndroidSettings
import android.view.View
import android.view.ViewTreeObserver
import android.view.WindowInsets
import android.view.WindowManager
import android.widget.LinearLayout
import app.qingjian.inputmethod.settings.BottomAction
import app.qingjian.inputmethod.theme.Palette
import kotlin.math.roundToInt

/**
 * 键盘底部怎么摆。
 *
 * - [showChin]：键盘下面接不接 40dp 的底栏（两个角的键画在里面）
 * - [chinInsetPx]：接底栏时，底栏再往下让出多少给系统导航栏
 * - [rootBottomPaddingPx]：不接底栏时，键盘直接让出多少给系统导航栏
 */
internal data class BottomBarMetrics(
    val showChin: Boolean,
    val chinInsetPx: Int,
    val rootBottomPaddingPx: Int,
)

/**
 * 系统底栏高过这个值（dp）就当它是按钮栏：手势条一般 14–24dp，三键导航与厂商给输入法加的底栏一般 44–56dp。
 * 按钮栏已经把键盘垫高，空的底栏不再接上去。
 */
internal const val TALL_NAV_BAR_DP = 36f

/**
 * 决定键盘底部怎么摆，游戏键盘什么都不要。
 *
 * 全面屏适配开着时：角上放了键就接底栏，不管哪种导航；两个角都空着时只在手势导航下接，留出握持的空白（#943），
 * 不要这段空白就关掉全面屏适配（#889）。让给导航栏的只有 [overlapInsetPx]，系统已经让过的不再让（#771）。
 */
internal fun resolveBottomBarLayout(
    fullscreenAdapt: Boolean,
    hasCornerKeys: Boolean,
    floating: Boolean,
    overlapInsetPx: Int,
    systemNavBarHeightPx: Int,
    threeButtonNav: Boolean,
    density: Float,
): BottomBarMetrics {
    if (floating) {
        return BottomBarMetrics(showChin = false, chinInsetPx = 0, rootBottomPaddingPx = 0)
    }
    val overlap = overlapInsetPx.coerceAtLeast(0)
    val tallThresholdPx = (TALL_NAV_BAR_DP * density).roundToInt()
    val hasTallSystemBar = threeButtonNav || maxOf(overlap, systemNavBarHeightPx.coerceAtLeast(0)) >= tallThresholdPx
    if (fullscreenAdapt && (hasCornerKeys || !hasTallSystemBar)) {
        return BottomBarMetrics(showChin = true, chinInsetPx = overlap, rootBottomPaddingPx = 0)
    }
    return BottomBarMetrics(showChin = false, chinInsetPx = 0, rootBottomPaddingPx = overlap)
}

/**
 * 键盘还被导航栏盖住多少像素：导航栏高度减去键盘底边到屏幕底边已经空出的 [gapBelowRootOnDisplayPx]。
 * 目标版本 35 起窗口铺到屏幕底边，空出 0；更早的系统自己把键盘放在导航栏上面，空出的正好是导航栏高度。
 */
internal fun computeActualOverlapInset(navBarHeightPx: Int, gapBelowRootOnDisplayPx: Int): Int =
    (navBarHeightPx.coerceAtLeast(0) - gapBelowRootOnDisplayPx.coerceAtLeast(0)).coerceAtLeast(0)

/** 读取 IME 窗口根 `WindowInsets` 里的系统导航栏底边高度（含不可见态，同 AOSP `InputMethodService`）。 */
internal fun extractWindowNavBarInset(insets: WindowInsets): Int = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
    insets.getInsetsIgnoringVisibility(WindowInsets.Type.navigationBars()).bottom
} else {
    @Suppress("DEPRECATION")
    insets.systemWindowInsetBottom
}

/** 读取屏幕级系统导航栏高度与屏幕物理高度（像素）。 */
internal fun displayMetricsAndNavBarPx(context: Context): Pair<Int, Int> {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        return runCatching {
            val metrics = context.getSystemService(WindowManager::class.java).currentWindowMetrics
            val nav = metrics.windowInsets
                .getInsetsIgnoringVisibility(WindowInsets.Type.navigationBars()).bottom
            metrics.bounds.height() to nav
        }.getOrDefault(context.resources.displayMetrics.heightPixels to 0)
    }
    @Suppress("DEPRECATION")
    val displayHeight = runCatching {
        val pt = Point()
        context.getSystemService(WindowManager::class.java).defaultDisplay.getRealSize(pt)
        pt.y
    }.getOrDefault(context.resources.displayMetrics.heightPixels)
    val id = context.resources.getIdentifier("navigation_bar_height", "dimen", "android")
    val nav = if (id > 0) context.resources.getDimensionPixelSize(id) else 0
    return displayHeight to nav
}

/** 当前系统是否启用三键或双键虚拟导航（Android 10+ AOSP `navigation_mode`：0 三键、1 双键、2 手势）。 */
internal fun isThreeButtonNavigation(context: Context): Boolean {
    val mode = runCatching {
        AndroidSettings.Secure.getInt(context.contentResolver, "navigation_mode", -1)
    }.getOrDefault(-1)
    return mode == 0 || mode == 1
}

/** 给键盘的根视图接上底栏，导航方式或系统底栏高度变了就重新摆，不重建键盘。 */
internal fun attachBottomBarInsets(
    root: LinearLayout,
    context: Context,
    palette: Palette,
    fullscreenAdapt: Boolean,
    floating: Boolean,
    left: BottomAction,
    right: BottomAction,
    onBottomAction: (BottomAction) -> Unit,
) {
    if (floating) return
    val density = context.resources.displayMetrics.density
    val bottomBar = BottomActionsView(context, palette, 0, left, right, onBottomAction)
    root.addView(bottomBar)
    val rootLoc = IntArray(2)
    var applied: BottomBarMetrics? = null
    var unchecked = true
    val maxReasonableSystemBarPx = (96f * density).roundToInt()

    /** 重算并摆好，返回有没有变。 */
    fun refresh(): Boolean {
        val windowNavBottom = root.rootWindowInsets?.let(::extractWindowNavBarInset) ?: 0
        val (displayHeightPx, displayNavBottom) = displayMetricsAndNavBarPx(context)
        val navHeightPx = maxOf(windowNavBottom, displayNavBottom)
        // 布局前没有屏幕坐标，先当系统已经让过，画之前再重算
        val gapBelowRootOnDisplay = if (root.isLaidOut && root.height > 0 && displayHeightPx > 0) {
            root.getLocationOnScreen(rootLoc)
            (displayHeightPx - (rootLoc[1] + root.height)).coerceAtLeast(0)
        } else {
            navHeightPx
        }
        val overlapInsetPx = computeActualOverlapInset(navHeightPx, gapBelowRootOnDisplay)
        val effectiveSystemBarPx = maxOf(
            navHeightPx,
            if (gapBelowRootOnDisplay <= maxReasonableSystemBarPx) gapBelowRootOnDisplay else 0,
        )
        val metrics = resolveBottomBarLayout(
            fullscreenAdapt = fullscreenAdapt,
            hasCornerKeys = left != BottomAction.NONE || right != BottomAction.NONE,
            floating = false,
            overlapInsetPx = overlapInsetPx,
            systemNavBarHeightPx = effectiveSystemBarPx,
            threeButtonNav = isThreeButtonNavigation(context),
            density = density,
        )
        if (metrics == applied) return false
        applied = metrics
        bottomBar.visibility = if (metrics.showChin) View.VISIBLE else View.GONE
        bottomBar.updateInset(metrics.chinInsetPx)
        root.setPadding(0, 0, 0, metrics.rootBottomPaddingPx)
        return true
    }

    refresh()
    // 系统通知导航栏变化时窗口高度可能已经量完，布局过程中再请求布局也会被丢掉，
    // 所以这两处只记下来，统一在画之前重算；变了就不画这一帧，重新布局后再画
    root.setOnApplyWindowInsetsListener { view, insets ->
        unchecked = true
        view.onApplyWindowInsets(insets)
    }
    root.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> unchecked = true }
    val beforeDraw = ViewTreeObserver.OnPreDrawListener {
        val changed = unchecked && refresh()
        unchecked = false
        !changed
    }
    root.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
        override fun onViewAttachedToWindow(v: View) {
            unchecked = true
            v.viewTreeObserver.addOnPreDrawListener(beforeDraw)
            v.requestApplyInsets()
        }

        override fun onViewDetachedFromWindow(v: View) {
            v.viewTreeObserver.removeOnPreDrawListener(beforeDraw)
        }
    })
}
