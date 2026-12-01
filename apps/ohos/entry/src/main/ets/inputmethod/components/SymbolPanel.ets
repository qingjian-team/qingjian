/**
 * 符号面板（原型 K5 / K6）：无表头，6 列网格细线分隔、可上下滑（每屏 4 行）；
 * 右列 返回/删除/锁定；底部横排分类（可左右滑），最右键盘图标回键盘。
 * 左手布局时分类竖排到左列（左下保留键盘图标回键盘），网格降为 4 列，
 * 右列仍是 返回/删除/锁定（与普通布局一致）。
 * 分类与条目来自 Core 的面板目录（见 data/SymbolData.ets），与其它设备一致。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState } from '../model/ImeState';
import { KeyRepeat } from '../model/KeyRepeat';
import { GridSource } from '../model/GridSource';
import { GROUP_SYMBOLS, SymCategory, categoriesWithCommon, loadPanelCatalog,
  panelCategories, recordPanelUse } from '../data/SymbolData';
import { Glyph } from './Glyph';

@Component
export struct SymbolPanel {
  @StorageLink(ImeState.SYMBOL_LOCK) lock: boolean = false;
  @StorageLink(ImeState.SYMBOL_CAT) @Watch('syncSource') cat: number = 0;
  @StorageLink(ImeState.LEFT_HAND) leftHand: boolean = false;
  @StorageProp(ImeState.PANEL_H) panelH: number = 272;
  @StorageProp(ImeState.PAL_KEY_FN) palKeyFn: string = '#D3D7CC';
  @StorageProp(ImeState.PAL_PRESSED) palPressed: string = '#D3D7CC';
  @StorageProp(ImeState.PAL_BRAND) palBrand: string = '#6E9237';
  @StorageProp(ImeState.PAL_ON_BRAND) palOnBrand: string = '#1F221A';
  @StorageProp(ImeState.PAL_TEXT) palText: string = '#272727';
  @StorageProp(ImeState.PAL_GLOSS) palGloss: string = '#595959';
  @StorageProp(ImeState.PAL_FAINT) palFaint: string = '#D8D8DC';
  /** 分类表：打开面板时刷新（「常用」按使用记录排前） */
  @State cats: SymCategory[] = panelCategories(GROUP_SYMBOLS);
  /** 当前分类的条目（懒加载）：大分类上千条，ForEach 全建会卡死面板 */
  private source: GridSource = new GridSource();
  /** 删除键长按连删 */
  private delRepeat: KeyRepeat = new KeyRepeat();

  aboutToAppear(): void {
    loadPanelCatalog();
    this.cats = categoriesWithCommon(GROUP_SYMBOLS);
    this.syncSource();
  }

  /** 分类切了：把新分类的条目换给懒加载源 */
  private syncSource(): void {
    this.source.set(this.symbols());
  }

  aboutToDisappear(): void {
    this.delRepeat.stop();
  }

  /** 当前分类下标：越界时收到最后一类 */
  private catIndex(): number {
    if (this.cats.length === 0) {
      return 0;
    }
    return Math.min(Math.max(this.cat, 0), this.cats.length - 1);
  }

  private symbols(): string[] {
    if (this.cats.length === 0) {
      return [];
    }
    return this.cats[this.catIndex()].items;
  }

  /** 一格高度：正好排 4 行，多出来的上下滑 */
  private cellH(): number {
    const content = Math.max(120, this.panelH - 8 - (this.leftHand ? 0 : 40));
    return content / 4;
  }

  @Builder
  gridCell(sym: string, idx: number) {
    GridItem() {
      Button({ type: ButtonType.Normal, stateEffect: true }) {
        Text(sym)
          .fontSize(17)
          .fontColor(this.palText)
          .textAlign(TextAlign.Center)
          .maxLines(1)
      }
      .backgroundColor(Color.Transparent)
      .width('100%')
      .height('100%')
      .padding(0)
      .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
      .onClick((): void => {
        ImeSession.commitRaw(sym);
        recordPanelUse(sym);
      })
    }
    .height(this.cellH())
    .border({
      width: { right: 0.5, bottom: 0.5 },
      color: this.palFaint
    })
  }

  /** 删除键：点一次删一个，按住连删 */
  @Builder
  delKey() {
    Button({ type: ButtonType.Normal, stateEffect: true }) {
      SymbolGlyph($r('sys.symbol.delete_left'))
        .fontSize(19)
        .fontColor([this.palText])
    }
    .backgroundColor(Color.Transparent)
    .layoutWeight(1)
    .width('100%')
    .padding(4)
    .borderRadius(8)
    .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
    .onTouch((event: TouchEvent): void => {
      if (event.type === TouchType.Down) {
        this.delRepeat.start((): void => {
          ImeSession.backspace();
        });
      } else if (event.type === TouchType.Up || event.type === TouchType.Cancel) {
        this.delRepeat.stop();
        if (event.type === TouchType.Up && !this.delRepeat.fired) {
          ImeSession.backspace();
        }
        this.delRepeat.fired = false;
      }
    })
  }

  @Builder
  lockKey() {
    Button({ type: ButtonType.Normal, stateEffect: true }) {
      SymbolGlyph($r('sys.symbol.lock'))
        .fontSize(17)
        .fontColor([this.lock
          ? this.palBrand : this.palText])
    }
    .backgroundColor(Color.Transparent)
    .layoutWeight(1)
    .width('100%')
    .padding(4)
    .borderRadius(8)
    .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
    .onClick((): void => {
      AppStorage.setOrCreate(ImeState.SYMBOL_LOCK, !this.lock);
    })
  }

  @Builder
  sideCol(showBack: boolean) {
    Column() {
      if (showBack) {
        Button({ type: ButtonType.Normal, stateEffect: true }) {
          Text('返回')
            .fontSize(14)
            .fontColor(this.palText)
            .textAlign(TextAlign.Center)
        }
        .backgroundColor(Color.Transparent)
        .layoutWeight(1)
        .width('100%')
        .padding(4)
        .borderRadius(8)
        .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
        .onClick((): void => {
          ImeSession.backToPrevMode();
        })
      }
      this.delKey()
      this.lockKey()
    }
    .width(46).height('100%')
    .backgroundColor(this.palKeyFn)
    .justifyContent(FlexAlign.SpaceAround)
    .alignItems(HorizontalAlign.Center)
  }

  /** 右手布局底部横排分类 */
  @Builder
  catsRow() {
    Row({ space: 2 }) {
      Button({ type: ButtonType.Normal, stateEffect: true }) {
        SymbolGlyph($r('sys.symbol.keyboard'))
          .fontSize(21)
          .fontColor([this.palGloss])
      }
      .backgroundColor(Color.Transparent)
      .width(50).height(50) //.padding(0)
      .borderRadius(8)
      .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
      .onClick((): void => {
        ImeSession.backToPrevMode();
      })
      Scroll() {
        Row({ space: 2 }) {
          ForEach(this.cats, (c: SymCategory, index: number) => {
            Button({ type: ButtonType.Normal, stateEffect: true }) {
              Text(c.name)
                .fontSize(16)
                .fontColor(index === this.catIndex()
                  ? this.palOnBrand : this.palText)
                .maxLines(1)
            }.height(50)
            .backgroundColor(index === this.catIndex()
              ? this.palPressed : Color.Transparent)
            .padding({ left: 10, right: 10, top: 5, bottom: 5 })
            .borderRadius(8)
            .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
            .onClick((): void => {
              AppStorage.setOrCreate(ImeState.SYMBOL_CAT, index);
            })
          }, (c: SymCategory) => c.name)
        }
      }
      .scrollable(ScrollDirection.Horizontal)
      .scrollBar(BarState.Off)
      .layoutWeight(1)

    }
    .width('100%').height(50).padding({ left: 6 })
    .alignItems(VerticalAlign.Center)
  }

  /** 左手布局：分类竖排在左列（返回键仍在右列，与普通布局一致） */
  @Builder
  catsCol() {
    Column() {
      Scroll() {
        Column({ space: 2 }) {
          ForEach(this.cats, (c: SymCategory, index: number) => {
            Button({ type: ButtonType.Normal, stateEffect: true }) {
              Text(c.name)
                .fontSize(13)
                .fontColor(index === this.catIndex()
                  ? this.palOnBrand : this.palText)
                .textAlign(TextAlign.Center)
                .maxLines(1)
            }
            .backgroundColor(index === this.catIndex()
              ? this.palPressed : Color.Transparent)
            // 统一占满列宽再居中：分类名长短不一，收缩布局会让文字起点参差
            .width('100%')
            .padding({ top: 9, bottom: 9 })
            .borderRadius(8).margin({ left: 4, right: 4 })
            .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
            .onClick((): void => {
              AppStorage.setOrCreate(ImeState.SYMBOL_CAT, index);
            })
          }, (c: SymCategory) => `col_${c.name}`)
        }
      }
      .scrollable(ScrollDirection.Vertical)
      .scrollBar(BarState.Off)
      .layoutWeight(1)

      // 左下角保留键盘图标（点了回键盘）；「返回」移到右列，与普通布局一致
      Button({ type: ButtonType.Normal, stateEffect: true }) {
        SymbolGlyph($r('sys.symbol.keyboard'))
          .fontSize(21)
          .fontColor([this.palGloss])
      }.width("100%").height(42)
      .backgroundColor(Color.Transparent)
      .padding({ left: 9, right: 9, top: 9, bottom: 9 })
      .borderRadius(8)
      .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
      .onClick((): void => {
        ImeSession.backToPrevMode();
      })
    }
    .width(58).height('100%')
    .alignItems(HorizontalAlign.Center)
  }

  build() {
    Column() {
      if (this.leftHand) {
        Row({ space: 3 }) {
          this.catsCol()

          Grid() {
            LazyForEach(this.source, (sym: string, idx: number) => {
              this.gridCell(sym, idx)
            }, (sym: string, idx: number) => `lh_${this.catIndex()}_${idx}_${sym}`)
          }
          .columnsTemplate('1fr 1fr 1fr 1fr')
          .rowsGap(0)
          .columnsGap(0)
          .layoutWeight(1)
          .height('100%')
          .scrollBar(BarState.Off)

          // 返回键位置与普通布局一致：始终在右列（返回/删除/锁定）
          this.sideCol(true)
        }
        .width('100%')
        .layoutWeight(1)
      } else {
        Row({ space: 3 }) {
          Grid() {
            LazyForEach(this.source, (sym: string, idx: number) => {
              this.gridCell(sym, idx)
            }, (sym: string, idx: number) => `${this.catIndex()}_${idx}_${sym}`)
          }
          .columnsTemplate('1fr 1fr 1fr 1fr 1fr 1fr')
          .rowsGap(0)
          .columnsGap(0)
          .layoutWeight(1)
          .height('100%')
          .scrollBar(BarState.Off)

          this.sideCol(true)
        }
        .width('100%')
        .layoutWeight(1)

        this.catsRow()
      }
    }
    .width('100%')
    .height('100%')
    .padding({ left: 3, right: 3, top: 6, bottom: 2 })
  }
}
