package app.qingjian.inputmethod.service

import android.os.Build
import android.view.View
import android.view.Window
import android.view.WindowInsetsController

/**
 * 键盘窗口底下的导航栏按钮用深色还是浅色：[lightBackground] 是浅色底板，按钮要深色才看得清。
 * 系统缺省会在按钮底下垫一层半透明的底色，关掉它，露出键盘的底板。
 */
internal fun Window.setNavigationBarIcons(lightBackground: Boolean) {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) isNavigationBarContrastEnforced = false
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        val mask = WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        insetsController?.setSystemBarsAppearance(if (lightBackground) mask else 0, mask)
        return
    }
    @Suppress("DEPRECATION")
    decorView.systemUiVisibility = decorView.systemUiVisibility.let { flags ->
        val light = View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
        if (lightBackground) flags or light else flags and light.inv()
    }
}
