/**
 * 候选展开（原型 K4）：表头 拼音｜全部·单字｜收起，候选按两列铺开（超出可滚），
 * 词下面一行译文；右列固定 返回 / 删除 / 重输。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState } from '../model/ImeState';
import { Glyph } from './Glyph';

@Component
export struct CandidateExpand {
  @StorageLink(ImeState.PREEDIT) preedit: string = '';
  @StorageLink(ImeState.CANDIDATE_KEY) candidates: string[] = [];
  @StorageLink(ImeState.CANDIDATE_SENSES) senses: string[] = [];
  /** 这段组句在单字模式（引擎级开关，「单字」亮着时候选只有单字） */
  @StorageLink(ImeState.SINGLE_CHARS) singleChars: boolean = false;
  @StorageProp(ImeState.PAL_KEY) palKey: string = '#FFFFFF';
  @StorageProp(ImeState.PAL_KEY_FN) palKeyFn: string = '#D3D7CC';
  @StorageProp(ImeState.PAL_BRAND) palBrand: string = '#6E9237';
  @StorageProp(ImeState.PAL_SHADOW) palShadow: string = '#BDC1BA';
  @StorageProp(ImeState.PAL_TEXT) palText: string = '#272727';
  @StorageProp(ImeState.PAL_GLOSS) palGloss: string = '#595959';
  @StorageProp(ImeState.PAL_FAINT) palFaint: string = '#D8D8DC';

  /** 切全部 / 单字：点没亮着的那个才切（引擎切换这段组句的单字模式） */
  private switchTab(single: boolean): void {
    if (single !== this.singleChars) {
      ImeSession.toggleSingleChars();
    }
  }

  @Builder
  tabItem(name: string, single: boolean) {
    Button({ type: ButtonType.Normal, stateEffect: true }) {
      Column() {
        Text(name)
          .fontSize(15)
          .fontWeight(single === this.singleChars ? FontWeight.Bold : FontWeight.Normal)
          .fontColor(single === this.singleChars ? this.palBrand : this.palGloss)
        Column()
          .width(24)
          .height(2)
          .borderRadius(1)
          .backgroundColor(single === this.singleChars ? this.palBrand : Color.Transparent)
          .margin({ top: 2 })
      }
      .alignItems(HorizontalAlign.Center)
    }
    .backgroundColor(Color.Transparent)
    .padding({ left: 6, right: 6 })
    .borderRadius(6)
    .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
    .onClick((): void => {
      this.switchTab(single);
    })
  }

  @Builder
  cell(word: string, index: number) {
    Button({ type: ButtonType.Normal, stateEffect: true }) {
      Column() {
        Text(word)
          .fontSize(19)
          .fontWeight(index === 0 ? FontWeight.Medium : FontWeight.Normal)
          .fontColor(index === 0 ? this.palBrand : this.palText)
          .maxLines(1)
          .textAlign(TextAlign.Start)
        if (index < this.senses.length && this.senses[index] !== '') {
          Text(this.senses[index])
            .fontSize(12)
            .fontColor(this.palGloss)
            .maxLines(1)
            .textAlign(TextAlign.Start)
            .margin({ top: 1 })
        }
      }
      .width('100%')
      .alignItems(HorizontalAlign.Start)
      .justifyContent(FlexAlign.Center)
    }
    .backgroundColor(Color.Transparent)
    .width('100%')
    .height(56)
    .padding({ left: 12, right: 8 })
    .border({
      width: { right: 0.5, bottom: 0.5 },
      color: this.palFaint
    })
    .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
    .onClick((): void => {
      // 选完词回键盘：候选列表是一次性的，组字已清空
      ImeSession.selectCandidate(index);
      ImeSession.backToPrevMode();
    })
  }

  build() {
    Column() {
      // 表头
      Row({ space: 8 }) {
        Text(this.preedit)
          .fontSize(15)
          .fontColor(this.palText)
          .maxLines(1)
          .layoutWeight(1)

        Row({ space: 18 }) {
          this.tabItem('全部', false)
          this.tabItem('单字', true)
        }
        .alignItems(VerticalAlign.Center)

        Button({ type: ButtonType.Normal, stateEffect: true }) {
          Glyph({ icon: $r('sys.symbol.chevron_up'), iconSize: 17, tint: this.palGloss })
        }
        .backgroundColor(Color.Transparent)
        .width(30)
        .height(30)
        .padding(0)
        .borderRadius(8)
        .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
        .onClick((): void => {
            ImeSession.backToPrevMode();
          })
      }
      .width('100%')
      .height(44)
      .padding({ left: 12, right: 10 })
      .backgroundColor(this.palKey)
      .borderRadius(12)
      .shadow({ radius: 1, offsetX: 0, offsetY: 1.5, color: this.palShadow })
      .alignItems(VerticalAlign.Center)

      // 候选网格 + 右列
      Row({ space: 3 }) {
        Grid() {
          ForEach(this.candidates, (word: string, index: number) => {
            GridItem() {
              this.cell(word, index)
            }
          }, (word: string, index: number) => `${index}_${word}`)
        }
        .columnsTemplate('1fr 1fr')
        .rowsGap(0)
        .columnsGap(0)
        .layoutWeight(1)
        .height('100%')
        .scrollBar(BarState.Off)
        .padding({ bottom: 34 })

        Column() {
          Button({ type: ButtonType.Normal, stateEffect: true }) {
            Text('返回')
              .fontSize(13)
              .fontColor(this.palText)
              .textAlign(TextAlign.Center)
          }.width("100%")
          .backgroundColor(Color.Transparent)
          .layoutWeight(1).padding(4).borderRadius(8)
          .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
          .onClick((): void => {
            ImeSession.backToPrevMode();
          })
          Button({ type: ButtonType.Normal, stateEffect: true }) {
            SymbolGlyph($r('sys.symbol.delete_left'))
              .fontSize(20)
              .fontColor([this.palText])
          }.width("100%")
          .backgroundColor(Color.Transparent)
          .layoutWeight(1).padding(4).borderRadius(8)
          .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
          .onClick((): void => {
            ImeSession.backspace();
          })
          Button({ type: ButtonType.Normal, stateEffect: true }) {
            Text('重输')
              .fontSize(13)
              .fontColor(this.palText)
              .textAlign(TextAlign.Center)
          }.width("100%")
          .backgroundColor(Color.Transparent)
          .layoutWeight(1)
          .padding(4)
          .borderRadius(8)
          .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
          .onClick((): void => {
            ImeSession.reinput();
            ImeSession.backToPrevMode();
          })
        }
        .width(62).height('100%')
        .backgroundColor(this.palKeyFn)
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
