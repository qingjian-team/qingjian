/**
 * 输入方式（原型 K14）：5 列键帽，当前方案品牌描边 + 浅底 + 右上对勾。
 * 选中即切换方案；26 键 / 九宫格两种形态跟着方案走。末位「手写」不是方案，
 * 是进手写面板（K21）的入口，与 K22 / K23 同一层。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState } from '../model/ImeState';
import { PanelHead } from './PanelHead';

class SchemeItem {
  public id: string = '';
  public glyph: string = '';
  public num: string = '';
  public name: string = '';

  constructor(id: string, glyph: string, num: string, name: string) {
    this.id = id;
    this.glyph = glyph;
    this.num = num;
    this.name = name;
  }
}

const SCHEMES: SchemeItem[] = [
  new SchemeItem('pinyin9', '拼', '9', '拼音 9 键'),
  new SchemeItem('pinyin26', '拼', '26', '拼音 26 键'),
  new SchemeItem('shuangpin', '双', '26', '双拼'),
  new SchemeItem('wubi86', '五', '86', '五笔 86'),
  new SchemeItem('zhuyin', 'ㄅ', '26', '注音大千'),
  new SchemeItem('english26', 'EN', '26', '英文 26'),
  new SchemeItem('japanese', 'あ', '26', '日语 罗马音'),
  new SchemeItem('handwrite', '手', '写', '手写')
];

@Component
export struct KeyboardPicker {
  @StorageLink(ImeState.SCHEME) scheme: string = 'pinyin26';
  @StorageProp(ImeState.MODE) mode: string = ImeState.MODE_QWERTY;
  @StorageProp(ImeState.PAL_KEY) palKey: string = '#FFFFFF';
  @StorageProp(ImeState.PAL_PRESSED) palPressed: string = '#D3D7CC';
  @StorageProp(ImeState.PAL_BRAND) palBrand: string = '#6E9237';
  @StorageProp(ImeState.PAL_TEXT) palText: string = '#272727';
  @StorageProp(ImeState.PAL_GLOSS) palGloss: string = '#595959';

  /** 这一项是不是选中态：方案按 scheme，手写按当前是不是手写面板 */
  private isOn(item: SchemeItem): boolean {
    if (item.id === 'handwrite') {
      return this.mode === ImeState.MODE_HANDWRITE;
    }
    return this.scheme === item.id;
  }

  build() {
    Column() {
      PanelHead({
        title: '输入方式',
        actionKind: 'gear',
        onBack: (): void => {
          ImeSession.backToPrevMode();
        },
        onAction: (): void => {
          ImeSession.openSettings();
        }
      })

      Column() {
        Grid() {
          ForEach(SCHEMES, (item: SchemeItem) => {
            GridItem() {
              Button({ type: ButtonType.Normal, stateEffect: true }) {
              Column() {
                Stack({ alignContent: Alignment.TopEnd }) {
                  Column() {
                    Text(item.glyph)
                      .fontSize(17)
                      .fontWeight(FontWeight.Bold)
                      .fontColor(this.palText)
                    Text(item.num)
                      .fontSize(8)
                      .fontColor(this.palGloss)
                      .margin({ top: 1 })
                  }
                  .width(50)
                  .height(36)
                  .borderRadius(7)
                  .border({
                    width: 1.5,
                    color: this.isOn(item) ? this.palBrand : this.palText
                  })
                  .backgroundColor(this.isOn(item)
                    ? this.palPressed : Color.Transparent)
                  .justifyContent(FlexAlign.Center)

                  if (this.isOn(item)) {
                    Text('✓')
                      .fontSize(9)
                      .fontColor(Color.White)
                      .textAlign(TextAlign.Center)
                      .width(16)
                      .height(16)
                      .borderRadius(8)
                      .backgroundColor(this.palBrand)
                      .offset({ x: 4, y: -6 })
                  }
                }

                Text(item.name)
                  .fontSize(11)
                  .fontColor(this.palText)
                  .maxLines(1)
                  .margin({ top: 4 })
              }
              .alignItems(HorizontalAlign.Center)
              }
              .backgroundColor(Color.Transparent)
              .width('100%')
              .padding(4)
              .borderRadius(12)
              .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
              .onClick((): void => {
                if (item.id === 'handwrite') {
                  // 手写不是方案：进手写面板（K21），退出回之前的键盘形态
                  ImeSession.toggleHandwrite();
                } else {
                  ImeSession.selectScheme(item.id);
                  ImeSession.backToPrevMode();
                }
              })
            }
          }, (item: SchemeItem) => `scheme_${item.id}`)
        }
        .columnsTemplate('1fr 1fr 1fr 1fr 1fr')
        .rowsGap(14)
        .columnsGap(0)
        .width('100%')
        .padding({ top: 4 })
      }
      .width('100%')
      .layoutWeight(1)
      .padding({ left: 6, right: 6, top: 10 })
      .margin({ left: 3, right: 3, top: 5 })
      .backgroundColor(this.palKey)
      .borderRadius(14)
      .align(Alignment.Top)
    }
    .width('100%')
    .height('100%')
    .padding({ bottom: 6 })
  }
}
