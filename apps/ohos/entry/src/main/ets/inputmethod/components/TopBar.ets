/**
 * 工具栏（原型 K1）：品牌标 | 定制工具 | ⌄ 收起，白色圆角卡横在键盘上方。
 * 工具列表来自 AppStorage 的 TOOLS（定制工具栏可改），这里只按 id 派发动作。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState, toolIcon } from '../model/ImeState';
import { Glyph } from './Glyph';

@Component
export struct TopBar {
  @StorageLink(ImeState.TOOLS) tools: string[] = ImeState.DEFAULT_TOOLS;

  private fire(id: string): void {
    if (id === 'emoji') {
      ImeSession.openEmoji(0);
    } else if (id === 'keyboard') {
      ImeSession.openPicker();
    } else if (id === 'voice') {
      ImeSession.setMode(ImeState.MODE_VOICE_NOTICE);
    } else if (id === 'symbol') {
      ImeSession.openSymbol(0);
    } else if (id === 'clipboard') {
      ImeSession.openClipboard(0);
    } else if (id === 'translate') {
      ImeSession.setMode(ImeState.MODE_TRANSLATE_NOTICE);
    } else if (id === 'resize') {
      ImeSession.openResize();
    }
  }

  build() {
    Column() {
      Row({ space: 0 }) {
      // 品牌标：绿底两根竹简，点进功能面板
      Row({ space: 2 }) {
        Column().width(4).height(15).borderRadius(1).backgroundColor('#F2FFFFFF')
        Column().width(4).height(15).borderRadius(1).backgroundColor('#F2FFFFFF')
      }
      .width(30)
      .height(30)
      .borderRadius(8)
      .backgroundColor($r('app.color.ime_enter'))
      .justifyContent(FlexAlign.Center)
      .alignItems(VerticalAlign.Center)
      .margin({ left: 6 })
      .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
      .onClick((): void => {
        ImeSession.openFunctions(0);
      })

      Divider().vertical(true).height(22).strokeWidth(0.5).color($r('app.color.ime_line')).margin({ left: 6 })

      // 定制工具：等间距铺开。图标用固定宽，不要把 layoutWeight 加在自定义组件上；
      // 外层套 Stack 居中——直接给 Glyph 定高的话 Text 会贴顶，图标看着偏上
      Row() {
        ForEach(this.tools, (id: string) => {
          // 透明按钮包住图标：Button 自带按压效果，透明底也能看出点的是哪
          Button({ type: ButtonType.Normal, stateEffect: true }) {
            Glyph({ icon: toolIcon(id), iconSize: 19, tint: $r('app.color.ime_key_icon') })
          }
          .backgroundColor(Color.Transparent)
          .width(44)
          .height(40)
          .padding(0)
          .borderRadius(9)
          .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
          .onClick((): void => {
            this.fire(id);
          })
        }, (id: string) => `tool_${id}`)
      }
      .layoutWeight(1)
      .height('100%')
      .justifyContent(FlexAlign.SpaceAround)
      .alignItems(VerticalAlign.Center)

      Divider().vertical(true).height(22).strokeWidth(0.5).color($r('app.color.ime_line'))

      Button({ type: ButtonType.Normal, stateEffect: true }) {
        Glyph({ icon: $r('sys.symbol.chevron_down'), iconSize: 18, tint: $r('app.color.ime_key_icon') })
      }
      .backgroundColor(Color.Transparent)
      .width(40)
      .height(38)
      .padding(0)
      .borderRadius(9)
      .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
      .onClick((): void => {
        ImeSession.collapse();
      })
      }
      .width('100%')
      .height(46)
      .borderRadius(13)
      .backgroundColor($r('app.color.ime_key'))
      .shadow({ radius: 1, offsetX: 0, offsetY: 1.5, color: $r('app.color.ime_key_shadow') })
      .alignItems(VerticalAlign.Center)
    }
    .width('100%')
    .padding({ left: 3, right: 3, top: 6, bottom: 5 })
  }
}
