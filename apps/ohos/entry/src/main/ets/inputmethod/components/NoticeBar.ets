/**
 * 语音 / 翻译未配置提示条（原型 K19 / K20）：工具栏原位换成一条提示，键盘保持原样。
 * 文案区整条可点（去设置），右侧 × 退出提示条；在键盘上直接打字也会自动退出。
 */
import { ImeState } from '../model/ImeState';
import { ImeSession } from '../model/ImeSession';
import { Glyph } from './Glyph';

@Component
export struct NoticeBar {
  @StorageLink(ImeState.MODE) mode: string = ImeState.MODE_VOICE_NOTICE;

  private message(): string {
    return this.mode === ImeState.MODE_TRANSLATE_NOTICE
      ? '快捷翻译要先填写云端大模型，点这…'
      : '语音输入要先选好识别服务，点这里…';
  }

  build() {
    Column() {
      Row({ space: 4 }) {
        // 文案区：整块可点，将来直接跳到对应设置页；透明按钮给按压反馈
        Button({ type: ButtonType.Normal, stateEffect: true }) {
        Row({ space: 10 }) {
          SymbolGlyph($r('sys.symbol.info_circle'))
            .fontSize(17)
            .fontColor([$r('app.color.ime_enter')])
          Text(this.message())
            .fontSize(13)
            .fontColor($r('app.color.ime_key_text'))
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
            .layoutWeight(1)
          SymbolGlyph($r('sys.symbol.chevron_right'))
            .fontSize(16)
            .fontColor([$r('app.color.ime_key_sub')])
        }
        .width('100%')
        .height('100%')
        .padding({ left: 14 })
        .alignItems(VerticalAlign.Center)
        }
        .backgroundColor(Color.Transparent)
        .layoutWeight(1)
        .height('100%')
        .padding({ left: 4, right: 4 })
        .borderRadius(10)
        .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
        .onClick((): void => {
          try {
            this.getUIContext().getPromptAction().showToast({
              message: this.mode === ImeState.MODE_TRANSLATE_NOTICE
                ? '翻译服务在青简设置 → 联网服务里填'
                : '语音识别服务在青简设置 → 语音识别里选'
            });
          } catch (err) {
            // 弹提示失败不影响主流程
          }
        })

        // 退出提示条：回上一键盘形态
        Button({ type: ButtonType.Normal, stateEffect: true }) {
          Glyph({ icon: $r('sys.symbol.xmark'), iconSize: 16, tint: $r('app.color.ime_key_sub') })
        }
        .backgroundColor(Color.Transparent)
        .width(38)
        .height(46)
        .padding(0)
        .borderRadius(10)
        .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
        .onClick((): void => {
          ImeSession.backToPrevMode();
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
