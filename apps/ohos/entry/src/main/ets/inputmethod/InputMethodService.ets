/**
 * 输入法扩展入口：HarmonyOS 输入法框架拉起的应用生命周期。
 * 引擎装配（随包数据解包 + Engine 建）在 onCreate 一次做完；输入会话的起止由
 * PanelController 的 inputStart / inputStop 回调接（syncEngine / resetHook）。
 * 框架事件（inputStart/inputStop 等）在 PanelController 里注册。
 */
import { Configuration, ConfigurationConstant, Want } from '@kit.AbilityKit';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { InputMethodExtensionAbility } from '@kit.IMEKit';
import { PanelController } from './model/PanelController';
import { ImeSession } from './model/ImeSession';
import { DataBootstrap } from './model/DataBootstrap';
import { ImeDataSync } from './model/ImeDataSync';
import { ImeEngine } from './model/ImeEngine';
import { ImePrefs } from './model/ImePrefs';
import { ImeShare } from './model/ImeShare';
import { Native } from './model/Native';
import { Palette } from './model/Palette';
import { KeyFeedback } from './model/KeyFeedback';

const DOMAIN = 0x0000;
const TAG = 'QingjianIme';

export default class QingjianImeService extends InputMethodExtensionAbility {
  onCreate(want: Want): void {
    // 初始化状态与面板，注册输入会话监听
    ImeSession.init();
    // 设置落盘（dataGroupIds 批下来时与主应用走共享沙箱）
    ImePrefs.init(this.context);
    // 按键音与振动：音效池只读包内 rawfile，基础体验模式下调用会失败并静默降级
    KeyFeedback.init(this.context);
    PanelController.onCreate(this.context);
    // 引擎装配：随包数据解到 filesDir/data（.qj 要 mmap，必须真文件），学习数据落 filesDir/user。
    // 装不上（handle 0）就字母原样上屏，与安卓「没装好之前字母原样上屏」一致
    try {
      const dataDir = DataBootstrap.unpack(this.context.resourceManager, this.context.filesDir);
      // 共享沙箱批下来时学习数据放共享目录（主应用设置页读同一份统计与生词本）；
      // 没批下来退回扩展自己的 filesDir/user。getGroupDir 是异步的，先探测再装配。
      void ImeShare.init(this.context).then((): void => {
        try {
          const dataDir2 = DataBootstrap.unpack(this.context.resourceManager, this.context.filesDir);
          const group = ImeShare.groupDir();
          const userDir = group !== '' ? `${group}/user` : `${this.context.filesDir}/user`;
          if (dataDir2 !== '') {
            ImeEngine.start(dataDir2, userDir);
            // 主应用放进共享沙箱的词库与通讯录在这里接进来
            ImeDataSync.sync(this.context);
          }
          hilog.info(DOMAIN, TAG,
            'engine: dataDir=%{public}s userDir=%{public}s handle=%{public}d version=%{public}s',
            dataDir2, userDir, ImeEngine.handle, Native.version());
        } catch (err) {
          hilog.error(DOMAIN, TAG, 'engine failed: %{public}s', String(err));
        }
        ImeSession.syncEngine();
      });
    } catch (err) {
      hilog.error(DOMAIN, TAG, 'engine bootstrap failed: %{public}s', String(err));
    }
  }

  /** 系统深浅色变了：键盘配色与候选条跟着换 */
  onConfigurationUpdate(newConfig: Configuration): void {
    Palette.onConfigChange(newConfig.colorMode);
  }

  onDestroy(): void {
    // 学习数据落盘：销毁会话带 flush_learning
    ImeEngine.stop();
    PanelController.onDestroy();
  }
}
