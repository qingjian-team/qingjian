package app.qingjian.inputmethod.keyboard

import android.graphics.Rect
import android.view.View
import android.view.accessibility.AccessibilityEvent
import android.widget.Button
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.keyboard.RustKeyboardView.A11yNode
import kotlin.math.roundToInt
import org.json.JSONArray

// TalkBack 虚拟节点：取节点、悬停与发无障碍事件。

internal fun RustKeyboardView.currentA11yNodes(): List<A11yNode> {
    val h = handle
    if (destroyed || h == 0L) return emptyList()
    if (!a11yDirty) return cachedA11yNodes
    a11yDirty = false
    val json = Native.mobileAccessibilityNodes(h) ?: return emptyList()
    val parsed = ArrayList<A11yNode>()
    try {
        val arr = JSONArray(json)
        for (i in 0 until arr.length()) {
            val obj = arr.getJSONObject(i)
            val x = obj.optDouble("x", 0.0).roundToInt()
            val y = obj.optDouble("y", 0.0).roundToInt()
            val w = obj.optDouble("width", 0.0).roundToInt().coerceAtLeast(1)
            val hPx = obj.optDouble("height", 0.0).roundToInt().coerceAtLeast(1)
            parsed.add(
                A11yNode(
                    id = obj.optInt("id", i + 1),
                    label = obj.optString("label", ""),
                    role = obj.optString("role", "key"),
                    bounds = Rect(x, y, x + w, y + hPx),
                    active = obj.optBoolean("active", false),
                ),
            )
        }
    } catch (_: Throwable) {
        return cachedA11yNodes
    }
    cachedA11yNodes = parsed
    return parsed
}

internal fun RustKeyboardView.updateHoveredVirtualId(nextId: Int) {
    if (hoveredVirtualId == nextId) return
    val prev = hoveredVirtualId
    hoveredVirtualId = nextId
    if (nextId != View.NO_ID) {
        sendVirtualEvent(nextId, AccessibilityEvent.TYPE_VIEW_HOVER_ENTER)
    }
    if (prev != View.NO_ID) {
        sendVirtualEvent(prev, AccessibilityEvent.TYPE_VIEW_HOVER_EXIT)
    }
}

internal fun RustKeyboardView.sendVirtualEvent(virtualViewId: Int, eventType: Int) {
    val am = accessibilityManager ?: return
    if (!am.isEnabled) return
    val parent = parent ?: return
    @Suppress("DEPRECATION")
    val event = AccessibilityEvent.obtain(eventType)
    event.packageName = context.packageName
    event.className = Button::class.java.name
    event.setSource(this, virtualViewId)
    currentA11yNodes().firstOrNull { it.id == virtualViewId }?.let { node ->
        event.contentDescription = node.label
        event.text.add(node.label)
    }
    parent.requestSendAccessibilityEvent(this, event)
}
