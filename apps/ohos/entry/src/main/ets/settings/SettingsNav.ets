/**
 * 设置二级页导航（应用与输入法面板共用）：一个返回 + 标题的顶栏和按 id 换页的栈。
 * 面板里（K16 功能面板的「键盘设置」tab 与「设置」按钮，两个入口进同一个页）与主应用
 * （A2 设置主页的行）都进这里；导入 / 通讯录等只有主应用能做的任务，在扩展里隐藏
 * （allowImport=false）。面板侧根列表顶部带原「键盘设置」tab 的快捷开关（showRoot 时显示）。
 */
import { AppearanceSettingsPage } from './AppearanceSettings';
import { AboutSettingsPage, DataSettingsPage, StatsSettingsPage } from './DataPages';
import { DictSettingsPage } from './DictSettings';
import { CloudPage, VoicePage } from './NetworkSettings';
import { HandwritingSettingsPage } from './HandwritingSettings';
import { InputSettingsPage } from './InputSettings';
import { KeyboardSettingsPage } from './KeyboardSettings';
import { LicensesPage } from './LicensesPage';
import { SetGroupTitle, SetHeader } from './SettingsUI';
import { ImeSession } from '../inputmethod/model/ImeSession';
import { ImeState } from '../inputmethod/model/ImeState';

/** 页 id → 标题 */
const TITLES: string[][] = [
  ['input', '输入'],
  ['handwrite', '手写'],
  ['keyboard', '键盘'],
  ['appearance', '外观'],
  ['dict', '词库'],
  ['cloud', '云端大模型'],
  ['voice', '语音识别'],
  ['stats', '输入统计'],
  ['data', '数据'],
  ['about', '关于'],
  ['licenses', '开源许可']
];

/** 面板根列表顶部的快捷开关（原功能面板「键盘设置」tab 的内容） */
const QUICK_TOGGLES: string[][] = [
  [ImeState.KEY_SOUND, '按键震动', ''],
  [ImeState.KEY_CLICK_SOUND, '按键声音', ''],
  [ImeState.KEY_POPUP, '按键气泡', '按下字母时在上面放大显示'],
  [ImeState.FULL_FIT, '开源鸿蒙适配', '开源鸿蒙没有系统底栏时自画一条：左切换输入法，右手写'],
  [ImeState.KEEP_CHINESE, '换语言时保留中文', '开着时总在中文和选的语言之间切']
];

@Component
export struct SettingsNav {
  /** 只有主应用为 true（扩展里隐藏导入与通讯录） */
  allowImport: boolean = true;
  /** 空栈时显示一级入口列表（键盘面板里的设置用） */
  showRoot: boolean = false;
  /** 返回栈空了时的回调（应用里关二级页，面板里回键盘） */
  onExit: () => void = (): void => {
  };
  /** 页面栈（宿主持有：系统返回键也走同一份栈） */
  @Link stack: string[];
  /** 快捷开关的当前值（@StorageLink 与键盘面板同一份 AppStorage） */
  @StorageLink(ImeState.KEY_SOUND) keySound: boolean = true;
  @StorageLink(ImeState.KEY_CLICK_SOUND) keyClickSound: boolean = true;
  @StorageLink(ImeState.KEY_POPUP) keyPopup: boolean = true;
  @StorageLink(ImeState.FULL_FIT) fullFit: boolean = true;
  @StorageLink(ImeState.KEEP_CHINESE) keepChinese: boolean = true;

  /** 页 id → 标题 */
  private title(page: string): string {
    const hit = TITLES.find((t: string[]): boolean => t[0] === page);
    return hit === undefined ? '设置' : hit[1];
  }

  /** 面板里的一级入口（扩展里不列词库页？词库页本身会隐藏导入，列表保留查看） */
  private rootPages(): string[] {
    return ['input', 'handwrite', 'keyboard', 'appearance', 'dict', 'stats', 'cloud', 'voice', 'data', 'about'];
  }

  /** 快捷开关的当前值 */
  private toggleValue(key: string): boolean {
    if (key === ImeState.KEY_SOUND) {
      return this.keySound;
    }
    if (key === ImeState.KEY_CLICK_SOUND) {
      return this.keyClickSound;
    }
    if (key === ImeState.KEY_POPUP) {
      return this.keyPopup;
    }
    if (key === ImeState.FULL_FIT) {
      return this.fullFit;
    }
    return this.keepChinese;
  }

  /** 面板根列表顶部：原「键盘设置」tab 的快捷开关（同一份 AppStorage，改了即时生效） */
  @Builder
  quickToggles() {
    Column() {
      ForEach(QUICK_TOGGLES, (item: string[], index: number) => {
        Row({ space: 10 }) {
          Column() {
            Text(item[1])
              .fontSize(16)
              .fontColor($r('app.color.set_text'))
            if (item[2].length > 0) {
              Text(item[2])
                .fontSize(12)
                .fontColor($r('app.color.set_sub'))
                .margin({ top: 3 })
            }
          }
          .alignItems(HorizontalAlign.Start)
          .layoutWeight(1)

          Toggle({ type: ToggleType.Switch, isOn: this.toggleValue(item[0]) })
            .selectedColor($r('app.color.set_brand'))
            .switchPointColor(Color.White)
            .onChange((isOn: boolean): void => {
              if (this.toggleValue(item[0]) !== isOn) {
                ImeSession.toggleBool(item[0]);
              }
            })
        }
        .width('100%')
        .padding({ left: 14, right: 14, top: 8, bottom: 8 })
        .border({
          width: { bottom: index === QUICK_TOGGLES.length - 1 ? 0 : 0.5 },
          color: $r('app.color.set_line')
        })
        .alignItems(VerticalAlign.Center)
      }, (item: string[]) => `qt_${item[0]}`)
    }
    .width('100%')
    .backgroundColor($r('app.color.set_card'))
    .borderRadius(12)
    .padding({ top: 4, bottom: 4 })
  }

  @Builder
  rootList() {
    Scroll() {
      Column() {
        SetGroupTitle({ label: '键盘' })
        this.quickToggles()

        SetGroupTitle({ label: '更多设置' })
        Column() {
          ForEach(this.rootPages(), (page: string, index: number) => {
            Row() {
              Text(this.title(page))
                .fontSize(16)
                .fontColor($r('app.color.set_text'))
              Blank()
              Text('›')
                .fontSize(18)
                .fontColor($r('app.color.set_faint'))
            }
            .width('100%')
            .height(48)
            .padding({ left: 14, right: 14 })
            .backgroundColor($r('app.color.set_card'))
            .border({
              width: { bottom: index === this.rootPages().length - 1 ? 0 : 0.5 },
              color: $r('app.color.set_line')
            })
            .onClick((): void => {
              this.stack.push(page);
            })
          }, (page: string) => `root_${page}`)
        }
        .width('100%')
        .backgroundColor($r('app.color.set_card'))
        .borderRadius(12)
        .padding({ top: 4, bottom: 4 })

        // 底部留白：面板高度小，最后几行要能滚进可视区
        Column().height(24)
      }
      .width('100%')
    }
    .width('100%')
    .layoutWeight(1)
    .padding({ left: 16, right: 16, top: 12, bottom: 8 })
    .scrollBar(BarState.Off)
    .align(Alignment.Top)
  }

  /** 栈顶页 id。pageBody 必须在 builder 体内经它读 this.stack 才参与依赖追踪：@Builder 的参数按值传递，栈顶变了实参不会重求值（从 about 往 licenses 推第二层时 pageBody 会停在旧页） */
  private topPage(): string {
    return this.stack.length > 0 ? this.stack[this.stack.length - 1] : '';
  }

  @Builder
  pageBody() {
    if (this.topPage() === 'input') {
      InputSettingsPage()
    } else if (this.topPage() === 'handwrite') {
      HandwritingSettingsPage()
    } else if (this.topPage() === 'keyboard') {
      KeyboardSettingsPage()
    } else if (this.topPage() === 'appearance') {
      AppearanceSettingsPage()
    } else if (this.topPage() === 'dict') {
      DictSettingsPage({ allowImport: this.allowImport })
    } else if (this.topPage() === 'cloud') {
      CloudPage()
    } else if (this.topPage() === 'voice') {
      VoicePage()
    } else if (this.topPage() === 'stats') {
      StatsSettingsPage()
    } else if (this.topPage() === 'data') {
      DataSettingsPage()
    } else if (this.topPage() === 'about') {
      AboutSettingsPage({ onOpenLicenses: (): void => {
        this.stack.push('licenses');
      } })
    } else if (this.topPage() === 'licenses') {
      LicensesPage()
    }
  }

  build() {
    Column() {
      if (this.stack.length === 0) {
        if (this.showRoot) {
          // 根列表也带顶栏：面板里的「返回」回键盘
          SetHeader({
            title: '设置',
            onBack: this.onExit
          })
          this.rootList()
        } else {
          Column()
        }
      } else {
        SetHeader({
          title: this.title(this.stack[this.stack.length - 1]),
          onBack: (): void => {
            this.popOrClose();
          }
        })
        // 二级页的 Scroll 自己声明 height('100%')，直接跟在 48vp 顶栏后会多出 48vp 溢出容器底部；
        // 包一层 layoutWeight(1) 让它只占剩余高度，列表才能滚到末尾
        Column() {
          this.pageBody()
        }
        .width('100%')
        .layoutWeight(1)
      }
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.set_bg'))
  }

  /** 顶栏返回：栈里还有页就弹一层；只剩一层时——应用里关二级页，面板里回到根列表（根列表的返回才回键盘） */
  public popOrClose(): void {
    if (this.stack.length > 1) {
      this.stack.pop();
      return;
    }
    this.stack.splice(0, this.stack.length);
    if (!this.showRoot) {
      this.onExit();
    }
  }
}
