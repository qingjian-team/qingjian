/**
 * 开源鸿蒙适配底栏（「开源鸿蒙适配」开时挂在面板最下方，全形态都显示）：
 * 商业版鸿蒙的系统底栏（切输入法 / 收起）在开源鸿蒙上没有，这里自画一条补上。
 * 左侧地球弹系统的输入法列表（InputMethodListDialog，参考 inputMethod-ohos 工具栏的做法）；
 * 右侧「写」进出手写输入模式（再次点回当前键盘形态）。
 *
 * 按钮给显式尺寸：图标不能用内部 width('100%') 的 Glyph（会撑破不定宽按钮）。
 */
import { InputMethodListDialog } from '@kit.IMEKit';
import { ImeSession } from '../model/ImeSession';
import { ImeState, OHOS_BAR_VP } from '../model/ImeState';

/** 底栏按钮尺寸（vp）：贴着面板圆角放，宽一点才不会被圆角裁掉一半 */
const BTN_W: number = 48;
const BTN_H: number = 32;

@Component
export struct OhosBottomBar {
  @StorageProp(ImeState.PAL_GLOSS) palGloss: string = '#595959';
  @StorageProp(ImeState.PAL_TEXT) palText: string = '#272727';
  @StorageProp(ImeState.PAL_BRAND) palBrand: string = '#6E9237';
  @StorageLink(ImeState.MODE) mode: string = ImeState.MODE_QWERTY;
  /** 系统的输入法列表弹窗：列出设备上已装的输入法供切换 */
  private listController: CustomDialogController = new CustomDialogController({
    builder: InputMethodListDialog(),
    customStyle: true,
    maskColor: '#00000000'
  });

  /** 左：地球，弹系统输入法列表 */
  @Builder
  imeButton() {
    Button({ type: ButtonType.Normal, stateEffect: true }) {
      SymbolGlyph($r('sys.symbol.globe_and_keyboard'))
        .fontSize(20)
        .fontColor([this.palGloss])
    }
    .backgroundColor(Color.Transparent)
    .width(BTN_W)
    .height(BTN_H)
    .padding(0)
    .borderRadius(10)
    .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
    .onClick((): void => {
      this.listController.open();
    })
  }

  /** 右：手写开关，手写态下亮起；再点一次回当前键盘形态 */
  @Builder
  handwriteButton() {
    Button({ type: ButtonType.Normal, stateEffect: true }) {
      Text('写')
        .fontSize(17)
        .fontWeight(FontWeight.Medium)
        .fontColor(this.mode === ImeState.MODE_HANDWRITE ? this.palBrand : this.palText)
    }
    .backgroundColor(Color.Transparent)
    .width(BTN_W)
    .height(BTN_H)
    .padding(0)
    .borderRadius(10)
    .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
    .onClick((): void => {
      ImeSession.toggleHandwrite();
    })
  }

  build() {
    Row() {
      this.imeButton()
      Blank()
      this.handwriteButton()
    }
    .width('100%')
    .height(OHOS_BAR_VP)
    .padding({ left: 8, right: 8 })
    .alignItems(VerticalAlign.Center)
  }
}
