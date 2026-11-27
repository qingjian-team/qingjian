/**
 * 输入法扩展入口：HarmonyOS 输入法框架拉起的应用生命周期。
 * 框架事件（inputStart/inputStop 等）在 PanelController 里注册。
 */
import { Want } from '@kit.AbilityKit';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { InputMethodExtensionAbility } from '@kit.IMEKit';
import { PanelController } from './model/PanelController';
import { ImeSession } from './model/ImeSession';
import { DataBootstrap } from './model/DataBootstrap';
import { Native } from './model/Native';

export default class QingjianImeService extends InputMethodExtensionAbility {
  onCreate(want: Want): void {
    // 初始化状态与面板，注册输入会话监听
    ImeSession.init();
    PanelController.onCreate(this.context);
    // M0 冒烟：验 .so 加载、create/push 出口与随包数据解包；M1 把 ImeEngine 接上后这段删除
    try {
      const version = Native.version();
      const dataDir = DataBootstrap.unpack(this.context.resourceManager, this.context.filesDir);
      const handle = dataDir === '' ? 0 : Native.create(dataDir, `${this.context.filesDir}/user`);
      hilog.info(0x0000, 'QingjianIme',
        'M0 smoke: version=%{public}s dataDir=%{public}s handle=%{public}d',
        version, dataDir, handle);
      if (handle !== 0) {
        const frame = Native.push(handle, 'n');
        hilog.info(0x0000, 'QingjianIme', 'M0 smoke push(n): %{public}s', JSON.stringify(frame));
        Native.destroy(handle);
      }
    } catch (err) {
      hilog.error(0x0000, 'QingjianIme', 'M0 smoke failed: %{public}s', String(err));
    }
  }

  onDestroy(): void {
    PanelController.onDestroy();
  }
}
