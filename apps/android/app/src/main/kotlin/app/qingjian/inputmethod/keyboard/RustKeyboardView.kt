package app.qingjian.inputmethod.keyboard

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.ColorSpace
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Typeface
import android.hardware.HardwareBuffer
import android.os.Build
import android.os.Bundle
import android.os.Debug
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.text.TextPaint
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityManager
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeProvider
import android.widget.Button
import android.widget.PopupWindow
import app.qingjian.inputmethod.BuildConfig
import app.qingjian.inputmethod.core.AppLog
import app.qingjian.inputmethod.core.BundledData
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.panel.VoicePanel
import app.qingjian.inputmethod.panel.VoiceSurface
import app.qingjian.inputmethod.settings.Settings
import app.qingjian.inputmethod.settings.ToolbarTool
import app.qingjian.inputmethod.theme.Palette
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import kotlin.concurrent.thread
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * 全自绘移动端键盘的 Android 薄壳视图（Phase 3 / M2）。
 *
 * 布局、多点手势、候选条与脏矩形栅格化全部在 Rust `qingjian-mobile` 内完成；
 * 本视图只负责转发 `MotionEvent`、按键即时触觉、通过 `AndroidBitmap_lockPixels` 零拷贝局部回写复用位图并贴屏。
 */
class RustKeyboardView(
    context: Context,
    internal var settings: Settings,
    internal var dark: Boolean,
    internal val host: Host,
) : View(context) {
    interface Host {
        fun onCommitText(text: String)
        fun onDeleteBackward(count: Int)
        fun onMoveCursor(delta: Int)
        fun onEditAction(code: String)
        fun onClearBeforeCursor()
        fun onNewline()
        fun onSwitchInputMethod()
        fun onHideKeyboard()
        fun onOpenSettings()
        fun onOpenVoice()
        fun onOpenTranslate()
        fun onOpenClipboard(phrasesFirst: Boolean)
        fun onSetSetting(key: String, value: String)
        fun onHeightPercentChanged(percent: Int, commit: Boolean)
        fun onCopyToClipboard(text: String)
        fun onClipboardChanged()
        fun onVoiceHoldStart(): Boolean
        fun onRequestSurrounding(): Pair<String, String>?
        fun onCommitImage(path: String)
        fun onSaveImage(path: String)
        fun onPreviewImage(path: String)
        fun onCommitPair(text: String, back: Int)
        fun onSkipCloser(closer: String)
        fun onDeletePair(open: String, close: String)
        fun onDropStalePreedit(versions: List<String>)
        fun onSetComposingText(preedit: String)
        fun onClearComposingText()
        fun onFinishComposingText()
        fun onShowNotice(text: String)
        fun onPrepareBackspace()
        fun onDeleteLine()
        fun onDeleteWord()
        fun onDeleteDragSteps(steps: Int)
        fun onEndDeleteDrag()
        fun onToggleGameKeyboard()
        fun onTranslateRequest(seq: Long, source: String, target: String, text: String)
        fun onTranslateCancel()
    }

    internal val density = resources.displayMetrics.density
    internal val mainHandler = Handler(Looper.getMainLooper())
    internal val dirtyOut = IntArray(4)

    internal var handle = 0L
    internal var generation = 0
    internal var bitmap: Bitmap? = null
    internal val hwBuffers = arrayOfNulls<HardwareBuffer>(2)
    internal val hwBitmaps = arrayOfNulls<Bitmap>(2)
    internal val hwSlotDirty = Array(2) { Rect() }
    internal val hwSlotInitialized = BooleanArray(2)
    internal var hwActiveSlot = 0
    internal var hwWidth = 0
    internal var hwHeight = 0
    internal var hwDisabled = false
    internal var destroyed = false
    /** 键盘窗口当前是否处于可见态（由 IME `onStartInputView`/`onWindowShown` 与 `onFinishInputView`/`onWindowHidden` 驱动，避免隐藏态向 Surface 推帧导致回桌面闪烁 #1199）。 */
    internal var windowVisible = false
    /** 窗口隐藏期间累积了待渲染的状态变更，重新可见首帧合并补画一次。 */
    internal var pendingRender = false
    internal var returnLabel: String = DEFAULT_RETURN_LABEL
    internal var pendingContactsJson: String? = null
    internal var pendingContactDetails: Boolean = settings.contactDetails
    internal data class PendingInputContext(
        val directInput: Boolean,
        val plainPunctuation: Boolean,
        val privateInput: Boolean,
        val numbers: Boolean,
    )
    internal var pendingInputContext: PendingInputContext? = null
    internal var pendingHasSelection: Boolean = false
    internal var pendingGameKeyboard: Int = -1
    internal var pendingToolsReplaced: Boolean = false
    internal var pendingCloudJson: String? = null
    internal var pendingGlossFillJson: String? = null
    internal var pendingMetered: Boolean = true
    internal var pendingCodeInputMode: Boolean = false
    internal var pendingOpenFunctionsTab: Int? = null
    internal var lastAcceptsSuggestions: Boolean = true
    internal var predictionPolling: Boolean = false
    internal var surroundingSent: Boolean = false
    var onStripStateChanged: (() -> Unit)? = null
    internal var resizePointerId = -1
    internal var resizeStartRawY = 0f
    internal var resizeDownX = 0f
    internal var resizeDownY = 0f
    internal var resizeDragged = false
    internal var voiceActions: VoicePanel.Actions? = null
    private var scheduledTickAtMs = 0L
    internal var lastComposingPreedit = ""
    internal val sentPreedits = ArrayDeque<String>()
    internal var composingLost = false
    internal var activeTouchPointers = 0
    internal var extraTopHeightDp = 0f

    internal data class ClipboardImageSlot(
        val path: String,
        val rect: RectF,
        val clipTop: Float,
        val clipBottom: Float,
    )
    internal var visibleClipImages: List<ClipboardImageSlot> = emptyList()
    internal val clipThumbnails = HashMap<String, Bitmap?>()
    internal val clipThumbRect = RectF()
    internal val clipBgPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    internal var palette: Palette = Palette.of(settings.theme, dark)
    internal val choicePopupOverlay = RustChoicePopupOverlay(this)

    // Debug 实时性能 HUD（仅 BuildConfig.DEBUG 在键盘正上方独立占一条 16dp 栏，不遮挡拼音与工具栏）
    val hudOffsetPx: Int
        get() = if (BuildConfig.DEBUG) (HUD_HEIGHT_DP * density).roundToInt() else 0
    val stripHeightPx: Int
        get() = (STRIP_HEIGHT_DP * maxOf(1f, settings.textSize.scale) * density).roundToInt()
    val toolbarEdgeWidthPx: Int
        get() = (TOOLBAR_EDGE_DP * density).roundToInt()
    internal var lastTouchMs = 0f
    internal var lastRenderMs = 0f
    internal var lastDirtyPct = 0
    internal var peakFrameMs = 0f
    internal var peakWindowStartMs = 0L
    internal var lastMemSampleMs = 0L
    @Volatile
    internal var memSampling = false
    @Volatile
    internal var rssMb = 0f
    @Volatile
    internal var nativeMb = 0f
    internal val hudRect = RectF()
    internal val hudBgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = 0xFF1A1D23.toInt()
    }
    internal val hudTextPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = 0xFFE8F5E9.toInt()
        typeface = Typeface.MONOSPACE
        textSize = 9.5f * density
    }

    internal data class A11yNode(
        val id: Int,
        val label: String,
        val role: String,
        val bounds: Rect,
        val active: Boolean,
    )

    internal val accessibilityManager =
        context.getSystemService(Context.ACCESSIBILITY_SERVICE) as? AccessibilityManager
    internal var cachedA11yNodes: List<A11yNode> = emptyList()
    internal var a11yDirty = true
    internal var hoveredVirtualId = View.NO_ID
    private var focusedVirtualId = View.NO_ID
    private val screenLoc = IntArray(2)

    private val nodeProvider = object : AccessibilityNodeProvider() {
        override fun createAccessibilityNodeInfo(virtualViewId: Int): AccessibilityNodeInfo? {
            if (destroyed || handle == 0L) return null
            if (virtualViewId == HOST_VIEW_ID) {
                @Suppress("DEPRECATION")
                val info = AccessibilityNodeInfo.obtain(this@RustKeyboardView)
                onInitializeAccessibilityNodeInfo(info)
                for (node in currentA11yNodes()) {
                    info.addChild(this@RustKeyboardView, node.id)
                }
                return info
            }
            val node = currentA11yNodes().firstOrNull { it.id == virtualViewId } ?: return null
            @Suppress("DEPRECATION")
            val info = AccessibilityNodeInfo.obtain(this@RustKeyboardView, virtualViewId)
            info.packageName = context.packageName
            info.className = Button::class.java.name
            info.contentDescription = node.label
            info.text = node.label
            info.isEnabled = true
            info.isClickable = true
            info.isFocusable = true
            info.isVisibleToUser = true
            info.isSelected = node.active
            info.isAccessibilityFocused = focusedVirtualId == virtualViewId
            val topOff = hudOffsetPx
            @Suppress("DEPRECATION")
            info.setBoundsInParent(
                Rect(
                    node.bounds.left,
                    node.bounds.top + topOff,
                    node.bounds.right,
                    node.bounds.bottom + topOff,
                ),
            )
            getLocationOnScreen(screenLoc)
            info.setBoundsInScreen(
                Rect(
                    screenLoc[0] + node.bounds.left,
                    screenLoc[1] + node.bounds.top + topOff,
                    screenLoc[0] + node.bounds.right,
                    screenLoc[1] + node.bounds.bottom + topOff,
                ),
            )
            info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_CLICK)
            if (focusedVirtualId == virtualViewId) {
                info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_CLEAR_ACCESSIBILITY_FOCUS)
            } else {
                info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_ACCESSIBILITY_FOCUS)
            }
            return info
        }

        override fun performAction(virtualViewId: Int, action: Int, arguments: Bundle?): Boolean {
            if (destroyed || handle == 0L) return false
            if (virtualViewId == HOST_VIEW_ID) {
                return performAccessibilityAction(action, arguments)
            }
            val node = currentA11yNodes().firstOrNull { it.id == virtualViewId } ?: return false
            return when (action) {
                AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS -> {
                    if (focusedVirtualId == virtualViewId) return false
                    focusedVirtualId = virtualViewId
                    invalidate()
                    sendVirtualEvent(virtualViewId, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED)
                    true
                }
                AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS -> {
                    if (focusedVirtualId != virtualViewId) return false
                    focusedVirtualId = View.NO_ID
                    invalidate()
                    sendVirtualEvent(virtualViewId, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED)
                    true
                }
                AccessibilityNodeInfo.ACTION_CLICK -> {
                    val cx = node.bounds.exactCenterX()
                    val cy = node.bounds.exactCenterY()
                    val now = SystemClock.uptimeMillis()
                    handleOutcome(Native.mobileOnTouch(handle, A11Y_POINTER_ID, PHASE_DOWN, cx, cy, now))
                    handleOutcome(Native.mobileOnTouch(handle, A11Y_POINTER_ID, PHASE_UP, cx, cy, now + 10L))
                    sendVirtualEvent(virtualViewId, AccessibilityEvent.TYPE_VIEW_CLICKED)
                    true
                }
                else -> false
            }
        }
    }

    private val tickRunnable = Runnable {
        scheduledTickAtMs = 0L
        val h = handle
        if (destroyed || h == 0L) return@Runnable
        handleOutcome(Native.mobileOnTick(h, SystemClock.uptimeMillis()))
    }

    internal val predictionPollRunnable: Runnable = object : Runnable {
        override fun run() {
            val h = handle
            if (destroyed || h == 0L || !Native.mobilePredictionActive(h)) {
                predictionPolling = false
                surroundingSent = false
                return
            }
            if (Native.mobilePollPrediction(h)) {
                renderDirty()
            }
            mainHandler.postDelayed(this, PREDICTION_POLL_MS)
        }
    }

    init {
        isClickable = true
        isFocusable = false
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_YES
        live += this
    }

    override fun getAccessibilityNodeProvider(): AccessibilityNodeProvider = nodeProvider

    override fun dispatchHoverEvent(event: MotionEvent): Boolean {
        val am = accessibilityManager
        if (am == null || !am.isTouchExplorationEnabled || destroyed || handle == 0L) {
            return super.dispatchHoverEvent(event)
        }
        return when (event.actionMasked) {
            MotionEvent.ACTION_HOVER_ENTER, MotionEvent.ACTION_HOVER_MOVE -> {
                val hx = event.x.roundToInt()
                val hy = (event.y - hudOffsetPx).roundToInt()
                val hitId = currentA11yNodes()
                    .firstOrNull { it.bounds.contains(hx, hy) }
                    ?.id ?: View.NO_ID
                updateHoveredVirtualId(hitId)
                hitId != View.NO_ID
            }
            MotionEvent.ACTION_HOVER_EXIT -> {
                if (hoveredVirtualId != View.NO_ID) {
                    updateHoveredVirtualId(View.NO_ID)
                    true
                } else {
                    false
                }
            }
            else -> false
        }
    }

    /** 热同步全部键盘设置与深浅外观，无需销毁重建底层 Rust 引擎。 */
    fun syncSettings(next: Settings, nextDark: Boolean) {
        val heightChanged = next.heightPercent != settings.heightPercent ||
            next.textSize != settings.textSize
        val layoutChanged = next.layout != settings.layout
        settings = next
        dark = nextDark
        palette = Palette.of(next.theme, nextDark)
        choicePopupOverlay.updatePalette(palette)
        val h = handle
        if (destroyed || h == 0L) return
        applySettingsToHandle(h, next, nextDark)
        if (layoutChanged) {
            choicePopupOverlay.dismiss()
            Native.mobileSetMode(h, layoutToMode(next.layout))
        }
        if (heightChanged) {
            choicePopupOverlay.dismiss()
            requestLayout()
        } else if (width > 0 && height > hudOffsetPx) {
            Native.mobileResize(
                h,
                width / density,
                (height - hudOffsetPx) / density,
                density,
                next.inputOptions.fullWidthPunctuation,
                next.heightPercent,
            )
            ensureSurface(h)
        }
        renderDirty()
    }

    /** 同步 IME 窗口可见状态：隐藏时停掉定时器、云联想轮询和浮层气泡并门控渲染；重新可见时补画一帧并接回轮询（#1199）。 */
    fun setWindowVisible(visible: Boolean) {
        if (windowVisible == visible) {
            if (visible) resumeAfterHidden()
            return
        }
        windowVisible = visible
        if (visible) resumeAfterHidden() else pauseWhileHidden()
    }

    private fun pauseWhileHidden() {
        cancelTick()
        stopPredictionPolling()
        choicePopupOverlay.dismiss()
    }

    /** 隐藏期间攒下的渲染合并补画一帧，并接回被停掉的云联想轮询。 */
    private fun resumeAfterHidden() {
        if (!canRenderNow()) return
        if (pendingRender || !hasRenderedFrame()) renderDirty()
        updatePredictionPolling(handle)
    }

    /** 更新回车键文案（随输入框 `imeOptions` 变化）。 */
    fun setReturnLabel(label: String?) {
        val next = label?.trim()?.takeIf { it.isNotEmpty() } ?: DEFAULT_RETURN_LABEL
        returnLabel = next
        val h = handle
        if (h != 0L) {
            Native.mobileSetReturnLabel(h, next)
            renderDirty()
        }
    }

    /** 销毁底层 Rust 句柄与复用位图。 */
    fun destroy() {
        if (destroyed) return
        destroyed = true
        live -= this
        generation++
        cancelTick()
        stopPredictionPolling()
        choicePopupOverlay.dismiss()
        val h = handle
        handle = 0L
        if (h != 0L) {
            Native.mobileDestroy(h)
        }
        bitmap?.recycle()
        bitmap = null
        clearClipThumbnails()
        releaseHardwareBuffers()
    }

    /** 导出前把内存中的学习数据落盘（清空组句并 flush）。 */
    private fun flushLearning() {
        val h = handle
        if (!destroyed && h != 0L) {
            Native.mobileReset(h)
        }
    }

    /** 清空学习数据前卸下底层句柄，避免旧内存数据写回覆盖删除结果。 */
    private fun unloadHandle() {
        generation++
        cancelTick()
        stopPredictionPolling()
        choicePopupOverlay.dismiss()
        val h = handle
        handle = 0L
        if (h != 0L) {
            Native.mobileDestroy(h)
        }
    }

    /** 清空学习数据后按当前尺寸重新装配底层句柄。 */
    private fun reloadHandle() {
        if (destroyed || handle != 0L) return
        val kbH = height - hudOffsetPx
        if (width > 0 && kbH > 0) {
            createAsync(width / density, kbH / density)
        }
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val widthPx = MeasureSpec.getSize(widthMeasureSpec)
        val stripDp = STRIP_HEIGHT_DP * maxOf(1f, settings.textSize.scale)
        val heightDp = stripDp + (4f * ROW_HEIGHT_DP * settings.heightPercent / 100f + 8f) + extraTopHeightDp
        val heightPx = (heightDp * density).roundToInt() + hudOffsetPx
        setMeasuredDimension(widthPx, heightPx)
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        val kbH = h - hudOffsetPx
        if (w <= 0 || kbH <= 0 || destroyed) return
        val widthPt = w / density
        val heightPt = kbH / density
        val current = handle
        if (current == 0L) {
            createAsync(widthPt, heightPt)
        } else {
            choicePopupOverlay.dismiss()
            Native.mobileResize(
                current,
                widthPt,
                heightPt,
                density,
                settings.inputOptions.fullWidthPunctuation,
                settings.heightPercent,
            )
            ensureSurface(current)
            renderDirty()
        }
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        val h = handle
        if (destroyed || h == 0L) return true
        val topOff = hudOffsetPx.toFloat()
        if (event.actionMasked == MotionEvent.ACTION_DOWN && event.y < topOff) return true
        if (handleResizeDragTouch(h, event)) return true
        // 与 tickRunnable 使用同一 uptimeMillis 时钟，避免硬件触摸时间戳与主线程时钟漂移
        val timeMs = SystemClock.uptimeMillis()
        val t0 = if (BuildConfig.DEBUG) System.nanoTime() else 0L
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                activeTouchPointers = event.pointerCount
                val idx = event.actionIndex
                val packed = Native.mobileOnTouch(
                    h,
                    event.getPointerId(idx),
                    PHASE_DOWN,
                    event.getX(idx),
                    (event.getY(idx) - topOff).coerceAtLeast(0f),
                    timeMs,
                )
                if (BuildConfig.DEBUG) {
                    recordTouchLatency((System.nanoTime() - t0) / 1_000_000f)
                }
                handleOutcome(packed)
            }
            MotionEvent.ACTION_MOVE -> {
                var needsRender = false
                var hasCommands = false
                var haptic = false
                var hapticHold = false
                var nextTick = 0L
                val count = event.pointerCount
                val histCount = event.historySize
                val timeOffset = timeMs - event.eventTime
                for (hIdx in 0 until histCount) {
                    val histTime = (event.getHistoricalEventTime(hIdx) + timeOffset).coerceAtMost(timeMs)
                    for (i in 0 until count) {
                        val packed = Native.mobileOnTouch(
                            h,
                            event.getPointerId(i),
                            PHASE_MOVE,
                            event.getHistoricalX(i, hIdx),
                            event.getHistoricalY(i, hIdx) - topOff,
                            histTime,
                        )
                        if ((packed and FLAG_HAPTIC) != 0L) haptic = true
                        if ((packed and FLAG_HAPTIC_HOLD) != 0L) hapticHold = true
                        if ((packed and FLAG_NEEDS_RENDER) != 0L) needsRender = true
                        if ((packed and FLAG_HAS_COMMANDS) != 0L) hasCommands = true
                        val tick = (packed ushr 32) and 0xFFFF_FFFFL
                        if (tick > 0L && (nextTick == 0L || tick < nextTick)) nextTick = tick
                    }
                }
                for (i in 0 until count) {
                    val packed = Native.mobileOnTouch(
                        h,
                        event.getPointerId(i),
                        PHASE_MOVE,
                        event.getX(i),
                        event.getY(i) - topOff,
                        timeMs,
                    )
                    if ((packed and FLAG_HAPTIC) != 0L) haptic = true
                    if ((packed and FLAG_HAPTIC_HOLD) != 0L) hapticHold = true
                    if ((packed and FLAG_NEEDS_RENDER) != 0L) needsRender = true
                    if ((packed and FLAG_HAS_COMMANDS) != 0L) hasCommands = true
                    val tick = (packed ushr 32) and 0xFFFF_FFFFL
                    if (tick > 0L && (nextTick == 0L || tick < nextTick)) nextTick = tick
                }
                applyOutcome(haptic, hapticHold, needsRender, hasCommands, nextTick)
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                activeTouchPointers = (event.pointerCount - 1).coerceAtLeast(0)
                val idx = event.actionIndex
                val packed = Native.mobileOnTouch(
                    h,
                    event.getPointerId(idx),
                    PHASE_UP,
                    event.getX(idx),
                    event.getY(idx) - topOff,
                    timeMs,
                )
                if (BuildConfig.DEBUG) {
                    recordTouchLatency((System.nanoTime() - t0) / 1_000_000f)
                }
                handleOutcome(packed)
            }
            MotionEvent.ACTION_CANCEL -> {
                activeTouchPointers = 0
                var needsRender = false
                var hasCommands = false
                val count = event.pointerCount
                for (i in 0 until count) {
                    val packed = Native.mobileOnTouch(
                        h,
                        event.getPointerId(i),
                        PHASE_CANCEL,
                        event.getX(i),
                        event.getY(i) - topOff,
                        timeMs,
                    )
                    if ((packed and FLAG_NEEDS_RENDER) != 0L) needsRender = true
                    if ((packed and FLAG_HAS_COMMANDS) != 0L) hasCommands = true
                }
                applyOutcome(haptic = false, hapticHold = false, needsRender = needsRender, hasCommands = hasCommands, nextTickMs = 0L)
            }
        }
        return true
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        resumeAfterHidden()
    }

    override fun onWindowVisibilityChanged(visibility: Int) {
        super.onWindowVisibilityChanged(visibility)
        if (visibility == View.VISIBLE) resumeAfterHidden() else pauseWhileHidden()
    }

    override fun onDraw(canvas: Canvas) {
        if (pendingRender && canRenderNow()) {
            renderDirty(invalidateView = false)
        }
        if (BuildConfig.DEBUG) {
            drawDebugHud(canvas)
        }
        val bmp = if (useHardwareBufferPath()) hwBitmaps[hwActiveSlot] else bitmap
        if (bmp != null && !bmp.isRecycled) {
            canvas.drawBitmap(bmp, 0f, hudOffsetPx.toFloat(), null)
        }
        drawClipboardThumbnails(canvas)
    }

    override fun onDetachedFromWindow() {
        cancelTick()
        stopPredictionPolling()
        choicePopupOverlay.dismiss()
        super.onDetachedFromWindow()
    }

    internal data class ChoicePopupItem(val title: String, val note: String, val fresh: Boolean)

    internal fun scheduleTick(delayMs: Long) {
        if (delayMs <= 0L || destroyed || handle == 0L) {
            cancelTick()
            return
        }
        val now = SystemClock.uptimeMillis()
        val targetAt = now + delayMs
        // 高刷新率（120/240Hz）触摸微抖动会高频触发 ACTION_MOVE；
        // 若已有更早或同刻的定时器排队，不反复取消重排，彻底杜绝长按连删被饿死。
        if (scheduledTickAtMs != 0L && scheduledTickAtMs <= targetAt + 2L) {
            return
        }
        mainHandler.removeCallbacks(tickRunnable)
        scheduledTickAtMs = targetAt
        mainHandler.postDelayed(tickRunnable, delayMs)
    }

    internal fun cancelTick() {
        scheduledTickAtMs = 0L
        mainHandler.removeCallbacks(tickRunnable)
    }

    companion object {
        /** 进程里存活的自绘键盘视图（与设置页同进程，供导出/清空学习数据时协同落盘与重载）。只在主线程用。 */
        private val live = mutableSetOf<RustKeyboardView>()

        /** 导出学习数据前把所有存活的 Rust 键盘学习数据落盘。主线程调。 */
        fun flushAll() = live.toList().forEach(RustKeyboardView::flushLearning)

        /** 清空学习数据前卸下所有存活的 Rust 键盘句柄，避免旧内存数据回写。主线程调。 */
        fun unloadAll() = live.toList().forEach(RustKeyboardView::unloadHandle)

        /** 清空学习数据后重新装配所有存活的 Rust 键盘句柄。主线程调。 */
        fun reloadAll() = live.toList().forEach(RustKeyboardView::reloadHandle)

        private const val DEFAULT_RETURN_LABEL = ""
        const val STRIP_HEIGHT_DP = 62f
        const val TOOLBAR_EDGE_DP = 62f
        const val ROW_HEIGHT_DP = 54f
        const val HUD_HEIGHT_DP = 16f
        const val PREDICTION_POLL_MS = 100L

        const val MODE_QWERTY = 0
        const val MODE_NINE_KEY = 1
        const val MODE_FOURTEEN_KEY = 3
        const val MODE_SHUANGPIN = 4
        const val MODE_WUBI = 5
        const val MODE_ZHUYIN = 6

        const val PHASE_DOWN = 0
        const val PHASE_MOVE = 1
        const val PHASE_UP = 2
        const val PHASE_CANCEL = 3

        const val FLAG_HAPTIC = 1L shl 0
        const val FLAG_NEEDS_RENDER = 1L shl 1
        const val FLAG_HAS_COMMANDS = 1L shl 2
        const val FLAG_HAPTIC_HOLD = 1L shl 3
        const val MAX_SENT_PREEDITS = 8
        const val HOST_VIEW_ID = AccessibilityNodeProvider.HOST_VIEW_ID
        const val A11Y_POINTER_ID = 9001
    }
}
