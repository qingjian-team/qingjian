/**
 * 候选展开（原型 K4）：表头 拼音｜全部·单字｜收起，候选按两列铺开，
 * 右列固定 返回 / 删除 / 重输。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState } from '../model/ImeState';
import { Glyph } from './Glyph';

@Component
export struct CandidateExpand {
  @StorageLink(ImeState.PREEDIT) preedit: string = '';
  @StorageLink(ImeState.CANDIDATE_KEY) candidates: string[] = [];
  /** 全部=0 / 单字=1 */
  @State tab: number = 0;

  private shown(): string[] {
    if (this.tab === 1) {
      return this.candidates.filter((w: string): boolean => w.length === 1);
    }
    return this.candidates;
  }

  @Builder
  tabItem(name: string, index: number) {
    Column() {
      Text(name)
        .fontSize(15)
        .fontWeight(index === this.tab ? FontWeight.Bold : FontWeight.Normal)
        .fontColor(index === this.tab
          ? $r('app.color.ime_enter') : $r('app.color.ime_key_sub'))
      Column()
        .width(24)
        .height(2)
        .borderRadius(1)
        .backgroundColor(index === this.tab ? $r('app.color.ime_enter') : Color.Transparent)
        .margin({ top: 2 })
    }
    .padding({ left: 6, right: 6 })
    .borderRadius(6)
    .alignItems(HorizontalAlign.Center)
    .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
    .onClick((): void => {
      this.tab = index;
    })
  }

  build() {
    Column() {
      // 表头
      Row({ space: 8 }) {
        Text(this.preedit)
          .fontSize(15)
          .fontColor($r('app.color.ime_key_text'))
          .maxLines(1)
          .layoutWeight(1)

        Row({ space: 18 }) {
          this.tabItem('全部', 0)
          this.tabItem('单字', 1)
        }
        .alignItems(VerticalAlign.Center)

        Stack({ alignContent: Alignment.Center }) {
          Glyph({ icon: $r('sys.symbol.chevron_up'), iconSize: 17, tint: $r('app.color.ime_key_icon') })
        }
        .width(30)
        .height(30)
        .borderRadius(8)
        .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
        .onClick((): void => {
            ImeSession.backToPrevMode();
          })
      }
      .width('100%')
      .height(44)
      .padding({ left: 12, right: 10 })
      .backgroundColor($r('app.color.ime_key'))
      .borderRadius(12)
      .shadow({ radius: 1, offsetX: 0, offsetY: 1.5, color: $r('app.color.ime_key_shadow') })
      .alignItems(VerticalAlign.Center)

      // 候选网格 + 右列
      Row({ space: 3 }) {
        Grid() {
          ForEach(this.shown(), (word: string, index: number) => {
            GridItem() {
              Text(word)
                .fontSize(19)
                .fontWeight(index === 0 ? FontWeight.Medium : FontWeight.Normal)
                .fontColor(index === 0
                  ? $r('app.color.ime_enter') : $r('app.color.ime_key_text'))
                .padding({ left: 12, right: 8 })
                .width('100%')
                .height('100%')
                .maxLines(1)
                .textAlign(TextAlign.Start)
                .border({
                  width: { right: 0.5, bottom: 0.5 },
                  color: $r('app.color.ime_grid_line')
                })
                .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
                .onClick((): void => {
                  ImeSession.selectCandidate(index);
                })
            }
          }, (word: string, index: number) => `${this.tab}_${index}_${word}`)
        }
        .columnsTemplate('1fr 1fr')
        .rowsTemplate('1fr 1fr 1fr 1fr')
        .rowsGap(0)
        .columnsGap(0)
        .layoutWeight(1)
        .height('100%')
        .scrollBar(BarState.Off)

        Column() {
          Text('返回')
            .fontSize(13)
            .fontColor($r('app.color.ime_key_text'))
            .textAlign(TextAlign.Center)
            .layoutWeight(1)
            .borderRadius(8)
            .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
            .onClick((): void => {
              ImeSession.backToPrevMode();
            })
          SymbolGlyph($r('sys.symbol.delete_left'))
            .fontSize(20)
            .fontColor([$r('app.color.ime_key_text')])
            .layoutWeight(1)
            .onClick((): void => {
              ImeSession.backspace();
            })
          Text('重输')
            .fontSize(13)
            .fontColor($r('app.color.ime_key_text'))
            .layoutWeight(1)
            .onClick((): void => {
              ImeSession.reinput();
              ImeSession.backToPrevMode();
            })
        }
        .width(62)
        .height('100%')
        .backgroundColor($r('app.color.ime_key_fn'))
        .borderRadius(8)
        .justifyContent(FlexAlign.SpaceAround)
        .alignItems(HorizontalAlign.Center)
      }
      .width('100%')
      .layoutWeight(1)
      .alignItems(VerticalAlign.Top)
    }
    .width('100%')
    .height('100%')
    .padding({ left: 3, right: 3, top: 6, bottom: 4 })
  }
}
