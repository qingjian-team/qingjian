/**
 * 键帽：所有按键共用的子组件，外观按原型 .key 规格
 * （圆角 7、下影 1.5、角标 9fp 左上、上排提示 10fp 居中）。
 * 宽高由父组件算好传进来（不用 layoutWeight，避免整排被撑宽把删除键挤出去）。
 * 气泡：按下放大显示（同安卓 KeyPainter.drawBubble）；有候选的键长按 350ms 弹
 * 横排候选气泡（同安卓 ChoicePopup），左右滑选、抬手上屏那一项。
 * 手势：按住后直接滑动是挪光标（横滑左右、竖滑上下，长按到点之前起判）；
 * 长按到点弹气泡后再滑才是选气泡里的字符。
 */
import { KeyAct, KeyDef, KeyStyle, fireKey } from '../data/KeyLayout';
import { ImeState } from '../model/ImeState';
import { ImeSession } from '../model/ImeSession';
import { ChoicePopup } from '../model/ChoicePopup';
import { KeyRepeat } from '../model/KeyRepeat';
import { ShuangpinKeys, SpCap } from '../model/ShuangpinKeys';
import { KeyFeedback } from '../model/KeyFeedback';

/** 长按弹气泡的时长（ms），同安卓 LONG_PRESS_MS */
const LONG_PRESS_MS: number = 350;
/** 长按气泡单个候选的槽宽（vp） */
const CHOICE_SLOT_W: number = 40;
/** 长按气泡浮在键上方的高度（vp） */
const CHOICE_H: number = 52;
/** 直接滑动挪光标的起判位移（vp） */
const DRAG_SLOP: number = 12;
/** 每挪一格光标要滑过的位移（vp）：横向、竖向分开 */
const DRAG_STEP_H: number = 12;
const DRAG_STEP_V: number = 18;

@Component
export struct KeyCap {
  k: KeyDef = new KeyDef();
  /** 键宽（vp） */
  w: number = 40;
  /** 键高（vp） */
  h: number = 50;
  /** 直接滑动挪光标：左列这类要留给外层滚动的键传 false，把滑动让给滚动 */
  cursorDrag: boolean = true;
  /** 本键左边缘在面板内的 x（长按气泡贴边夹紧用） */
  panelLeft: number = 0;
  @State press: boolean = false;
  /** 长按候选气泡是否弹出 */
  @State choiceShown: boolean = false;
  /** 长按候选气泡当前高亮（-1 无 / 取消） */
  @State choiceIndex: number = -1;
  /** 光标移动：是否已从点按转成滑动、锁定的方向（0 未定 / 1 横 / 2 竖） */
  private dragging: boolean = false;
  private dragAxis: number = 0;
  /** 光标移动：上一次的手指位置与各轴累计位移 */
  private lastX: number = 0;
  private lastY: number = 0;
  private accX: number = 0;
  private accY: number = 0;
  @StorageLink(ImeState.CHINESE) chinese: boolean = true;
  @StorageLink(ImeState.SHIFT) shift: number = ImeState.SHIFT_OFF;
  @StorageLink(ImeState.KEY_POPUP) popup: boolean = true;
  @StorageProp(ImeState.SCHEME) scheme: string = 'pinyin26';
  /** 双拼键印 JSON（字母 → {initial, finals}），双拼方案下字母键印出声韵母 */
  @StorageProp(ImeState.SP_CAPS) spCapsJson: string = '';
  // 键面配色（keyboardPalette 推的，切主题 / 深浅色即时生效）
  @StorageProp(ImeState.PAL_KEY) palKey: string = '#FFFFFF';
  @StorageProp(ImeState.PAL_KEY_FN) palKeyFn: string = '#D3D7CC';
  @StorageProp(ImeState.PAL_PRESSED) palPressed: string = '#D3D7CC';
  @StorageProp(ImeState.PAL_BRAND) palBrand: string = '#6E9237';
  @StorageProp(ImeState.PAL_ON_BRAND) palOnBrand: string = '#1F221A';
  @StorageProp(ImeState.PAL_SHADOW) palShadow: string = '#BDC1BA';
  @StorageProp(ImeState.PAL_TEXT) palText: string = '#272727';
  @StorageProp(ImeState.PAL_GLOSS) palGloss: string = '#595959';
  /** 删除键长按连删 */
  private repeat: KeyRepeat = new KeyRepeat();
  /** 长按候选气泡的状态机（纯逻辑） */
  private choice: ChoicePopup = new ChoicePopup();
  /** 长按定时器（抬起 / 滑动超阈值就取消） */
  private holdTimer: number = -1;
  /** 按下位置与是否滑走了：滑走的（比如从键上起手滑左列）不触发按键 */
  private downX: number = 0;
  private downY: number = 0;
  private moved: boolean = false;
  /** 长按气泡的槽宽：两字符的成对符（“” "" ''）按最长候选加宽 */
  private choiceSlotW: number = CHOICE_SLOT_W;

  aboutToDisappear(): void {
    this.repeat.stop();
    this.cancelHold();
  }

  private baseColor(): ResourceColor {
    if (this.k.style === KeyStyle.ENTER) {
      return this.palBrand;
    }
    if (this.k.style === KeyStyle.ACCENT) {
      return this.palPressed;
    }
    if (this.k.style === KeyStyle.FN) {
      return this.palKeyFn;
    }
    return this.palKey;
  }

  private pressedColor(): ResourceColor {
    return this.palPressed;
  }

  private inkColor(): ResourceColor {
    if (this.k.style === KeyStyle.ENTER) {
      return Color.White;
    }
    if (this.k.style === KeyStyle.ACCENT) {
      return this.palOnBrand;
    }
    return this.palText;
  }

  /** 安卓 poppable：字母 / 九宫格数字 / 直接上屏的标点数字，按下出放大气泡 */
  private poppable(): boolean {
    return this.k.letter || this.k.act === KeyAct.T9 || this.k.act === KeyAct.PUNCT;
  }

  /** 按下放大气泡：有候选的键由长按气泡接管；其余可上屏字符键出单字放大 */
  private showBubble(): boolean {
    return this.press && this.popup && !this.choiceShown && this.poppable();
  }

  /** 单字气泡里显示的字符：就是本键（滑动是挪光标，不再换字符） */
  private bubbleText(): string {
    return this.capText(this.k);
  }

  /** 双拼键印：中文态的双拼方案下，字母键才有 */
  private spCap(): SpCap | undefined {
    if (this.scheme !== 'shuangpin' || !(this.chinese ?? true) || !this.k.letter) {
      return undefined;
    }
    return ShuangpinKeys.of(this.spCapsJson, this.k.data);
  }

  private spInitial(): string {
    const cap = this.spCap();
    return cap === undefined ? '' : cap.initial;
  }

  private spFinals(): string {
    const cap = this.spCap();
    return cap === undefined ? '' : cap.finals;
  }

  /** 键面文字：字母键中文一律大写，英文跟着大写键（亮着大写、灭了小写）；其余键原样 */
  private capText(k: KeyDef): string {
    if (k.letter) {
      if (this.chinese || this.shift > 0) {
        return k.label.toUpperCase();
      }
      return k.label;
    }
    return k.text();
  }

  /** 取消长按定时器 */
  private cancelHold(): void {
    if (this.holdTimer !== -1) {
      clearTimeout(this.holdTimer);
      this.holdTimer = -1;
    }
  }

  /** 长按到点：弹候选气泡，默认高亮角标项，记下按下位置做去抖基准 */
  private openChoice(): void {
    if (!this.press || this.moved || this.k.choices.length === 0) {
      return;
    }
    // 两字符的成对符（“” "" ''）在 40vp 槽里放不下，按最长候选加宽
    let slot = CHOICE_SLOT_W;
    for (const ch of this.k.choices) {
      slot = Math.max(slot, ch.length * 20);
    }
    this.choiceSlotW = slot;
    this.choice.anchor(this.downX);
    const panelW: number = AppStorage.get<number>(ImeState.PANEL_W) ?? 360;
    this.choice.open(this.k.choices, this.k.initialChoice, this.w, slot,
      this.panelLeft, panelW);
    this.choiceShown = true;
    this.choiceIndex = this.choice.highlight;
  }

  build() {
    Stack({ alignContent: Alignment.Center }) {
      // 主内容：中英键（两行叠放）/ 图标 / 文本
      if (this.k.act === KeyAct.CHINESE) {
        Column() {
          Text('中')
            .fontSize(16)
            .fontColor(this.chinese ? this.palBrand : this.palText)
          Text('英')
            .fontSize(10)
            .fontColor(!this.chinese ? this.palBrand : this.palGloss)
        }
        .alignItems(HorizontalAlign.Center)
        .justifyContent(FlexAlign.Center)
      } else if (this.k.icon !== undefined) {
        if (this.k.act === KeyAct.SHIFT && this.shift > 0 && this.k.iconFill !== undefined) {
          SymbolGlyph(this.k.iconFill)
            .fontSize(20)
            .fontColor([this.palBrand])
          // 锁定大写：右上角补一个品牌色小点，与「只大写一次」分开（同安卓）
          if (this.shift === ImeState.SHIFT_LOCKED) {
            Circle()
              .width(4)
              .height(4)
              .fill(this.palBrand)
              .position({ x: this.w - 10, y: 6 })
          }
        } else {
          SymbolGlyph(this.k.icon)
            .fontSize(20)
            .fontColor([this.inkColor()])
        }
      } else if (this.spCap() !== undefined) {
        // 双拼键印：翘舌声母在键上方，韵母在键下方（同安卓双拼键帽）
        Column({ space: 1 }) {
          Text(this.spInitial())
            .fontSize(9)
            .fontColor(this.palGloss)
            .height(this.spInitial().length > 0 ? 10 : 0)
          Text(this.capText(this.k))
            .fontSize(15 * this.k.fontScale)
            .fontColor(this.inkColor())
            .maxLines(1)
          Text(this.spFinals())
            .fontSize(9)
            .fontColor(this.palGloss)
            .height(this.spFinals().length > 0 ? 10 : 0)
            .maxLines(1)
        }
        .alignItems(HorizontalAlign.Center)
        .justifyContent(FlexAlign.Center)
      } else {
        Text(this.capText(this.k))
          .fontSize(18 * this.k.fontScale)
          .fontColor(this.inkColor())
          .maxLines(1)
      }

      // 左上角标
      if (this.k.sub.length > 0) {
        Text(this.k.sub)
          .fontSize(9)
          .fontColor(this.palGloss)
          .position({ x: 4, y: 3 })
      }
      // 顶部居中提示
      if (this.k.hint.length > 0) {
        Text(this.k.hint)
          .fontSize(10)
          .fontColor(this.palGloss)
          .position({ x: this.w / 2, y: 2 })
          .markAnchor({ x: '50%', y: 0 })
      }
      // 按下放大气泡（无候选的字母键；有候选的走下面长按气泡）
      if (this.showBubble()) {
        Text(this.bubbleText())
          .fontSize(24)
          .fontColor(this.palText)
          .textAlign(TextAlign.Center)
          .width(Math.max(this.w, 40))
          .height(this.h)
          .borderRadius(8)
          .backgroundColor(this.palKey)
          .shadow({ radius: 4, offsetX: 0, offsetY: 2, color: this.palShadow })
          .position({
            x: this.w / 2,
            y: -this.h - 6
          })
          .markAnchor({ x: '50%', y: 0 })
          .zIndex(20)
      }
      // 长按候选气泡：横排「大写 角标 小写」，高亮项放大 + 品牌色
      if (this.choiceShown) {
        Row({ space: 0 }) {
          ForEach(this.k.choices, (ch: string, idx: number) => {
            Text(ch)
              .fontSize(idx === this.choiceIndex ? 22 : 15)
              .fontColor(idx === this.choiceIndex ? this.palOnBrand : this.palText)
              .textAlign(TextAlign.Center)
              .width(this.choiceSlotW)
              .height(CHOICE_H)
              .backgroundColor(idx === this.choiceIndex ? this.palBrand : Color.Transparent)
              .borderRadius(idx === this.choiceIndex ? 8 : 0)
          }, (ch: string, idx: number): string => `choice_${idx}_${ch}`)
        }
        .width(this.choice.totalW)
        .height(CHOICE_H)
        .backgroundColor(this.palKey)
        .borderRadius(8)
        .shadow({ radius: 4, offsetX: 0, offsetY: 2, color: this.palShadow })
        // 左边缘由 ChoicePopup 算好并贴边夹紧（首末排气泡不会跑出屏幕）
        .position({ x: this.choice.left, y: -CHOICE_H - 6 })
        .zIndex(30)
      }
    }
    .width(this.w)
    .height(this.h)
    .clip(false)
    // 按下时把整个键提到同排之上：气泡浮在键外，不这么做会被相邻键盖住
    .zIndex(this.press || this.choiceShown ? 10 : 0)
    .backgroundColor(this.press ? this.pressedColor() : this.baseColor())
    .borderRadius(7)
    .shadow({
      radius: 1,
      offsetX: 0,
      offsetY: 1.5,
      color: this.palShadow
    })
    .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
    .onTouch((event: TouchEvent): void => {
      const t = event.touches.length > 0 ? event.touches[0] : undefined;
      if (event.type === TouchType.Down) {
        // 按下即给声音 / 振动反馈，抬手才真正上屏；滑走取消也算按过
        KeyFeedback.tap(this.k.act === KeyAct.BACKSPACE);
        this.press = true;
        this.moved = false;
        this.dragging = false;
        this.dragAxis = 0;
        this.accX = 0;
        this.accY = 0;
        this.downX = t === undefined ? 0 : t.x;
        this.downY = t === undefined ? 0 : t.y;
        this.lastX = this.downX;
        this.lastY = this.downY;
        if (this.k.act === KeyAct.BACKSPACE) {
          this.repeat.start((): void => {
            fireKey(this.k);
          });
        }
        // 有候选的键：长按 350ms 弹气泡（同安卓，长按到点之前滑走就改去挪光标）
        if (this.popup && this.k.choices.length > 0) {
          this.holdTimer = setTimeout((): void => {
            this.openChoice();
          }, LONG_PRESS_MS);
        }
      } else if (event.type === TouchType.Move) {
        if (t === undefined) {
          return;
        }
        if (this.choiceShown) {
          // 候选气泡跟手：按手指 x 命中槽位；滑出取消
          this.choiceIndex = this.choice.track(t.x, t.y, this.h);
          return;
        }
        const dx = t.x - this.downX;
        const dy = t.y - this.downY;
        if (!this.dragging) {
          if (this.cursorDrag && (Math.abs(dx) > DRAG_SLOP || Math.abs(dy) > DRAG_SLOP)) {
            // 长按到点之前直接滑动：进光标移动状态，这次按键与长按气泡都作废
            this.dragging = true;
            this.moved = true;
            this.press = false;
            this.repeat.stop();
            this.cancelHold();
            this.dragAxis = Math.abs(dx) >= Math.abs(dy) ? 1 : 2;
            this.lastX = t.x;
            this.lastY = t.y;
          } else if (!this.cursorDrag && (Math.abs(dx) > 20 || Math.abs(dy) > 20)) {
            // 留给外层滚动的键（左列）：超阈值只作废这次按键，滑动交给滚动
            this.moved = true;
            this.press = false;
            this.repeat.stop();
            this.cancelHold();
          }
          return;
        }
        // 光标移动：横竖各锁一轴，每跨一格阈值挪一格（组字中由 ImeSession 挡掉）
        if (this.dragAxis === 1) {
          this.accX += t.x - this.lastX;
          while (this.accX >= DRAG_STEP_H) {
            ImeSession.moveCursor(ImeSession.CURSOR_RIGHT);
            this.accX -= DRAG_STEP_H;
          }
          while (this.accX <= -DRAG_STEP_H) {
            ImeSession.moveCursor(ImeSession.CURSOR_LEFT);
            this.accX += DRAG_STEP_H;
          }
        } else {
          this.accY += t.y - this.lastY;
          while (this.accY >= DRAG_STEP_V) {
            ImeSession.moveCursor(ImeSession.CURSOR_DOWN);
            this.accY -= DRAG_STEP_V;
          }
          while (this.accY <= -DRAG_STEP_V) {
            ImeSession.moveCursor(ImeSession.CURSOR_UP);
            this.accY += DRAG_STEP_V;
          }
        }
        this.lastX = t.x;
        this.lastY = t.y;
      } else if (event.type === TouchType.Up || event.type === TouchType.Cancel) {
        this.cancelHold();
        this.press = false;
        this.repeat.stop();
        if (event.type === TouchType.Up && !this.repeat.fired) {
          if (this.choiceShown) {
            // 长按气泡：抬手上屏高亮项；滑出取消则不上屏
            const idx = this.choice.finish();
            if (idx >= 0 && idx < this.k.choices.length) {
              ImeSession.inputChoice(this.k.choices[idx]);
            }
          } else if (!this.moved) {
            // 点按上屏；滑动是去挪光标了，不再出字
            fireKey(this.k);
          }
        }
        this.repeat.fired = false;
        this.dragging = false;
        this.dragAxis = 0;
        this.accX = 0;
        this.accY = 0;
        this.choiceShown = false;
        this.choiceIndex = -1;
      }
    })
  }
}
