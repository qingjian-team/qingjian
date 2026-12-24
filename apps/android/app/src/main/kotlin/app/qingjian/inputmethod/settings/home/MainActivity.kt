package app.qingjian.inputmethod.settings.home

import android.app.Activity
import android.graphics.Bitmap
import android.os.Bundle
import android.util.Log
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.core.BundledData
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.core.store.AppUpdate
import app.qingjian.inputmethod.settings.Settings
import app.qingjian.inputmethod.settings.widget.Screen
import app.qingjian.inputmethod.settings.widget.SettingsWidgets
import app.qingjian.inputmethod.theme.AppColors
import java.io.File
import kotlin.concurrent.thread
import kotlin.math.roundToInt

/** App 的启动页：整个 App 只有 [HomePage] 这一页，各项点进二级页。 */
class MainActivity : Activity() {
    private lateinit var ui: SettingsWidgets
    private lateinit var home: HomePage
    private var screen: Screen? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // 进 App 时按「外观」对一次 App 自己的深浅色：设置可能是别处改的（值没变时系统不做事）
        Settings.load(this).appearance.applyToApp(this)
        ui = SettingsWidgets(this, AppColors.of(this))
        home = HomePage(this, ui, ::show) { screen?.highlight(it) }
        show()
        if (intent?.getBooleanExtra(EXTRA_M2_BENCH, false) == true) {
            runM2Bench()
        }
    }

    private fun runM2Bench() {
        val app = applicationContext
        val dm = resources.displayMetrics
        val density = dm.density
        val widthPt = dm.widthPixels / density
        val heightPt = 266f
        val bmpW = (widthPt * density).roundToInt().coerceAtLeast(1)
        val bmpH = (heightPt * density).roundToInt().coerceAtLeast(1)
        thread(name = "qingjian-m2-bench") {
            val dataDir = BundledData.ensure(app)
            val userDir = File(app.filesDir, "user-bench").apply { mkdirs() }
            val bmp = Bitmap.createBitmap(bmpW, bmpH, Bitmap.Config.ARGB_8888)
            val report = try {
                Native.mobileBench(dataDir.path, userDir.path, widthPt, heightPt, density, false, bmp)
                    ?: "ERROR: null report"
            } finally {
                bmp.recycle()
            }
            File(app.filesDir, "m2-bench.txt").writeText(report)
            Log.i("qingjian-m2-bench", report)
        }
    }

    private companion object {
        const val EXTRA_M2_BENCH = "m2_bench"
    }

    /** 回到前台时：数据变了才重建，滚动位置保留；满足 24 小时间隔时后台检查一次更新。 */
    override fun onResume() {
        super.onResume()
        AppUpdate.checkInBackgroundIfDue(this) {
            if (!isFinishing && !isDestroyed && home.stale()) show()
        }
    }

    /** 从系统设置回来、选输入法的弹窗关掉、从二级页回来：数据变了才重建，滚动位置保留。 */
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus && home.stale()) show()
    }

    private fun show() {
        val scrolled = screen?.scroll?.scrollY ?: 0
        val screen = Screen(this, ui, getString(R.string.app_name), null)
        home.build().forEach(screen.column::addView)
        this.screen = screen
        setContentView(screen.root)
        if (scrolled > 0) screen.restore(scrolled)
    }
}
