/**
 * 功能面板（原型 K15 / K16）：表头两个 tab（常用功能 / 键盘设置）+ 齿轮。
 * 常用功能 5 列宫格 9 项，开着的是品牌色 + 对勾；键盘设置四个就地开关。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState } from '../model/ImeState';
import { PanelHead } from './PanelHead';

class FnItem {
  public id: string = '';
  public label: string = '';
  /** 用字形（繁 / 左）代替图标 */
  public glyph: string = '';
  public icon: Resource | undefined = undefined;

  constructor(id: string, label: string, glyph: string, icon: Resource | undefined) {
    this.id = id;
    this.label = label;
    this.glyph = glyph;
    this.icon = icon;
  }
}

const FN_ITEMS: FnItem[] = [
  new FnItem('emoji', '表情', '', $r('sys.symbol.face_smiling')),
  new FnItem('symbol', '符号', '', $r('sys.symbol.hash')),
  new FnItem('keyboard', '切换键盘', '', $r('sys.symbol.keyboard')),
  new FnItem('trad', '繁体', '繁', undefined),
  new FnItem('leftHand', '左手布局', '左', undefined),
  new FnItem('resize', '键盘高度', '', $r('sys.symbol.arrow_up_and_down_square_portrait')),
  new FnItem('tune', '定制工具栏', '', $r('sys.symbol.slider_horizontal_2')),
  new FnItem('switchIme', '切换输入法', '', $r('sys.symbol.globe_and_keyboard')),
  new FnItem('settings', '设置', '', $r('sys.symbol.gearshape'))
];

class ToggleItem {
  public key: string = '';
  public name: string = '';
  public desc: string = '';

  constructor(key: string, name: string, desc: string) {
    this.key = key;
    this.name = name;
    this.desc = desc;
  }
}

const TOGGLES: ToggleItem[] = [
  new ToggleItem(ImeState.KEY_SOUND, '按键震动', ''),
  new ToggleItem(ImeState.KEY_POPUP, '按键气泡', '按下字母时在上面放大显示'),
  new ToggleItem(ImeState.FULL_FIT, '全面屏适配', '手势条那一截不留白，两个角各放一个键'),
  new ToggleItem(ImeState.KEEP_CHINESE, '换语言时保留中文', '开着时总在中文和选的语言之间切')
];

@Component
export struct FunctionsPanel {
  @StorageLink(ImeState.FN_TAB) tab: number = 0;
  @StorageLink(ImeState.TRAD) trad: boolean = false;
  @StorageLink(ImeState.LEFT_HAND) leftHand: boolean = false;
  @StorageLink(ImeState.KEY_SOUND) keySound: boolean = true;
  @StorageLink(ImeState.KEY_POPUP) keyPopup: boolean = true;
  @StorageLink(ImeState.FULL_FIT) fullFit: boolean = true;
  @StorageLink(ImeState.KEEP_CHINESE) keepChinese: boolean = true;

  private toast(message: string): void {
    try {
      this.getUIContext().getPromptAction().showToast({ message: message });
    } catch (err) {
      // 弹提示失败不影响主流程
    }
  }

  private isOn(id: string): boolean {
    if (id === 'trad') {
      return this.trad;
    }
    if (id === 'leftHand') {
      return this.leftHand;
    }
    return false;
  }

  private value(key: string): boolean {
    if (key === ImeState.KEY_SOUND) {
      return this.keySound;
    }
    if (key === ImeState.KEY_POPUP) {
      return this.keyPopup;
    }
    if (key === ImeState.FULL_FIT) {
      return this.fullFit;
    }
    return this.keepChinese;
  }

  private fire(id: string): void {
    if (id === 'emoji') {
      ImeSession.openEmoji(0);
    } else if (id === 'symbol') {
      ImeSession.openSymbol(0);
    } else if (id === 'keyboard') {
      ImeSession.openPicker();
    } else if (id === 'trad') {
      ImeSession.toggleBool(ImeState.TRAD);
    } else if (id === 'leftHand') {
      ImeSession.toggleBool(ImeState.LEFT_HAND);
    } else if (id === 'resize') {
      ImeSession.openResize();
    } else if (id === 'tune') {
      ImeSession.openToolbarTune();
    } else if (id === 'switchIme') {
      ImeSession.openPicker();
    } else if (id === 'settings') {
      this.toast('完整设置在青简应用里');
    }
  }

  @Builder
  fnCell(item: FnItem) {
    Button({ type: ButtonType.Normal, stateEffect: true }) {
      Column() {
        if (item.glyph.length > 0) {
          Text(item.glyph)
            .fontSize(21)
            .fontWeight(FontWeight.Medium)
            .fontColor(this.isOn(item.id)
              ? $r('app.color.ime_enter') : $r('app.color.ime_key_text'))
            .height(26)
        } else if (item.icon !== undefined) {
          SymbolGlyph(item.icon)
            .fontSize(22)
            .fontColor([this.isOn(item.id)
              ? $r('app.color.ime_enter') : $r('app.color.ime_key_text')])
            .height(26)
        }
        Text(item.label)
          .fontSize(11)
          .fontColor(this.isOn(item.id)
            ? $r('app.color.ime_enter') : $r('app.color.ime_key_text'))
          .maxLines(1)
          .margin({ top: 7 })
      }
      .alignItems(HorizontalAlign.Center)
    }
    .backgroundColor(Color.Transparent)
    .width('100%')
    .padding({ top: 6, bottom: 6 })
    .borderRadius(10)
    .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
    .onClick((): void => {
      this.fire(item.id);
    })
  }

  build() {
    Column() {
      PanelHead({
        tabs: ['常用功能', '键盘设置'],
        selectedTab: this.tab,
        actionKind: 'gear',
        onBack: (): void => {
          ImeSession.backToPrevMode();
        },
        onTab: (index: number): void => {
          AppStorage.setOrCreate(ImeState.FN_TAB, index);
        },
        onAction: (): void => {
          this.toast('完整设置在青简应用里');
        }
      })

      Column() {
        if (this.tab === 0) {
          Grid() {
            ForEach(FN_ITEMS, (item: FnItem) => {
              GridItem() {
                this.fnCell(item)
              }
            }, (item: FnItem) => `fn_${item.id}`)
          }
          .columnsTemplate('1fr 1fr 1fr 1fr 1fr')
          .rowsGap(16)
          .columnsGap(0)
          .width('100%')
        } else {
          Column() {
            ForEach(TOGGLES, (item: ToggleItem, index: number) => {
              Row({ space: 10 }) {
                Column() {
                  Text(item.name)
                    .fontSize(15)
                    .fontColor($r('app.color.ime_key_text'))
                  if (item.desc.length > 0) {
                    Text(item.desc)
                      .fontSize(11)
                      .fontColor($r('app.color.ime_key_sub'))
                      .margin({ top: 2 })
                  }
                }
                .alignItems(HorizontalAlign.Start)
                .layoutWeight(1)

                Toggle({ type: ToggleType.Switch, isOn: this.value(item.key) })
                  .selectedColor($r('app.color.ime_enter'))
                  .switchPointColor(Color.White)
                  .onChange((isOn: boolean): void => {
                    const cur = this.value(item.key);
                    if (cur !== isOn) {
                      ImeSession.toggleBool(item.key);
                    }
                  })
              }
              .width('100%')
              .padding({ left: 14, right: 14, top: 7, bottom: 7 })
              .border({
                width: { bottom: index === TOGGLES.length - 1 ? 0 : 0.5 },
                color: $r('app.color.ime_line')
              })
              .alignItems(VerticalAlign.Center)
            }, (item: ToggleItem) => `tg_${item.key}`)
          }
          .width('100%')
        }
      }
      .width('100%')
      .layoutWeight(1)
      .align(Alignment.Top)
      .padding({ left: 4, right: 4, top: 12 })
      .margin({ left: 3, right: 3, top: 5 })
      .backgroundColor($r('app.color.ime_key'))
      .borderRadius(14)
    }
    .width('100%')
    .height('100%')
    .padding({ bottom: 6 })
  }
}
