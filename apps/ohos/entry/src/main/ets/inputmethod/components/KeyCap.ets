/**
 * 键帽：所有按键共用的子组件，外观按原型 .key 规格
 * （圆角 7、下影 1.5、角标 9fp 左上、上排提示 10fp 居中）。
 * 宽高由父组件算好传进来（不用 layoutWeight，避免整排被撑宽把删除键挤出去）。
 */
import { KeyAct, KeyDef, KeyStyle, fireKey } from '../data/KeyLayout';
import { ImeState } from '../model/ImeState';
import { KeyRepeat } from '../model/KeyRepeat';

@Component
export struct KeyCap {
  k: KeyDef = new KeyDef();
  /** 键宽（vp） */
  w: number = 40;
  /** 键高（vp） */
  h: number = 50;
  @State press: boolean = false;
  @StorageLink(ImeState.CHINESE) chinese: boolean = true;
  @StorageLink(ImeState.SHIFT) shift: boolean = false;
  @StorageLink(ImeState.KEY_POPUP) popup: boolean = true;
  /** 删除键长按连删 */
  private repeat: KeyRepeat = new KeyRepeat();
  /** 按下位置与是否滑走了：滑走的（比如从键上起手滑左列）不触发按键 */
  private downX: number = 0;
  private downY: number = 0;
  private moved: boolean = false;

  aboutToDisappear(): void {
    this.repeat.stop();
  }

  private baseColor(): ResourceColor {
    if (this.k.style === KeyStyle.ENTER) {
      return $r('app.color.ime_enter');
    }
    if (this.k.style === KeyStyle.ACCENT) {
      return $r('app.color.ime_accent');
    }
    if (this.k.style === KeyStyle.FN) {
      return $r('app.color.ime_key_fn');
    }
    return $r('app.color.ime_key');
  }

  private pressedColor(): ResourceColor {
    if (this.k.style === KeyStyle.ENTER) {
      return $r('app.color.ime_enter_press');
    }
    return $r('app.color.ime_key_press');
  }

  private inkColor(): ResourceColor {
    if (this.k.style === KeyStyle.ENTER) {
      return Color.White;
    }
    if (this.k.style === KeyStyle.ACCENT) {
      return $r('app.color.ime_accent_ink');
    }
    return $r('app.color.ime_key_text');
  }

  /** 按下气泡：字母键才出，且用户开着「按键气泡」 */
  private showBubble(): boolean {
    return this.press && this.popup && this.k.letter;
  }

  build() {
    Stack({ alignContent: Alignment.Center }) {
      // 主内容：中英键（两行叠放）/ 图标 / 文本
      if (this.k.act === KeyAct.CHINESE) {
        Column() {
          Text('中')
            .fontSize(16)
            .fontColor(this.chinese
              ? $r('app.color.ime_enter') : $r('app.color.ime_key_text'))
          Text('英')
            .fontSize(10)
            .fontColor(!this.chinese
              ? $r('app.color.ime_enter') : $r('app.color.ime_key_sub'))
        }
        .alignItems(HorizontalAlign.Center)
        .justifyContent(FlexAlign.Center)
      } else if (this.k.icon !== undefined) {
        if (this.k.act === KeyAct.SHIFT && this.shift && this.k.iconFill !== undefined) {
          SymbolGlyph(this.k.iconFill)
            .fontSize(20)
            .fontColor([$r('app.color.ime_enter')])
        } else {
          SymbolGlyph(this.k.icon)
            .fontSize(20)
            .fontColor([this.inkColor()])
        }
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
          .fontColor($r('app.color.ime_key_sub'))
          .position({ x: 4, y: 3 })
      }
      // 顶部居中提示
      if (this.k.hint.length > 0) {
        Text(this.k.hint)
          .fontSize(10)
          .fontColor($r('app.color.ime_key_sub'))
          .position({ x: this.w / 2, y: 2 })
          .markAnchor({ x: '50%', y: 0 })
      }
      // 按压气泡（画在键上方，Stack 不裁剪）
      if (this.showBubble()) {
        Text(this.k.text())
          .fontSize(24)
          .fontColor($r('app.color.ime_key_text'))
          .textAlign(TextAlign.Center)
          .width(this.w)
          .height(this.h)
          .borderRadius(8)
          .backgroundColor($r('app.color.ime_key'))
          .shadow({ radius: 4, offsetX: 0, offsetY: 2, color: $r('app.color.ime_key_shadow') })
          .position({ x: 0, y: -this.h - 6 })
          .zIndex(20)
      }
    }
    .width(this.w)
    .height(this.h)
    .clip(false)
    .backgroundColor(this.press ? this.pressedColor() : this.baseColor())
    .borderRadius(7)
    .shadow({
      radius: 1,
      offsetX: 0,
      offsetY: 1.5,
      color: $r('app.color.ime_key_shadow')
    })
    .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
    .onTouch((event: TouchEvent): void => {
      if (event.type === TouchType.Down) {
        this.press = true;
        this.moved = false;
        const t = event.touches.length > 0 ? event.touches[0] : undefined;
        this.downX = t === undefined ? 0 : t.x;
        this.downY = t === undefined ? 0 : t.y;
        if (this.k.act === KeyAct.BACKSPACE) {
          this.repeat.start((): void => {
            fireKey(this.k);
          });
        }
      } else if (event.type === TouchType.Move) {
        const t = event.touches.length > 0 ? event.touches[0] : undefined;
        if (t !== undefined && !this.moved) {
          const dx = Math.abs(t.x - this.downX);
          const dy = Math.abs(t.y - this.downY);
          // 超过 20vp 当作滑动手势（左侧符号列需要滑动），这次按键作废
          if (dx > 20 || dy > 20) {
            this.moved = true;
            this.press = false;
            this.repeat.stop();
          }
        }
      } else if (event.type === TouchType.Up || event.type === TouchType.Cancel) {
        this.press = false;
        this.repeat.stop();
        // 滑走的、已经连发过的都不再补发一次
        if (event.type === TouchType.Up && !this.repeat.fired && !this.moved) {
          fireKey(this.k);
        }
        this.repeat.fired = false;
      }
    })
  }
}
