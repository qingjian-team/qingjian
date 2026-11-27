/**
 * 键帽：所有按键共用的子组件，外观按原型 .key 规格
 * （圆角 7、下影 1.5、角标 9fp 左上、上排提示 10fp 居中）。
 * 宽高由父组件算好传进来（不用 layoutWeight，避免整排被撑宽把删除键挤出去）。
 * 气泡：按下放大显示（同安卓 KeyPainter.drawBubble）；有候选的键长按 350ms 弹
 * 横排候选气泡（同安卓 ChoicePopup），左右滑选、抬手上屏那一项。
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

@Component
export struct KeyCap {
  k: KeyDef = new KeyDef();
  /** 键宽（vp） */
  w: number = 40;
  /** 键高（vp） */
  h: number = 50;
  /** 横滑选字：所在排的全部键（字母排传入，其余排不传就没有滑选） */
  slideRow: KeyDef[] | undefined = undefined;
  /** 横滑选字：所在排各键的宽 */
  slideWidths: number[] | undefined = undefined;
  /** 横滑选字：自己是排里第几个 */
  slideIndex: number = -1;
  /** 横滑选字：自己左边缘在整排内容区里的 x（含行缩进与键距） */
  slideLeft: number = 0;
  /** 横滑选字：键距 */
  slideGap: number = 5;
  /** 本键左边缘在面板内的 x（长按气泡贴边夹紧用） */
  panelLeft: number = 0;
  @State press: boolean = false;
  /** 按住后横滑到的目标键下标（-1 是没滑出自己） */
  @State slideTarget: number = -1;
  /** 气泡中心相对本键的 x（滑动时跟随手指） */
  @State bubbleX: number = 0;
  /** 长按候选气泡是否弹出 */
  @State choiceShown: boolean = false;
  /** 长按候选气泡当前高亮（-1 无 / 取消） */
  @State choiceIndex: number = -1;
  @StorageLink(ImeState.CHINESE) chinese: boolean = true;
  @StorageLink(ImeState.SHIFT) shift: boolean = false;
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

  /** 单字气泡里显示的字符：滑动时是手指下的键，否则是自己 */
  private bubbleText(): string {
    if (this.slideTarget >= 0 && this.slideRow !== undefined
      && this.slideTarget < this.slideRow.length) {
      return this.slideRow[this.slideTarget].text();
    }
    return this.k.text();
  }

  /** 手指下的键（Move 时按整排内容区的 x 找）；没传排数据时返回自己 */
  private slideKeyAt(contentX: number): number {
    if (this.slideRow === undefined || this.slideWidths === undefined) {
      return this.slideIndex;
    }
    let acc = 0;
    for (let i = 0; i < this.slideWidths.length; i++) {
      const width = this.slideWidths[i];
      if (contentX >= acc - this.slideGap / 2 && contentX <= acc + width + this.slideGap / 2) {
        return i;
      }
      acc += width + this.slideGap;
    }
    return -1;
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
    this.choice.anchor(this.downX);
    const panelW: number = AppStorage.get<number>(ImeState.PANEL_W) ?? 360;
    this.choice.open(this.k.choices, this.k.initialChoice, this.w, CHOICE_SLOT_W,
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
        if (this.k.act === KeyAct.SHIFT && this.shift && this.k.iconFill !== undefined) {
          SymbolGlyph(this.k.iconFill)
            .fontSize(20)
            .fontColor([this.palBrand])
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
          Text(this.k.text())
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
        Text(this.k.text())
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
            x: this.slideTarget >= 0 ? this.bubbleX : this.w / 2,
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
              .width(CHOICE_SLOT_W)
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
      // 字母键支持按住横滑选字（气泡跟随手指，松手上屏手指下的字符）
      const sliding = this.slideRow !== undefined && this.k.act === KeyAct.CHAR;
      const t = event.touches.length > 0 ? event.touches[0] : undefined;
      if (event.type === TouchType.Down) {
        // 按下即给声音 / 振动反馈，抬手才真正上屏；滑走取消也算按过
        KeyFeedback.tap(this.k.act === KeyAct.BACKSPACE);
        this.press = true;
        this.moved = false;
        this.slideTarget = -1;
        this.bubbleX = this.w / 2;
        this.downX = t === undefined ? 0 : t.x;
        this.downY = t === undefined ? 0 : t.y;
        if (this.k.act === KeyAct.BACKSPACE) {
          this.repeat.start((): void => {
            fireKey(this.k);
          });
        }
        // 有候选的键：长按 350ms 弹气泡（同安卓，移动超阈值会取消）
        if (this.popup && this.k.choices.length > 0) {
          this.holdTimer = setTimeout((): void => {
            this.openChoice();
          }, LONG_PRESS_MS);
        }
      } else if (event.type === TouchType.Move) {
        if (t === undefined) {
          return;
        }
        const dx = Math.abs(t.x - this.downX);
        const dy = Math.abs(t.y - this.downY);
        if (this.choiceShown) {
          // 候选气泡跟手：按手指 x 命中槽位；滑出取消
          this.choiceIndex = this.choice.track(t.x, t.y, this.h);
          return;
        }
        // 没弹气泡、移动超阈值：取消长按（不让手指微动后突然弹气泡）
        if (dx > 10 || dy > 10) {
          this.cancelHold();
        }
        if (sliding && (dx > 8 || dy > 8)) {
          // 横滑：气泡跟随，目标字符跟着换；up 在哪个键上就上屏哪个
          this.moved = true;
          const contentX = this.slideLeft + t.x;
          this.slideTarget = this.slideKeyAt(contentX);
          // 气泡中心夹在整排范围内（contentX - slideLeft 就是本键内坐标 t.x）
          const rowWidth = this.slideWidths === undefined ? this.w
            : this.slideWidths.reduce((a: number, b: number): number => a + b, 0)
              + this.slideGap * (this.slideWidths.length - 1);
          this.bubbleX = Math.max(-this.slideLeft,
            Math.min(t.x, rowWidth - this.slideLeft));
        } else if (!sliding && !this.moved && (dx > 20 || dy > 20)) {
          // 非滑选键：超 20vp 当作滑动手势（左侧符号列需要滑动），这次按键作废
          this.moved = true;
          this.press = false;
          this.repeat.stop();
        }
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
          } else {
            // 滑选落在字符键上就上屏那个；滑到 Shift / 删除这类功能键上不算
            const target = this.moved ? this.slideTarget : this.slideIndex;
            const targetKey = target >= 0 && this.slideRow !== undefined
              && target < this.slideRow.length ? this.slideRow[target] : undefined;
            if (targetKey !== undefined && targetKey.act === KeyAct.CHAR) {
              fireKey(targetKey);
            } else if (!this.moved) {
              fireKey(this.k);
            }
          }
        }
        this.repeat.fired = false;
        this.slideTarget = -1;
        this.choiceShown = false;
        this.choiceIndex = -1;
      }
    })
  }
}
