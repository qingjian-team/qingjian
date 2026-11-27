/**
 * 剪贴板 / 常用语面板（原型 K9 / K10 / K11）：
 * 表头两个 tab + 右上 清空 / 新增；摘要行「共 N/M 条」；条目卡点开才出现操作行
 * （编辑 / 常用语 / 拆词 / 删除），左滑删除用长按菜单代替；常用语底部是分组标签。
 */
import { ImeSession } from '../model/ImeSession';
import { ClipItem, ImeState, PhraseItem } from '../model/ImeState';
import { PanelHead } from './PanelHead';
import { Glyph } from './Glyph';

@Component
export struct ClipboardPanel {
  @StorageLink(ImeState.CLIP_TAB) tab: number = 0;
  @StorageLink(ImeState.CLIP_OPEN) openIndex: number = -1;
  @StorageLink(ImeState.CLIPS) clips: ClipItem[] = [];
  @StorageLink(ImeState.PHRASES) phrases: PhraseItem[] = [];
  @StorageProp(ImeState.PAL_KEY) palKey: string = '#FFFFFF';
  @StorageProp(ImeState.PAL_KEY_FN) palKeyFn: string = '#D3D7CC';
  @StorageProp(ImeState.PAL_PRESSED) palPressed: string = '#D3D7CC';
  @StorageProp(ImeState.PAL_ON_BRAND) palOnBrand: string = '#1F221A';
  @StorageProp(ImeState.PAL_TEXT) palText: string = '#272727';
  @StorageProp(ImeState.PAL_GLOSS) palGloss: string = '#595959';
  @StorageProp(ImeState.PAL_FAINT) palFaint: string = '#D8D8DC';

  private toggle(index: number): void {
    AppStorage.setOrCreate(ImeState.CLIP_OPEN, this.openIndex === index ? -1 : index);
  }

  @Builder
  actRow(index: number, text: string, isPhrase: boolean) {
    Row({ space: 22 }) {
      Button({ type: ButtonType.Normal, stateEffect: true }) {
        Text('编辑')
          .fontSize(13)
          .fontColor(this.palGloss)
      }
      .backgroundColor(Color.Transparent)
      .padding({ left: 6, right: 6, top: 4, bottom: 4 })
      .borderRadius(6)
      .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
      .onClick((): void => {
        ImeSession.openPieces(text);
      })
      if (!isPhrase) {
        Button({ type: ButtonType.Normal, stateEffect: true }) {
          Text('常用语')
            .fontSize(13)
            .fontColor(this.palGloss)
        }
        .backgroundColor(Color.Transparent)
        .padding({ left: 6, right: 6, top: 4, bottom: 4 })
        .borderRadius(6)
        .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
        .onClick((): void => {
          // 带原文进编辑页：确认文字并可选填输入码后再存
          ImeSession.openPhraseEditor(text);
        })
        Button({ type: ButtonType.Normal, stateEffect: true }) {
          Text('拆词')
            .fontSize(13)
            .fontColor(this.palGloss)
        }
        .backgroundColor(Color.Transparent)
        .padding({ left: 6, right: 6, top: 4, bottom: 4 })
        .borderRadius(6)
        .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
        .onClick((): void => {
          ImeSession.openPieces(text);
        })
      }
      Button({ type: ButtonType.Normal, stateEffect: true }) {
        Text('删除')
          .fontSize(13)
          .fontColor($r('app.color.ime_danger'))
      }
      .backgroundColor(Color.Transparent)
      .padding({ left: 6, right: 6, top: 4, bottom: 4 })
      .borderRadius(6)
      .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
      .onClick((): void => {
          if (isPhrase) {
            ImeSession.removePhrase(index);
          } else {
            ImeSession.removeClip(index);
          }
        })
    }
    .width('100%')
    .margin({ top: 8 })
    .padding({ top: 8 })
    .border({ width: { top: 0.5 }, color: this.palFaint })
  }

  @Builder
  clipCard(item: ClipItem, index: number) {
    Column() {
      Row() {
        Text(item.text)
          .fontSize(13)
          .fontColor(this.palText)
          .lineHeight(20)
          .maxLines(this.openIndex === index ? 6 : 3)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
          .layoutWeight(1)
        Button({ type: ButtonType.Normal, stateEffect: true }) {
          Glyph({ icon: $r('sys.symbol.chevron_down'), iconSize: 15, tint: this.palGloss })
        }
        .backgroundColor(Color.Transparent)
        .width(32)
        .height(32)
        .padding(0)
        .rotate({ angle: this.openIndex === index ? 180 : 0 })
        .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
        .onClick((): void => {
          this.toggle(index);
        })
      }
      .width('100%')
      .alignItems(VerticalAlign.Top)

      if (this.openIndex === index) {
        this.actRow(index, item.text, false)
      }
    }
    .width('100%')
    .padding({ left: 14, right: 14, top: 12, bottom: 12 })
    .margin({ left: 8, right: 8, bottom: 8 })
    .backgroundColor(this.palKey)
    .borderRadius(12)
    .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
    .onClick((): void => {
      ImeSession.commitKeep(item.text);
    })
  }

  @Builder
  phraseCard(item: PhraseItem, index: number) {
    Column() {
      Row() {
        Column() {
          Text(item.text)
            .fontSize(15)
            .fontColor(this.palText)
            .maxLines(this.openIndex === index ? 6 : 2)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
          if (item.code.length > 0) {
            Text(item.code)
              .fontSize(11)
              .fontColor(this.palGloss)
              .margin({ top: 3 })
          }
        }
        .alignItems(HorizontalAlign.Start)
        .layoutWeight(1)

        Text(item.group)
          .fontSize(11)
          .fontColor(this.palGloss)
          .backgroundColor(this.palKeyFn)
          .padding({ left: 8, right: 8, top: 3, bottom: 3 })
          .borderRadius(6)
      }
      .width('100%')
      .alignItems(VerticalAlign.Top)

      if (this.openIndex === index) {
        this.actRow(index, item.text, true)
      }
    }
    .width('100%')
    .padding({ left: 14, right: 14, top: 12, bottom: 12 })
    .margin({ left: 8, right: 8, bottom: 8 })
    .backgroundColor(this.palKey)
    .borderRadius(12)
    .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
    .onClick((): void => {
      ImeSession.commitKeep(item.text);
    })
  }

  @Builder
  emptyView(text: string) {
    Text(text)
      .fontSize(13)
      .fontColor(this.palGloss)
      .textAlign(TextAlign.Center)
      .width('100%')
      .padding({ top: 42, bottom: 42 })
  }

  build() {
    Column() {
      PanelHead({
        tabs: ['剪贴板', '常用语'],
        selectedTab: this.tab,
        actionKind: this.tab === 0 ? 'trash' : 'plus',
        onBack: (): void => {
          ImeSession.backToPrevMode();
        },
        onTab: (index: number): void => {
          AppStorage.setOrCreate(ImeState.CLIP_TAB, index);
          AppStorage.setOrCreate(ImeState.CLIP_OPEN, -1);
        },
        onAction: (): void => {
          if (this.tab === 0) {
            ImeSession.clearClips();
          } else {
            ImeSession.openPhraseEditor();
          }
        }
      })

      Text(this.tab === 0
        ? `共 ${this.clips.length}/1000 条`
        : `共 ${this.phrases.length} 条常用语，打输入码可直接出`)
        .fontSize(12)
        .fontColor(this.palGloss)
        .textAlign(TextAlign.Center)
        .width('100%')
        .padding({ top: 8, bottom: 6 })

      Scroll() {
        Column() {
          if (this.tab === 0) {
            if (this.clips.length === 0) {
              this.emptyView('剪贴板还没有内容，复制点什么吧')
            } else {
              ForEach(this.clips, (item: ClipItem, index: number) => {
                this.clipCard(item, index)
              }, (item: ClipItem, index: number) => `c_${index}_${item.time}`)
            }
          } else {
            if (this.phrases.length === 0) {
              this.emptyView('这组还没有常用语，点右上角 + 加一条')
            } else {
              ForEach(this.phrases, (item: PhraseItem, index: number) => {
                this.phraseCard(item, index)
              }, (item: PhraseItem, index: number) => `p_${index}_${item.text}`)
            }
          }
        }
        .width('100%')
      }
      .layoutWeight(1)
      .scrollBar(BarState.Off)
      .align(Alignment.Top)

      if (this.tab === 1) {
        Row() {
          Text('默认')
            .fontSize(14)
            .fontColor(this.palOnBrand)
            .backgroundColor(this.palPressed)
            .padding({ left: 12, right: 12, top: 5, bottom: 5 })
            .borderRadius(8)
        }
        .width('100%')
        .padding({ left: 10, bottom: 8 })
        .justifyContent(FlexAlign.Start)
      }
    }
    .width('100%')
    .height('100%')
  }
}
