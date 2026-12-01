/**
 * 输入法框架粘合层：创建软键盘 Panel、注册输入会话监听、向上屏接口转发。
 * 框架接口用法对齐 docs/design/harmony-ui.md「与 Rust 帧的对接」与参考工程
 * inputMethod-ohos 的 KeyboardController。
 */
import { display } from '@kit.ArkUI';
import { InputMethodSubtype, inputMethodEngine, InputMethodExtensionContext } from '@kit.IMEKit';
import { BusinessError } from '@kit.BasicServicesKit';
import { ImeState, OHOS_BAR_VP } from './ImeState';
import { Palette } from './Palette';

/** 软键盘面板基础总高（vp）：工具栏 + 四行键；切输入法与收起的底栏由系统绘制 */
const PANEL_BASE_VP: number = 272;

export class PanelController {
  private static mContext: InputMethodExtensionContext | undefined = undefined;
  private static panel: inputMethodEngine.Panel | undefined = undefined;
  private static textInputClient: inputMethodEngine.InputClient | undefined = undefined;
  private static kbController: inputMethodEngine.KeyboardController | undefined = undefined;
  private static delegate: inputMethodEngine.KeyboardDelegate = inputMethodEngine.getKeyboardDelegate();
  private static panelShow: boolean = false;

  public static dWidthPx: number = 1080;
  public static densityDPI: number = 480;

  /** inputStop 时由 ImeSession 注册的复位回调，避免 model 层相互 import */
  public static resetHook: (() => void) | undefined = undefined;
  /** inputStart 时由 ImeSession 注册的引擎同步回调（方案、外观、候选条位图） */
  public static startHook: (() => void) | undefined = undefined;

  public static vp2px(vp: number): number {
    return vp * (PanelController.densityDPI / 160);
  }

  /** 面板实际尺寸写回 AppStorage（vp）：键盘按它算键宽键高 */
  private static syncPanelSize(): void {
    const density = PanelController.densityDPI > 0 ? PanelController.densityDPI / 160 : 3;
    AppStorage.setOrCreate(ImeState.PANEL_W, PanelController.dWidthPx / density);
    AppStorage.setOrCreate(ImeState.PANEL_H, PanelController.panelHeightPx() / density);
  }

  /** 键盘高度调节时顶部多出一条把手与提示 */
  private static extraHeightVp(): number {
    return AppStorage.get<string>(ImeState.MODE) === ImeState.MODE_RESIZE ? 56 : 0;
  }

  /** 面板目标高度（px）：基础高度（含调节条与开源鸿蒙底栏）乘上键盘高度缩放 */
  public static panelHeightPx(): number {
    const scale = AppStorage.get<number>(ImeState.KB_SCALE) ?? 1;
    const fit = AppStorage.get<boolean>(ImeState.FULL_FIT) ?? false;
    return PanelController.vp2px(
      (PANEL_BASE_VP + (fit ? OHOS_BAR_VP : 0) + PanelController.extraHeightVp()) * scale);
  }

  /** 键盘高度/缩放变化后重设窗口高度；失败忽略（面板尚未创建时） */
  public static applyKeyboardScale(): void {
    // 先把目标尺寸写进状态，页面立刻按新高度排版；窗口尺寸随后跟上，避免中间帧错位
    PanelController.syncPanelSize();
    const panel = PanelController.panel;
    if (panel === undefined) {
      return;
    }
    panel.resize(PanelController.dWidthPx, PanelController.panelHeightPx()).then((): void => {
      PanelController.syncPanelSize();
    }).catch((): void => {
    });
  }

  public static onCreate(context: InputMethodExtensionContext): void {
    PanelController.mContext = context;
    try {
      const dis = display.getDefaultDisplaySync();
      PanelController.dWidthPx = dis.width;
      PanelController.densityDPI = dis.densityDPI;
    } catch (error) {
      // 取不到屏幕信息时沿用默认值，窗口尺寸在 initWindow 里再试
    }
    // 键盘配色按系统深浅色从内核推一遍（候选条与键面同一份规则）
    try {
      Palette.bind(PanelController.mContext.resourceManager);
    } catch (error) {
      // 读不到配置就用浅色兜底
    }
    PanelController.fullMode = PanelController.queryFullAccess();
    PanelController.registerListeners();
    PanelController.syncPanelSize();
    PanelController.initWindow();
  }

  public static onDestroy(): void {
    PanelController.unregisterListeners();
    if (PanelController.panel) {
      inputMethodEngine.getInputMethodAbility().destroyPanel(PanelController.panel);
      PanelController.panel = undefined;
    }
    PanelController.textInputClient = undefined;
    PanelController.kbController = undefined;
    if (PanelController.mContext) {
      PanelController.mContext.destroy();
      PanelController.mContext = undefined;
    }
    PanelController.panelShow = false;
  }

  /** 初始化软键盘窗口并挂上本输入法的页面 */
  private static initWindow(): void {
    if (PanelController.mContext === undefined) {
      return;
    }
    const panelInfo: inputMethodEngine.PanelInfo = {
      type: inputMethodEngine.PanelType.SOFT_KEYBOARD,
      // 0 = 固定态软键盘（部分 SDK 未导出 FIXED_MODE 常量，直接用数值）
      flag: 0
    };
    inputMethodEngine.getInputMethodAbility()
      .createPanel(PanelController.mContext, panelInfo)
      .then(async (inputPanel: inputMethodEngine.Panel): Promise<void> => {
        PanelController.panel = inputPanel;
        await inputPanel.resize(PanelController.dWidthPx, PanelController.panelHeightPx());
        // 先落尺寸再挂页面，首帧键盘就按真实面板宽度算键宽（否则会用兜底值，右侧留白）
        PanelController.syncPanelSize();
        await inputPanel.setUiContent('inputmethod/pages/Index');
        inputPanel.on('show', (): void => {
          // 面板每次弹出都按当前系统外观重刷配色（深色模式切换后第一帧就是对的）
          Palette.refresh();
          PanelController.panelShow = true;
        });
        inputPanel.on('hide', (): void => {
          PanelController.panelShow = false;
          // 键盘收起即作废本轮组字（引擎丢组句、学习数据落盘）
          if (PanelController.resetHook) {
            PanelController.resetHook();
          } else {
            ImeState.setCode('');
          }
        });
      })
      .catch((err: BusinessError): void => {
        console.error('createPanel failed: ' + JSON.stringify(err));
      });
  }

  private static registerListeners(): void {
    const ability = inputMethodEngine.getInputMethodAbility();
    ability.on('inputStart', (kbController: inputMethodEngine.KeyboardController,
      textInputClient: inputMethodEngine.InputClient): void => {
      PanelController.textInputClient = textInputClient;
      PanelController.kbController = kbController;
      PanelController.fullMode = PanelController.queryFullAccess();
      // 扩展的 onConfigurationUpdate 常收不到系统深浅色切换，弹键盘时按当前配置重刷一遍配色
      Palette.refresh();
      ImeState.init();
      if (PanelController.startHook) {
        PanelController.startHook();
      }
      textInputClient.getEditorAttribute().then((attr: inputMethodEngine.EditorAttribute): void => {
        AppStorage.setOrCreate(ImeState.ENTER_TYPE, attr.enterKeyType);
      }).catch((): void => {
        AppStorage.setOrCreate(ImeState.ENTER_TYPE, 0);
      });
    });
    // SDK 要求 off 时传同一个回调，保存引用
    const inputStopCallback = (): void => {
      // 只复位会话状态；窗口与监听属于 Ability 生命周期，不能在这里销毁
      PanelController.textInputClient = undefined;
      PanelController.kbController = undefined;
      if (PanelController.resetHook) {
        PanelController.resetHook();
      }
    };
    PanelController.inputStopCallback = inputStopCallback;
    ability.on('inputStop', inputStopCallback);
    ability.on('keyboardShow', (): void => {
      Palette.refresh();
      if (!PanelController.panelShow && PanelController.panel) {
        PanelController.panel.show();
      }
    });
    ability.on('keyboardHide', (): void => {
      PanelController.panel?.hide();
    });
    ability.on('setSubtype', (subtype: InputMethodSubtype): void => {
      // 子类型切换（含本应用自己 switchCurrentInputMethodSubtype 触发的）同步到状态
      AppStorage.setOrCreate(ImeState.CHINESE, subtype.id !== 'english');
    });
  }

  private static inputStopCallback: (() => void) | undefined = undefined;

  private static unregisterListeners(): void {
    const ability = inputMethodEngine.getInputMethodAbility();
    ability.off('inputStart');
    if (PanelController.inputStopCallback) {
      ability.off('inputStop', PanelController.inputStopCallback);
    }
    ability.off('keyboardShow');
    ability.off('keyboardHide');
    ability.off('setSubtype');
  }

  /** 完整体验模式的缓存：getSecurityMode 是跨进程调用，按键反馈每键都查（KeyFeedback.tap），
   *  原样每次问一遍会拖慢打字。onCreate 与 inputStart 时刷新，运行中极少变。 */
  private static fullMode: boolean = true;

  public static hasClient(): boolean {
    return PanelController.textInputClient !== undefined;
  }

  /** 完整体验模式才允许声音 / 振动 / 读剪贴板；读不到按可用处理，真调用处再兜底 */
  public static fullAccess(): boolean {
    return PanelController.fullMode;
  }

  private static queryFullAccess(): boolean {
    try {
      return inputMethodEngine.getInputMethodAbility().getSecurityMode()
        === inputMethodEngine.SecurityMode.FULL;
    } catch (error) {
      return true;
    }
  }

  /** 上屏文本（对应 Frame 的 commit 操作） */
  public static insertText(text: string): void {
    PanelController.textInputClient?.insertText(text).catch((): void => {
    });
  }

  /** 退格删字：删光标前 length 个字符（OpenHarmony 的 Forward 指光标前，见 deleteForwardSync 说明） */
  public static deleteForward(length: number): void {
    PanelController.textInputClient?.deleteForward(length).catch((): void => {
    });
  }

  /** 删除光标后 length 个字符（Backward 指光标后） */
  public static deleteBackward(length: number): void {
    PanelController.textInputClient?.deleteBackward(length).catch((): void => {
    });
  }

  /** 光标四向移动：direction 1 上 / 2 下 / 3 左 / 4 右（同 InputClient.moveCursor） */
  public static moveCursor(direction: number): void {
    PanelController.textInputClient?.moveCursor(direction).catch((): void => {
    });
  }

  /** 光标左移一格（成对符号上屏后光标退回中间） */
  public static moveCursorLeft(): void {
    PanelController.moveCursor(3);
  }

  /**
   * 成对符号的右半边：光标后正好是它就删掉重新上屏同一个字（光标落到它后面，
   * 等于跳过补过的右半边）；不是（挪过光标）就照常上屏。对标安卓 Composer 的 skip。
   * 读「光标后的文本」用 getBackward（OpenHarmony 的 Backward 指光标后，与 Forward 相对）。
   */
  public static skipCloser(closer: string): void {
    const client = PanelController.textInputClient;
    if (client === undefined) {
      PanelController.insertText(closer);
      return;
    }
    client.getBackward(closer.length).then((after: string): void => {
      if (after === closer) {
        client.deleteBackward(closer.length).then((): boolean => {
          PanelController.insertText(closer);
          return true;
        }).catch((): void => {
          PanelController.insertText(closer);
        });
      } else {
        PanelController.insertText(closer);
      }
    }).catch((): void => {
      PanelController.insertText(closer);
    });
  }

  /** 光标前后正好是这一对就一起删（成对符号补对后的退格），否则只删光标前一个。
   *  getForward 是光标前（开半边）、getBackward 是光标后（闭半边）；
   *  先 deleteForward 删光标前的开半边，再 deleteBackward 删光标后的闭半边。 */
  public static deletePairIfMatching(pair: string): void {
    const client = PanelController.textInputClient;
    if (client === undefined || pair.length !== 2) {
      PanelController.deleteForward(1);
      return;
    }
    const open = pair.substring(0, 1);
    const close = pair.substring(1, 2);
    Promise.all([client.getForward(1), client.getBackward(1)])
      .then((texts: string[]): void => {
        if (texts.length === 2 && texts[0] === open && texts[1] === close) {
          client.deleteForward(1).then((): boolean => {
            PanelController.deleteBackward(1);
            return true;
          }).catch((): void => {
          });
        } else {
          PanelController.deleteForward(1);
        }
      }).catch((): void => {
        PanelController.deleteForward(1);
      });
  }

  /** 发送回车（按输入框声明的 enterKeyType） */
  public static sendEnter(): void {
    const enterType = AppStorage.get<number>(ImeState.ENTER_TYPE) ?? 0;
    PanelController.textInputClient?.sendKeyFunction(enterType).catch((): void => {
    });
  }

  /** 工具栏 ⌄ 收起键盘 */
  public static hidePanel(): void {
    PanelController.panel?.hide();
  }
}
