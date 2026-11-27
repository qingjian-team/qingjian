/**
 * 滑动选词（原型 K13）：把剪贴板里的一段文字摊开，全选 / 复制 / 完成。
 * 全选后整段套强调底；复制写回系统剪贴板；完成回上一屏。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState } from '../model/ImeState';
import { PanelHead } from './PanelHead';

@Component
export struct PiecesPanel {
  @StorageLink(ImeState.PIECE_TEXT) text: string = '';
  @State selected: boolean = false;
  @StorageProp(ImeState.PAL_KEY) palKey: string = '#FFFFFF';
  @StorageProp(ImeState.PAL_PRESSED) palPressed: string = '#D3D7CC';
  @StorageProp(ImeState.PAL_BRAND) palBrand: string = '#6E9237';
  @StorageProp(ImeState.PAL_ON_BRAND) palOnBrand: string = '#1F221A';
  @StorageProp(ImeState.PAL_TEXT) palText: string = '#272727';

  build() {
    Column() {
      PanelHead({
        title: '滑动选词',
        onBack: (): void => {
          ImeSession.backToPrevMode();
        }
      })

      Scroll() {
        Text(this.text)
          .fontSize(14)
          .fontColor(this.selected
            ? this.palOnBrand : this.palText)
          .backgroundColor(this.selected
            ? this.palPressed : this.palKey)
          .padding({ left: 10, right: 10, top: 12, bottom: 12 })
          .width('100%')
          .borderRadius(10)
          .lineHeight(22)
      }
      .scrollable(ScrollDirection.Vertical)
      .scrollBar(BarState.Off)
      .layoutWeight(1)
      .width('100%')
      .padding({ left: 6, right: 6, top: 6 })
      .align(Alignment.Top)

      // 三个动作键
      Row({ space: 10 }) {
        Text('全选')
          .fontSize(16)
          .fontColor(this.palText)
          .textAlign(TextAlign.Center)
          .layoutWeight(1)
          .height(44)
          .borderRadius(10)
          .backgroundColor(this.palKey)
          .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
          .onClick((): void => {
            this.selected = !this.selected;
          })
        Text('复制')
          .fontSize(16)
          .fontColor(this.palText)
          .textAlign(TextAlign.Center)
          .layoutWeight(1)
          .height(44)
          .borderRadius(10)
          .backgroundColor(this.palKey)
          .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
          .onClick((): void => {
            ImeSession.copyToPasteboard(this.text);
            ImeSession.addClip(this.text);
          })
        Text('完成')
          .fontSize(16)
          .fontColor(Color.White)
          .textAlign(TextAlign.Center)
          .layoutWeight(1)
          .height(44)
          .borderRadius(10)
          .backgroundColor(this.palBrand)
          .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
          .onClick((): void => {
            ImeSession.backToPrevMode();
          })
      }
      .width('100%')
      .padding({ left: 8, right: 8, top: 8, bottom: 10 })
    }
    .width('100%')
    .height('100%')
  }
}
