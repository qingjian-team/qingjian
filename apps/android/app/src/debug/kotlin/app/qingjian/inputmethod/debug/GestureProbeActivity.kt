package app.qingjian.inputmethod.debug

import android.app.Activity
import android.graphics.Color
import android.os.Bundle
import android.text.InputType
import android.util.TypedValue
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/**
 * 只出现在 debug 包里的手势探针：一块多行输入框，用来验「删除键下滑删整行」这类
 * 需要多行文本的手势。release 包里没有这个 Activity。
 */
class GestureProbeActivity : Activity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val pad = TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            12f,
            resources.displayMetrics,
        ).toInt()

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, pad, pad, pad)
        }
        root.addView(
            TextView(this).apply {
                text = "Gesture probe: multi-line field"
                setTextColor(Color.DKGRAY)
            },
        )
        val field = EditText(this).apply {
            id = FIELD_ID
            inputType = InputType.TYPE_CLASS_TEXT or
                InputType.TYPE_TEXT_FLAG_MULTI_LINE or
                InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            minLines = 8
            maxLines = 8
            gravity = android.view.Gravity.TOP or android.view.Gravity.START
            setText("line1\nline2\nline3\nline4")
            setSelection(text.length)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 20f)
            setBackgroundColor(Color.rgb(250, 250, 250))
        }
        root.addView(field, LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            0,
            1f,
        ))
        setContentView(ScrollView(this).apply { addView(root) })
        field.requestFocus()
    }

    companion object {
        const val FIELD_ID = 0x7f0f0001
    }
}
