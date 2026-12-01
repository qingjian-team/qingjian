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
  @StorageProp(ImeState.CANDIDATE_SCALE) candScale: number = 1;
  @StorageProp(ImeState.PAL_KEY) palKey: string = '#FFFFFF';
  @StorageProp(ImeState.PAL_BRAND) palBrand: string = '#6E9237';
  @StorageProp(ImeState.PAL_SHADOW) palShadow: string = '#BDC1BA';
  @StorageProp(ImeState.PAL_TEXT) palText: string = '#272727';
  @StorageProp(ImeState.PAL_GLOSS) palGloss: string = '#595959';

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
            .fontColor([this.palBrand])
          Text(this.message())
            .fontSize(13)
            .fontColor(this.palText)
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
            .layoutWeight(1)
          SymbolGlyph($r('sys.symbol.chevron_right'))
            .fontSize(16)
            .fontColor([this.palGloss])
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
          Glyph({ icon: $r('sys.symbol.xmark'), iconSize: 16, tint: this.palGloss })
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
      // 与工具栏 / 候选条同高（62 × max(1, 字号档)）：keyboardAreaVp 按这个扣，底行不会挤出面板
      .height(59 * Math.max(1, this.candScale))
      .borderRadius(13)
      .backgroundColor(this.palKey)
      .shadow({ radius: 1, offsetX: 0, offsetY: 1.5, color: this.palShadow })
      .alignItems(VerticalAlign.Center)
    }
    .width('100%')
    .padding({ left: 3, right: 3, top: 6, bottom: 5 })
  }
}
