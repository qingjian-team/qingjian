/**
 * 表情面板（原型 K7 / K8）：表头 Emoji / 颜文字，8 列方格铺满，
 * 底部小类（常用 / 笑脸 / 人物…），右下角删除。上屏后留在面板里。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState } from '../model/ImeState';
import { EMOJI_CATS, EmojiCat, KAOMOJI } from '../data/EmojiData';
import { PanelHead } from './PanelHead';
import { Glyph } from './Glyph';

@Component
export struct EmojiPanel {
  @StorageLink(ImeState.EMOJI_TAB) tab: number = 0;
  @StorageLink(ImeState.EMOJI_CAT) cat: number = 0;

  private emojis(): string[] {
    if (this.cat < 0 || this.cat >= EMOJI_CATS.length) {
      return [];
    }
    return EMOJI_CATS[this.cat].items;
  }

  build() {
    Column() {
      PanelHead({
        tabs: ['Emoji', '颜文字'],
        selectedTab: this.tab,
        onBack: (): void => {
          ImeSession.backToPrevMode();
        },
        onTab: (index: number): void => {
          AppStorage.setOrCreate(ImeState.EMOJI_TAB, index);
        }
      })

      // 内容卡
      Column() {
        if (this.tab === 0) {
          Grid() {
            ForEach(this.emojis(), (emoji: string, index: number) => {
              GridItem() {
                Button({ type: ButtonType.Normal, stateEffect: true }) {
                  Text(emoji)
                    .fontSize(24)
                    .textAlign(TextAlign.Center)
                }
                .backgroundColor(Color.Transparent)
                .width('100%')
                .height('100%')
                .padding(0)
                .borderRadius(8)
                .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
                .onClick((): void => {
                  ImeSession.commitKeep(emoji);
                })
              }
              .aspectRatio(1)
            }, (emoji: string, index: number) => `e_${this.cat}_${index}`)
          }
          .columnsTemplate('1fr 1fr 1fr 1fr 1fr 1fr 1fr 1fr')
          .rowsGap(0)
          .columnsGap(0)
          .width('100%')
          .layoutWeight(1)
          .align(Alignment.TopStart)
          .scrollBar(BarState.Off)
        } else {
          Grid() {
            ForEach(KAOMOJI, (text: string, index: number) => {
              GridItem() {
                Text(text)
                  .fontSize(14)
                  .fontColor($r('app.color.ime_key_text'))
                  .textAlign(TextAlign.Center)
                  .width('100%')
                  .height('100%')
                  .maxLines(1)
              }
              .height(52)
              .border({
                width: { right: 0.5, bottom: 0.5 },
                color: $r('app.color.ime_grid_line')
              })
              .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
              .onClick((): void => {
                ImeSession.commitKeep(text);
              })
            }, (text: string, index: number) => `k_${index}`)
          }
          .columnsTemplate('1fr 1fr 1fr')
          .rowsGap(0)
          .columnsGap(0)
          .width('100%')
          .layoutWeight(1)
          .align(Alignment.TopStart)
          .scrollBar(BarState.Off)
        }
      }
      .width('100%')
      .layoutWeight(1)
      .margin({ left: 6, right: 6, top: 5 })
      .borderRadius(14)
      .backgroundColor($r('app.color.ime_key'))
      .clip(true)

      // 底部小类
      Row({ space: 2 }) {
        Scroll() {
          Row({ space: 2 }) {
            ForEach(EMOJI_CATS, (c: EmojiCat, index: number) => {
              Button({ type: ButtonType.Normal, stateEffect: true }) {
                Text(c.name)
                  .fontSize(14)
                  .fontColor(index === this.cat && this.tab === 0
                    ? $r('app.color.ime_accent_ink') : $r('app.color.ime_key_text'))
                  .maxLines(1)
              }.height(50)
              .backgroundColor(index === this.cat && this.tab === 0
                ? $r('app.color.ime_accent') : Color.Transparent)
              .padding({ left: 10, right: 10, top: 5, bottom: 5 })
              .borderRadius(8)
              .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
              .onClick((): void => {
                AppStorage.setOrCreate(ImeState.EMOJI_TAB, 0);
                AppStorage.setOrCreate(ImeState.EMOJI_CAT, index);
              })
            }, (c: EmojiCat) => `ec_${c.name}`)
          }
        }
        .scrollable(ScrollDirection.Horizontal)
        .scrollBar(BarState.Off)
        .layoutWeight(1)

        Button({ type: ButtonType.Normal, stateEffect: true }) {
          SymbolGlyph($r('sys.symbol.delete_left'))
            .fontSize(21)
            .fontColor([$r('app.color.ime_key_icon')])
        }
        .backgroundColor(Color.Transparent)
        .width(50).height(50) //.padding(0)
        .borderRadius(8)
        .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
        .onClick((): void => {
            ImeSession.backspace();
          })
      }
      .width('100%').height(50)
      .padding({ left: 6 })
      .alignItems(VerticalAlign.Center)
    }
    .width('100%').height('100%')
    .padding({ bottom: 2 })
  }
}
