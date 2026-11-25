/**
 * 输入法扩展入口：HarmonyOS 输入法框架拉起的应用生命周期。
 * 框架事件（inputStart/inputStop 等）在 PanelController 里注册。
 */
import { Want } from '@kit.AbilityKit';
import { InputMethodExtensionAbility } from '@kit.IMEKit';
import { PanelController } from './model/PanelController';
import { ImeSession } from './model/ImeSession';

export default class QingjianImeService extends InputMethodExtensionAbility {
  onCreate(want: Want): void {
    // 初始化状态与面板，注册输入会话监听
    ImeSession.init();
    PanelController.onCreate(this.context);
  }

  onDestroy(): void {
    PanelController.onDestroy();
  }
}
