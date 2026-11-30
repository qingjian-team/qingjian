package app.qingjian.inputmethod.theme

import android.content.Context
import android.content.res.Configuration

/**
 * App 页面的配色：浅灰底、白色大圆角卡片、滚动后浮起的半透明顶栏，只用一个竹青色做强调（厂商不给应用系统强调色，所以固定）；
 * 与键盘的 [Palette] 分开；深浅色按「外观」设置（Android 12 起，见 [Appearance.applyToApp]），更早的系统跟随系统。
 */
class AppColors(
    val background: Int,
    val surface: Int,
    /** 滚动后浮起的顶栏底色（半透明）。 */
    val bar: Int,
    val text: Int,
    val secondary: Int,
    /** 箭头、占位字这类最弱的灰。 */
    val faint: Int,
    val divider: Int,
    val brand: Int,
    val onBrand: Int,
    /** 品牌色的浅底：选中的方案块、标签底。 */
    val brandSoft: Int,
    /** 设置入口前小图标块的底色。 */
    val tile: Int,
    /** 次要入口（数据与隐私、关于）的图标块底色。 */
    val tileMuted: Int,
    /** 开关关着时的轨道、分段控件的槽。 */
    val fill: Int,
    /** 生词本「生词」标签的字色（底色是它的淡色）。 */
    val fresh: Int,
    /** 清空、清除密钥这类危险操作的字色。 */
    val danger: Int,
    /** 按下时整行变的底色。 */
    val press: Int,
    /** 搜索框、试打框这类凹进去的底。 */
    val field: Int,
    /** 底部选项单与提示条的底。 */
    val sheet: Int,
    /** 选项单后面压暗页面的那层。 */
    val scrim: Int,
    val dark: Boolean,
) {
    companion object {
        fun of(context: Context): AppColors {
            val night = context.resources.configuration.uiMode and
                Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
            return if (night) DARK else LIGHT
        }

        private val LIGHT = AppColors(
            background = 0xFFF3F4F2.toInt(),
            surface = 0xFFFFFFFF.toInt(),
            bar = 0xDBF3F4F2.toInt(),
            text = 0xFF1A1C1A.toInt(),
            secondary = 0x8C1A1C1A.toInt(),
            faint = 0x4D1A1C1A.toInt(),
            divider = 0x0F000000,
            brand = 0xFF336F33.toInt(),
            onBrand = 0xFFFFFFFF.toInt(),
            brandSoft = 0x1A336F33,
            tile = 0xFF336F33.toInt(),
            tileMuted = 0xFF6E7787.toInt(),
            fill = 0xFFE2E4E1.toInt(),
            fresh = 0xFFC2410C.toInt(),
            danger = 0xFFD92D35.toInt(),
            press = 0x0D000000,
            field = 0x0D000000,
            sheet = 0xFFFFFFFF.toInt(),
            scrim = 0x52000000,
            dark = false,
        )

        private val DARK = AppColors(
            background = 0xFF0B0C0B.toInt(),
            surface = 0xFF1B1D1B.toInt(),
            bar = 0xDB0B0C0B.toInt(),
            text = 0xFFECEEEB.toInt(),
            secondary = 0x8CECEEEB.toInt(),
            faint = 0x47ECEEEB,
            divider = 0x0FFFFFFF,
            brand = 0xFF6FAE6A.toInt(),
            onBrand = 0xFFFFFFFF.toInt(),
            brandSoft = 0x296FAE6A,
            tile = 0xFF4E8F4A.toInt(),
            tileMuted = 0xFF5A6270.toInt(),
            fill = 0xFF3A3D3A.toInt(),
            fresh = 0xFFFF9F5A.toInt(),
            danger = 0xFFFF6369.toInt(),
            press = 0x0FFFFFFF,
            field = 0x14FFFFFF,
            sheet = 0xFF222422.toInt(),
            scrim = 0x8C000000.toInt(),
            dark = true,
        )
    }
}
