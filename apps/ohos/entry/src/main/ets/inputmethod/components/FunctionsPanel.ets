/**
 * 功能面板（原型 K15 / K16）：表头两个 tab（常用功能 / 键盘设置）+ 齿轮。
 * 常用功能 5 列宫格 9 项，开着的是品牌色 + 对勾。「键盘设置」tab 与宫格里的「设置」
 * 都进面板内同一个设置页（原 tab 里的快捷开关并进了设置页根列表，见 SettingsNav）；
 * 齿轮只提示完整设置在青简应用里。
 */
import { InputMethodListDialog } from '@kit.IMEKit';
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
  // 手写（K23，第 4 格）：键盘区整块换书写区，与底栏右键同一入口
  new FnItem('handwrite', '手写', '写', undefined),
  new FnItem('trad', '繁体', '繁', undefined),
  new FnItem('leftHand', '左手布局', '左', undefined),
  new FnItem('resize', '键盘高度', '', $r('sys.symbol.arrow_up_and_down_square_portrait')),
  new FnItem('tune', '定制工具栏', '', $r('sys.symbol.slider_horizontal_2')),
  new FnItem('switchIme', '切换输入法', '', $r('sys.symbol.globe_and_keyboard')),
  new FnItem('settings', '设置', '', $r('sys.symbol.gearshape'))
];

@Component
export struct FunctionsPanel {
  @StorageLink(ImeState.FN_TAB) tab: number = 0;
  @StorageLink(ImeState.TRAD) trad: boolean = false;
  @StorageLink(ImeState.LEFT_HAND) leftHand: boolean = false;
  @StorageProp(ImeState.PAL_KEY) palKey: string = '#FFFFFF';
  @StorageProp(ImeState.PAL_BRAND) palBrand: string = '#6E9237';
  @StorageProp(ImeState.PAL_TEXT) palText: string = '#272727';
  @StorageProp(ImeState.PAL_GLOSS) palGloss: string = '#595959';

  /** 系统的输入法列表弹窗：宫格「切换输入法」用（底栏地球同款，参考 inputMethod-ohos） */
  private listController: CustomDialogController = new CustomDialogController({
    builder: InputMethodListDialog(),
    customStyle: true,
    maskColor: '#00000000'
  });

  private toast(message: string): void {
    try {
      this.getUIContext().getPromptAction().showToast({ message: message });
    } catch (err) {
      // 面板还没挂好时提示失败不影响主流程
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

  private fire(id: string): void {
    if (id === 'emoji') {
      ImeSession.openEmoji(0);
    } else if (id === 'symbol') {
      ImeSession.openSymbol(0);
    } else if (id === 'keyboard') {
      ImeSession.openPicker();
    } else if (id === 'handwrite') {
      ImeSession.toggleHandwrite();
    } else if (id === 'trad') {
      ImeSession.toggleBool(ImeState.TRAD);
    } else if (id === 'leftHand') {
      ImeSession.toggleBool(ImeState.LEFT_HAND);
    } else if (id === 'resize') {
      ImeSession.openResize();
    } else if (id === 'tune') {
      ImeSession.openToolbarTune();
    } else if (id === 'switchIme') {
      // 切到设备上其他输入法：弹系统列表（「切换键盘」仍是输入方式面板）
      this.listController.open();
    } else if (id === 'settings') {
      ImeSession.openSettings();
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
              ? this.palBrand : this.palText)
            .height(26)
        } else if (item.icon !== undefined) {
          SymbolGlyph(item.icon)
            .fontSize(22)
            .fontColor([this.isOn(item.id)
              ? this.palBrand : this.palText])
            .height(26)
        }
        Text(item.label)
          .fontSize(11)
          .fontColor(this.isOn(item.id)
            ? this.palBrand : this.palText)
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
          if (index === 1) {
            // 「键盘设置」tab 与宫格里的「设置」进同一个面板内设置页（两个入口都保留）
            ImeSession.openSettings();
          }
        },
        onAction: (): void => {
          this.toast('完整设置在青简应用里');
        }
      })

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
      .layoutWeight(1)
      .align(Alignment.Top)
      .padding({ left: 4, right: 4, top: 12 })
      .margin({ left: 3, right: 3, top: 5 })
      .backgroundColor(this.palKey)
      .borderRadius(14)
    }
    .width('100%')
    .height('100%')
    .padding({ bottom: 6 })
  }
}
