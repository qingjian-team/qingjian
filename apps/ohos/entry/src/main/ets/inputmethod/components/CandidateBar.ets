/**
 * 候选条（原型 K2）：组字时整条替换工具栏——上行小字拼音带光标，
 * 下行候选横滑，首选套强调浅底，右端 › 进候选展开（竖着占满整条，垂直居中）。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState } from '../model/ImeState';
import { Glyph } from './Glyph';

@Component
export struct CandidateBar {
  @StorageLink(ImeState.PREEDIT) preedit: string = '';
  @StorageLink(ImeState.CANDIDATE_KEY) candidates: string[] = [];

  build() {
    Column() {
      Row() {
        Column() {
          // 拼音行
          Row({ space: 1 }) {
            Text(this.preedit)
              .fontSize(12)
              .fontColor($r('app.color.ime_key_text'))
              .maxLines(1)
            Column()
              .width(1)
              .height(11)
              .backgroundColor($r('app.color.ime_enter'))
          }
          .width('100%')
          .height(16)
          .padding({ left: 8 })
          .alignItems(VerticalAlign.Center)

          // 候选行
          Scroll() {
            Row({ space: 6 }) {
              ForEach(this.candidates, (word: string, index: number) => {
                Button({ type: ButtonType.Normal, stateEffect: true }) {
                  Text(word)
                    .fontSize(19)
                    .fontWeight(index === 0 ? FontWeight.Medium : FontWeight.Normal)
                    .fontColor(index === 0
                      ? $r('app.color.ime_accent_ink') : $r('app.color.ime_key_text'))
                    .maxLines(1)
                }
                .backgroundColor(index === 0 ? $r('app.color.ime_accent') : Color.Transparent)
                .padding({ left: 10, right: 10, top: 1, bottom: 1 })
                .borderRadius(7)
                .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
                .onClick((): void => {
                  ImeSession.selectCandidate(index);
                })
              }, (word: string, index: number) => `${index}_${word}`)
            }
            .alignItems(VerticalAlign.Center)
            .padding({ left: 6, right: 6 })
          }
          .scrollable(ScrollDirection.Horizontal)
          .scrollBar(BarState.Off)
          .align(Alignment.Start)
          .width('100%')
          .height(30)
        }
        .layoutWeight(1)
        .height('100%')
        .justifyContent(FlexAlign.Center)

        // 更多：右箭头，占满整条高度、垂直居中
        Button({ type: ButtonType.Normal, stateEffect: true }) {
          Glyph({ icon: $r('sys.symbol.chevron_right'), iconSize: 16, tint: $r('app.color.ime_key_icon') })
        }
        .backgroundColor(Color.Transparent)
        .width(38)
        .height('100%')
        .padding(0)
        .borderRadius(8)
        .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
        .onClick((): void => {
          ImeSession.setMode(ImeState.MODE_EXPAND);
        })
      }
      .width('100%')
      .height(46)
      .alignItems(VerticalAlign.Center)
      .borderRadius(13)
      .backgroundColor($r('app.color.ime_key'))
      .shadow({ radius: 1, offsetX: 0, offsetY: 1.5, color: $r('app.color.ime_key_shadow') })
    }
    .width('100%')
    .padding({ left: 3, right: 3, top: 6, bottom: 5 })
  }
}
