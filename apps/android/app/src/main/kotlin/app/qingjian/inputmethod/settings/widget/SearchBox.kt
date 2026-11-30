package app.qingjian.inputmethod.settings.widget

import android.annotation.SuppressLint
import android.content.Context
import android.text.Editable
import android.text.TextWatcher
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.LinearLayout
import app.qingjian.inputmethod.panel.base.PanelIcons.Icon

/**
 * 圆角搜索框：左边放大镜，有字时右边一个清除钮。字一变就交给 [onChange]（停手多久再查由调用方定）；
 * 回车键是「搜索」，结果已经跟着打字出来，按下只收起键盘。
 */
@SuppressLint("ViewConstructor")
class SearchBox(context: Context, ui: SettingsWidgets, hint: String, private val onChange: (String) -> Unit) : LinearLayout(context) {
    val field = EditText(context)

    private val clear = ui.icon(Icon.CLEAR, ui.colors.faint, 20f)

    init {
        orientation = HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        background = ui.rounded(ui.colors.field, 22f)
        setPadding(ui.dp(14), 0, ui.dp(10), 0)
        minimumHeight = ui.dp(44)
        addView(ui.icon(Icon.SEARCH, ui.colors.faint, 18f))
        field.apply {
            this.hint = hint
            setHintTextColor(ui.colors.faint)
            setTextColor(ui.colors.text)
            textSize = 15f
            isSingleLine = true
            background = null
            imeOptions = EditorInfo.IME_ACTION_SEARCH
            setPadding(ui.dp(8), 0, ui.dp(8), 0)
            setOnEditorActionListener { view, _, _ ->
                context.getSystemService(InputMethodManager::class.java)?.hideSoftInputFromWindow(view.windowToken, 0)
                true
            }
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) = Unit
                override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) = Unit
                override fun afterTextChanged(s: Editable?) {
                    val text = s?.toString().orEmpty()
                    clear.visibility = if (text.isEmpty()) View.GONE else View.VISIBLE
                    onChange(text)
                }
            })
        }
        addView(field, LayoutParams(0, WRAP_CONTENT, 1f))
        clear.visibility = View.GONE
        clear.contentDescription = context.getString(android.R.string.cancel)
        clear.setOnClickListener { field.setText("") }
        addView(clear)
    }
}
