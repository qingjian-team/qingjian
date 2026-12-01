/**
 * 表情面板（原型 K7 / K8）：表头 Emoji / 颜文字，8 列方格铺满，
 * 底部小类（常用 / 笑脸 / 人物…），右下角删除。上屏后留在面板里。
 * 分类与条目来自 Core 的面板目录（表情组），「常用」按使用记录排前；
 * 长按表情出五档肤色（`skinTones` 出口）。内核目录取不到时退回内置兜底。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState } from '../model/ImeState';
import { Native } from '../model/Native';
import { GridSource } from '../model/GridSource';
import { GROUP_EMOJI, SymCategory, categoriesWithCommon,
  kaomojiItems, loadPanelCatalog, recordPanelUse } from '../data/SymbolData';
import { PanelHead } from './PanelHead';

/** 兜底小类：目录取不到时用 */
const FALLBACK_CATS: SymCategory[] = [
  new SymCategory('常用', ['😀', '😂', '🥰', '😍', '😭', '😅', '👍', '🙏', '🎉', '❤️', '🤝', '👌'])
];

@Component
export struct EmojiPanel {
  @StorageLink(ImeState.EMOJI_TAB) tab: number = 0;
  @StorageLink(ImeState.EMOJI_CAT) @Watch('syncEmojiSource') cat: number = 0;
  @StorageProp(ImeState.PAL_KEY) palKey: string = '#FFFFFF';
  @StorageProp(ImeState.PAL_PRESSED) palPressed: string = '#D3D7CC';
  @StorageProp(ImeState.PAL_ON_BRAND) palOnBrand: string = '#1F221A';
  @StorageProp(ImeState.PAL_TEXT) palText: string = '#272727';
  @StorageProp(ImeState.PAL_GLOSS) palGloss: string = '#595959';
  @StorageProp(ImeState.PAL_FAINT) palFaint: string = '#D8D8DC';
  /** Emoji 页的小类 */
  @State cats: SymCategory[] = FALLBACK_CATS;
  /** 颜文字条目 */
  @State kaomoji: string[] = [];
  /** Emoji 与颜文字的懒加载源：大分类几百条，ForEach 全建会卡面板 */
  private emojiSource: GridSource = new GridSource();
  private kaomojiSource: GridSource = new GridSource();
  /** 长按出的肤色选择条：当前条目与五档 */
  @State tonesFor: string = '';
  @State tones: string[] = [];

  aboutToAppear(): void {
    loadPanelCatalog();
    // 「常用」在前（用过的排前），颜文字滤到单独一页
    this.cats = categoriesWithCommon(GROUP_EMOJI);
    if (this.cats.length === 0) {
      this.cats = FALLBACK_CATS;
    }
    this.kaomoji = kaomojiItems();
    this.kaomojiSource.set(this.kaomoji);
    if (this.cat >= this.cats.length) {
      AppStorage.setOrCreate(ImeState.EMOJI_CAT, 0);
    }
    this.syncEmojiSource();
  }

  /** 小类切了：把新一类的表情换给懒加载源 */
  private syncEmojiSource(): void {
    this.emojiSource.set(this.emojis());
  }

  private emojis(): string[] {
    if (this.cat < 0 || this.cat >= this.cats.length) {
      return [];
    }
    return this.cats[this.cat].items;
  }

  /** 点一格：上屏、记使用、收起肤色条 */
  private pick(item: string): void {
    ImeSession.commitKeep(item);
    recordPanelUse(item);
    this.tonesFor = '';
  }

  /** 长按一格：出五档肤色（不能接肤色的表情是空数组，不出条） */
  private longPress(item: string): void {
    const tones = Native.skinTones(item);
    if (tones !== null && tones.length > 1) {
      this.tonesFor = item;
      this.tones = tones;
    }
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
          this.tonesFor = '';
        }
      })

      // 肤色选择条（长按表情后出现）
      if (this.tonesFor.length > 0) {
        Row({ space: 8 }) {
          Text(this.tonesFor)
            .fontSize(22)
          ForEach(this.tones, (tone: string, index: number) => {
            Text(tone)
              .fontSize(24)
              .padding(4)
              .borderRadius(8)
              .backgroundColor(this.palPressed)
              .onClick((): void => {
                this.pick(tone);
              })
          }, (tone: string, index: number) => `tone_${index}`)
          Blank()
          Text('×')
            .fontSize(16)
            .fontColor(this.palGloss)
            .padding(6)
            .onClick((): void => {
              this.tonesFor = '';
            })
        }
        .width('100%')
        .padding({ left: 12, right: 12, top: 6, bottom: 6 })
        .backgroundColor(this.palKey)
      }

      // 内容卡
      Column() {
        if (this.tab === 0) {
          Grid() {
            LazyForEach(this.emojiSource, (emoji: string, index: number) => {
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
                  this.pick(emoji);
                })
                .gesture(LongPressGesture({ repeat: false, duration: 500 })
                  .onAction((): void => {
                    this.longPress(emoji);
                  }))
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
            LazyForEach(this.kaomojiSource, (text: string, index: number) => {
              GridItem() {
                Text(text)
                  .fontSize(13)
                  .fontColor(this.palText)
                  .textAlign(TextAlign.Center)
                  .width('100%')
                  .height('100%')
                  .maxLines(1)
                  .clip(true)
              }
              .height(52)
              .border({
                width: { right: 0.5, bottom: 0.5 },
                color: this.palFaint
              })
              .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
              .onClick((): void => {
                this.pick(text);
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
      .backgroundColor(this.palKey)
      .clip(true)

      // 底部小类
      Row({ space: 2 }) {
        Scroll() {
          Row({ space: 2 }) {
            ForEach(this.cats, (c: SymCategory, index: number) => {
              Button({ type: ButtonType.Normal, stateEffect: true }) {
                Text(c.name)
                  .fontSize(14)
                  .fontColor(index === this.cat && this.tab === 0
                    ? this.palOnBrand : this.palText)
                  .maxLines(1)
              }.height(50)
              .backgroundColor(index === this.cat && this.tab === 0
                ? this.palPressed : Color.Transparent)
              .padding({ left: 10, right: 10, top: 5, bottom: 5 })
              .borderRadius(8)
              .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
              .onClick((): void => {
                AppStorage.setOrCreate(ImeState.EMOJI_TAB, 0);
                AppStorage.setOrCreate(ImeState.EMOJI_CAT, index);
                this.tonesFor = '';
              })
            }, (c: SymCategory) => `ec_${c.name}`)
          }
        }
        .scrollable(ScrollDirection.Horizontal)
        .scrollBar(BarState.Off)
        .layoutWeight(1)

        Button({ type: ButtonType.Normal, stateEffect: true }) {
          SymbolGlyph($r('sys.symbol.delete_left'))
            .fontSize(21)
            .fontColor([this.palGloss])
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
