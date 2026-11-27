/**
 * 覆盖面板的公共表头（原型 .phead / .chd / .fhd / .khd / .thd / .phd）：
 * 白色圆角卡、高 46、内缩 3；左侧返回（或折叠 / 确认），中间标题或 tab（选中项带 2dp 下划线），
 * 右侧一个动作（图标或文字）。
 * 图标用字符串开关而不是可选 Resource，省掉 undefined 传参。
 * 图标统一走 30×30 的点击位（有按压底色，能看出按钮范围）。
 */
import { ImeState } from '../model/ImeState';
import { Glyph } from './Glyph';

@Component
export struct PanelHead {
  @StorageProp(ImeState.PAL_KEY) palKey: string = '#FFFFFF';
  @StorageProp(ImeState.PAL_BRAND) palBrand: string = '#6E9237';
  @StorageProp(ImeState.PAL_SHADOW) palShadow: string = '#BDC1BA';
  @StorageProp(ImeState.PAL_TEXT) palText: string = '#272727';
  @StorageProp(ImeState.PAL_GLOSS) palGloss: string = '#595959';
  /** 标题模式用 */
  title: string = '';
  /** tab 模式用；非空时中间显示 tab，忽略 title */
  tabs: string[] = [];
  @Prop selectedTab: number = 0;
  /** 左侧：返回箭头 */
  showBack: boolean = true;
  /** 左侧：折叠箭头（添加常用语） */
  leadFold: boolean = false;
  /** 左侧：确认对勾（定制工具栏） */
  leadCheck: boolean = false;
  /** 右侧图标：'' / 'trash' / 'plus' / 'gear'（随 tab 变化，用 @Prop 才会刷新） */
  @Prop actionKind: string = '';
  /** 右侧动作文字（与 actionKind 二选一） */
  actionText: string = '';
  /** 右侧文字是否用强调色 */
  actionAccent: boolean = false;
  onBack: () => void = (): void => {
  };
  onTab: (index: number) => void = (): void => {
  };
  onAction: () => void = (): void => {
  };

  /** 表头图标位：30×30 热区 + 按压底色 */
  @Builder
  iconSlot(icon: Resource, size: number, tint: ResourceColor, act: () => void) {
    Button({ type: ButtonType.Normal, stateEffect: true }) {
      Glyph({ icon: icon, iconSize: size, tint: tint })
    }
    .backgroundColor(Color.Transparent)
    .width(36).height(34).padding(0).borderRadius(8)
    .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
    .onClick((): void => {
      act();
    })
  }

  @Builder
  tabItem(name: string, index: number) {
    Button({ type: ButtonType.Normal, stateEffect: true }) {
      Column() {
        Text(name)
          .fontSize(16)
          .fontWeight(index === this.selectedTab ? FontWeight.Bold : FontWeight.Normal)
          .fontColor(index === this.selectedTab
            ? this.palText : this.palGloss)
        Column()
          .width(26)
          .height(2)
          .borderRadius(1)
          .backgroundColor(index === this.selectedTab ? this.palBrand : Color.Transparent)
          .margin({ top: 3 })
      }
      .alignItems(HorizontalAlign.Center)
    }.height("100%")
    .backgroundColor(Color.Transparent)
    .padding({ left: 6, right: 6 })
    .borderRadius(8)
    .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
    .onClick((): void => {
      this.onTab(index);
    })
  }

  build() {
    Column() {
      Row({ space: 8 }) {
        if (this.showBack) {
          this.iconSlot($r('sys.symbol.chevron_left'), 18, this.palText, (): void => {
            this.onBack();
          })
        } else if (this.leadFold) {
          this.iconSlot($r('sys.symbol.chevron_down'), 18, this.palGloss, (): void => {
            this.onBack();
          })
        } else if (this.leadCheck) {
          this.iconSlot($r('sys.symbol.checkmark'), 19, this.palBrand, (): void => {
            this.onBack();
          })
        } else {
          Column().width(36)
        }

        if (this.tabs.length > 0) {
          Row({ space: 18 }) {
            ForEach(this.tabs, (name: string, index: number) => {
              this.tabItem(name, index)
            }, (name: string) => name)
          }
          .layoutWeight(1)
          .justifyContent(FlexAlign.Center)
          .alignItems(VerticalAlign.Center)
        } else {
          Column() {
            Text(this.title)
              .fontSize(17)
              .fontWeight(FontWeight.Bold)
              .fontColor(this.palText)
            Column()
              .width(52)
              .height(2)
              .borderRadius(1)
              .backgroundColor(this.palBrand)
              .margin({ top: 3 })
          }
          .layoutWeight(1)
          .alignItems(HorizontalAlign.Center)
        }

        if (this.actionText.length > 0) {
          Button({ type: ButtonType.Normal, stateEffect: true }) {
            Text(this.actionText)
              .fontSize(15)
              .fontColor(this.actionAccent
                ? this.palBrand : this.palText)
          }
          .backgroundColor(Color.Transparent)
          .padding({ left: 8, right: 8, top: 5, bottom: 5 })
          .borderRadius(8)
            .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
            .onClick((): void => {
              this.onAction();
            })
        } else if (this.actionKind === 'trash') {
          this.iconSlot($r('sys.symbol.trash'), 18, this.palText, (): void => {
            this.onAction();
          })
        } else if (this.actionKind === 'plus') {
          this.iconSlot($r('sys.symbol.plus'), 18, this.palText, (): void => {
            this.onAction();
          })
        } else if (this.actionKind === 'gear') {
          this.iconSlot($r('sys.symbol.gearshape'), 18, this.palText, (): void => {
            this.onAction();
          })
        } else {
          Column().width(36)
        }
      }
      .width('100%').height(46)
      .borderRadius(13)
      .backgroundColor(this.palKey)
      .shadow({ radius: 1, offsetX: 0, offsetY: 1.5, color: this.palShadow })
      .padding({ left: 10, right: 10 })
      .alignItems(VerticalAlign.Center)
    }
    .width('100%')
    .padding({ left: 3, right: 3, top: 6 })
  }
}
