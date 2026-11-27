/**
 * 输入法面板里的设置（M5）：设置二级页直接住在键盘面板里（K16 功能面板的「设置」进这里），
 * 不依赖主应用——安全模式下扩展打不开文件选择器，所以导入 / 通讯录只在主应用里可用
 * （SettingsNav 的 allowImport=false），其余输入 / 键盘 / 外观 / 云端 / 语音 / 统计 / 数据
 * / 关于就地可用。改动即时生效并落盘。根列表带顶栏，「返回」回键盘。
 */
import { SettingsNav } from '../../settings/SettingsNav';
import { ImeSession } from '../model/ImeSession';
import { ImeState } from '../model/ImeState';

@Component
export struct SettingsPanel {
  /** 二级页导航栈（面板持有，进面板时是空的 = 根列表） */
  @State stack: string[] = [];

  build() {
    Column() {
      SettingsNav({
        stack: this.stack,
        allowImport: false,
        showRoot: true,
        onExit: (): void => {
          ImeSession.backToPrevMode();
        }
      })
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.set_bg'))
  }
}
