/**
 * 输入法设置的落盘（preferences，同步读写，KeyboardController 非 UI、启动早期就要用，见参考工程 ImePrefs）。
 * 键盘面板与设置应用共用同一批 AppStorage 键（ImeState），这里负责三层搬运：
 * preferences ↔ AppStorage ↔ 引擎（InputOptions / 方案）。改动即写盘，重启保留。
 *
 * 主应用与输入法扩展是两个沙箱：配置了 dataGroupIds（AGC 申请下来）时经共享沙箱互见，
 * 没配置时各自一份（键盘内设置仍完整可用，主应用改动只在本应用生效），不报错。
 */
import { preferences } from '@kit.ArkData';
import { Context } from '@kit.AbilityKit';
import { ImeState } from './ImeState';
import { DeviceKind } from './DeviceKind';
import { InputOptionsJson } from './SettingsJson';

/** AGC「输入法应用内数据共享」批下来的 data-group-id；没申请到时 getPreferencesSync 会抛，走本地沙箱 */
const DATA_GROUP_ID = 'qingjian_shared';

const STORE_NAME = 'qj_prefs';

export class ImePrefs {
  private static store: preferences.Preferences | undefined = undefined;
  /** 共享沙箱是否可用（决定设置页要不要提示「另一端不同步」） */
  public static shared: boolean = false;
  /** 设置写盘后的通知钩子：主应用与输入法扩展是两个进程，另一端要靠它知道设置变了
   *  （ImeSession.init 里挂上广播，避免 ImePrefs ↔ ImeSession 循环 import） */
  public static onSettingsPersisted: (() => void) | undefined = undefined;

  /** 进程内一次：InputMethodService.onCreate 与 EntryAbility.onCreate 各调一次 */
  public static init(context: Context): void {
    if (ImePrefs.store !== undefined) {
      return;
    }
    try {
      ImePrefs.store = preferences.getPreferencesSync(context, {
        name: STORE_NAME,
        dataGroupId: DATA_GROUP_ID
      });
      ImePrefs.shared = true;
    } catch (err) {
      // data-group-id 还没批下来：退回本沙箱
      try {
        ImePrefs.store = preferences.getPreferencesSync(context, { name: STORE_NAME });
      } catch (inner) {
        return;
      }
    }
    ImePrefs.loadIntoStorage();
  }

  /** 读出的值写进 AppStorage（UI 与引擎从那里取；缺省值与 ImeState.init 一致） */
  private static loadIntoStorage(): void {
    AppStorage.setOrCreate(ImeState.SCHEME, ImePrefs.getString('scheme', 'pinyin26'));
    AppStorage.setOrCreate(ImeState.TRAD, ImePrefs.getBool('trad', false));
    AppStorage.setOrCreate(ImeState.KEY_SOUND, ImePrefs.getBool('keyVibrate', true));
    AppStorage.setOrCreate(ImeState.KEY_CLICK_SOUND, ImePrefs.getBool('keySound', true));
    AppStorage.setOrCreate(ImeState.KEY_POPUP, ImePrefs.getBool('keyPopup', true));
    // 缺省按设备：开源鸿蒙（缺系统底栏）开，鸿蒙 OS 关；存过值的老用户不变
    AppStorage.setOrCreate(ImeState.FULL_FIT, ImePrefs.getBool('fullFit', DeviceKind.isOhos()));
    // 标点键的键面与转换跟着这个开关走（KeyLayout 读 AppStorage 这一个键）
    AppStorage.setOrCreate(ImeState.FULL_WIDTH, ImePrefs.fullWidthPunctuation());
    AppStorage.setOrCreate(ImeState.KEEP_CHINESE, ImePrefs.getBool('keepChinese', true));
    AppStorage.setOrCreate(ImeState.LEFT_HAND, ImePrefs.getBool('leftHand', false));
    // 手写面板的田字参考格（A12，缺省开）
    AppStorage.setOrCreate(ImeState.HW_GRID, ImePrefs.getBool('hwGrid', true));
    // 键盘布局（中文基准形态）也持久化：九宫格收起 / 重启后还是九宫格（ImeState.init 在
    // 本函数之前跑过，这里的覆盖就是恢复存盘值）
    const zhMode = ImePrefs.zhMode();
    AppStorage.setOrCreate(ImeState.ZH_MODE, zhMode);
    AppStorage.setOrCreate(ImeState.MODE, zhMode);
    AppStorage.setOrCreate(ImeState.PREV_MODE, zhMode);
    AppStorage.setOrCreate(ImeState.KB_SCALE, ImePrefs.getNumber('kbScale', 1));
    AppStorage.setOrCreate(ImeState.CANDIDATE_SCALE, ImePrefs.candidateScale());
    // 老版本保存的工具栏没有安全粘贴：升级后补到最前面，其余顺序不动
    const savedTools = ImePrefs.getStringArray('tools', ImeState.DEFAULT_TOOLS);
    if (savedTools.indexOf('safepaste') < 0) {
      savedTools.unshift('safepaste');
    }
    AppStorage.setOrCreate<string[]>(ImeState.TOOLS, savedTools);
  }

  // ---------- 基础读写（写完即落盘） ----------

  private static getBool(key: string, fallback: boolean): boolean {
    return ImePrefs.store !== undefined ? (ImePrefs.store.getSync(key, fallback) as boolean) : fallback;
  }

  private static getNumber(key: string, fallback: number): number {
    return ImePrefs.store !== undefined
      ? (ImePrefs.store.getSync(key, fallback) as number) : fallback;
  }

  private static getString(key: string, fallback: string): string {
    return ImePrefs.store !== undefined
      ? (ImePrefs.store.getSync(key, fallback) as string) : fallback;
  }

  private static getStringArray(key: string, fallback: string[]): string[] {
    const json = ImePrefs.getString(key, '');
    if (json.length === 0) {
      return fallback;
    }
    try {
      return JSON.parse(json) as string[];
    } catch (err) {
      return fallback;
    }
  }

  public static setBool(key: string, value: boolean): void {
    ImePrefs.store?.putSync(key, value);
    ImePrefs.flush();
  }

  public static setNumber(key: string, value: number): void {
    ImePrefs.store?.putSync(key, value);
    ImePrefs.flush();
  }

  public static setString(key: string, value: string): void {
    ImePrefs.store?.putSync(key, value);
    ImePrefs.flush();
  }

  public static setStringArray(key: string, value: string[]): void {
    ImePrefs.setString(key, JSON.stringify(value));
  }

  private static flush(): void {
    try {
      ImePrefs.store?.flush();
    } catch (err) {
      // 写盘失败不影响本次会话
    }
    // 每次写盘都广播（防抖在钩子实现里）：另一端进程收到后重读配置
    if (ImePrefs.onSettingsPersisted !== undefined) {
      ImePrefs.onSettingsPersisted();
    }
  }

  // ---------- 类型化读写：AppStorage 与 preferences 同步走 ----------

  /** 键盘开关（ImeState 的布尔键）改了：写盘 + 写 AppStorage，返回新值 */
  public static toggleFlag(key: string): boolean {
    const next = !(AppStorage.get<boolean>(key) ?? false);
    AppStorage.setOrCreate(key, next);
    const stored = ImePrefs.storedKey(key);
    if (stored !== '') {
      ImePrefs.setBool(stored, next);
    }
    return next;
  }

  /** ImeState 的键 → preferences 的键；空串是不落盘的临时状态 */
  private static storedKey(key: string): string {
    if (key === ImeState.TRAD) {
      return 'trad';
    }
    if (key === ImeState.KEY_SOUND) {
      return 'keyVibrate';
    }
    if (key === ImeState.KEY_CLICK_SOUND) {
      return 'keySound';
    }
    if (key === ImeState.KEY_POPUP) {
      return 'keyPopup';
    }
    if (key === ImeState.FULL_FIT) {
      return 'fullFit';
    }
    if (key === ImeState.KEEP_CHINESE) {
      return 'keepChinese';
    }
    if (key === ImeState.LEFT_HAND) {
      return 'leftHand';
    }
    return '';
  }

  /** 直接把某个 AppStorage 布尔键设成指定值（设置页的开关行用，不翻转） */
  public static toggleFlagTo(key: string, on: boolean): void {
    AppStorage.setOrCreate(key, on);
    const stored = ImePrefs.storedKey(key);
    if (stored !== '') {
      ImePrefs.setBool(stored, on);
    }
  }

  /** AppStorage 布尔键（设置页读当前值） */
  public static getBoolPub(key: string, fallback: boolean): boolean {
    return AppStorage.get<boolean>(key) ?? fallback;
  }

  /** preferences 数字键的公开读写（震动档位等） */
  public static getNumberPub(key: string, fallback: number): number {
    return ImePrefs.getNumber(key, fallback);
  }

  public static setNumberPub(key: string, value: number): void {
    ImePrefs.setNumber(key, value);
  }

  public static setBoolPub(key: string, value: boolean): void {
    ImePrefs.setBool(key, value);
  }

  public static scheme(): string {
    return ImePrefs.getString('scheme', 'pinyin26');
  }

  public static setScheme(id: string): void {
    ImePrefs.setString('scheme', id);
    AppStorage.setOrCreate(ImeState.SCHEME, id);
  }

  public static shuangpinScheme(): string {
    return ImePrefs.getString('shuangpin', 'xiaohe');
  }

  public static setShuangpinScheme(scheme: string): void {
    ImePrefs.setString('shuangpin', scheme);
  }

  public static shuangpinRaw(): boolean {
    return ImePrefs.getBool('shuangpinRaw', false);
  }

  public static setShuangpinRaw(raw: boolean): void {
    ImePrefs.setBool('shuangpinRaw', raw);
  }

  public static wubiMixed(): boolean {
    return ImePrefs.getBool('wubiMixed', true);
  }

  public static setWubiMixed(mixed: boolean): void {
    ImePrefs.setBool('wubiMixed', mixed);
  }

  /** 中文基准键盘形态（'qwerty' | 'nine'）：持久化的键盘布局，键盘切换 / 九键方案都写它 */
  public static zhMode(): string {
    return ImePrefs.getString('zhMode', ImeState.MODE_QWERTY) === ImeState.MODE_NINE
      ? ImeState.MODE_NINE : ImeState.MODE_QWERTY;
  }

  public static setZhMode(mode: string): void {
    const v = mode === ImeState.MODE_NINE ? ImeState.MODE_NINE : ImeState.MODE_QWERTY;
    ImePrefs.setString('zhMode', v);
    AppStorage.setOrCreate(ImeState.ZH_MODE, v);
  }

  /** 手写面板的田字参考格（A12 手写设置） */
  public static handwriteGrid(): boolean {
    return ImePrefs.getBool('hwGrid', true);
  }

  public static setHandwriteGrid(on: boolean): void {
    ImePrefs.setBool('hwGrid', on);
    AppStorage.setOrCreate(ImeState.HW_GRID, on);
  }

  public static keyboardScale(): number {
    return ImePrefs.getNumber('kbScale', 1);
  }

  public static setKeyboardScale(scale: number): void {
    ImePrefs.setNumber('kbScale', scale);
    AppStorage.setOrCreate(ImeState.KB_SCALE, scale);
  }

  public static tools(): string[] {
    return ImePrefs.getStringArray('tools', ImeState.DEFAULT_TOOLS);
  }

  public static setTools(tools: string[]): void {
    ImePrefs.setStringArray('tools', tools);
    AppStorage.setOrCreate<string[]>(ImeState.TOOLS, tools);
  }

  public static learningLanguage(): string {
    return ImePrefs.getString('learningLanguage', 'en');
  }

  public static setLearningLanguage(language: string): void {
    ImePrefs.setString('learningLanguage', language);
  }

  public static theme(): string {
    return ImePrefs.getString('theme', 'qingjian');
  }

  public static setTheme(theme: string): void {
    ImePrefs.setString('theme', theme);
  }

  public static candidateScale(): number {
    return ImePrefs.getNumber('candidateScale', 1);
  }

  public static setCandidateScale(scale: number): void {
    ImePrefs.setNumber('candidateScale', scale);
  }

  public static keycapScale(): number {
    return ImePrefs.getNumber('keycapScale', 1);
  }

  public static setKeycapScale(scale: number): void {
    ImePrefs.setNumber('keycapScale', scale);
  }

  public static clipboardLimit(): number {
    return ImePrefs.getNumber('clipboardLimit', 1000);
  }

  public static setClipboardLimit(limit: number): void {
    ImePrefs.setNumber('clipboardLimit', limit);
  }

  // ---------- 模糊音与 InputOptions ----------

  /** 通用字符串存取（设置页的小项，如繁体字形 tradVariant） */
  public static getStored(key: string, fallback: string): string {
    return ImePrefs.getString(key, fallback);
  }

  public static setStored(key: string, value: string): void {
    ImePrefs.setString(key, value);
  }

  /** 开着的模糊音规则名 */
  public static fuzzyRules(): string[] {
    return ImePrefs.getStringArray('fuzzy', []);
  }

  public static setFuzzyRules(rules: string[]): void {
    ImePrefs.setStringArray('fuzzy', rules);
  }

  /** 打开的随包领域词库（缺省成语） */
  public static domains(): string[] {
    return ImePrefs.getStringArray('domains', ['idioms']);
  }

  public static setDomains(domains: string[]): void {
    ImePrefs.setStringArray('domains', domains);
  }

  /** 全角标点（A3「中文标点」） */
  public static fullWidthPunctuation(): boolean {
    return ImePrefs.getBool('fullWidthPunct', true);
  }

  /** 全角标点（A3「中文标点」）：写盘的同时刷新 AppStorage，标点键键面即时换 */
  public static setFullWidthPunctuation(on: boolean): void {
    AppStorage.setOrCreate(ImeState.FULL_WIDTH, on);
    ImePrefs.setBool('fullWidthPunct', on);
  }

  /** 拼 InputOptions（字段名同 PC 配置，与安卓 options.rs 一致），交给 Session::set_options */
  public static optionsObject(): InputOptionsJson {
    const options: InputOptionsJson = {
      fuzzy: ImePrefs.fuzzyRules(),
      full_width_punctuation: ImePrefs.fullWidthPunctuation(),
      pair_punctuation: true,
      english_pair_punctuation: false,
      blocked: [],
      english_in_chinese: ImePrefs.getBool('englishInChinese', true),
      chinese_first: true,
      learning_language: ImePrefs.learningLanguage(),
      traditional_variant: ImePrefs.getString('tradVariant', 'taiwan'),
      learning: ImePrefs.getBool('learning', true),
      hold_selections: ImePrefs.getBool('holdSelections', true),
      spelling_correction: ImePrefs.getBool('spellingCorrection', true),
      follow_ups: ImePrefs.getBool('followUps', true),
      domains: ImePrefs.domains(),
      emoji: 3,
      kaomoji: 1,
      symbols: 1
    };
    return options;
  }

  /** InputOptions 里的单个布尔开关改了（A3 输入页） */
  public static setOptionFlag(storedKey: string, on: boolean): void {
    ImePrefs.setBool(storedKey, on);
  }

  public static optionFlag(storedKey: string, fallback: boolean): boolean {
    return ImePrefs.getBool(storedKey, fallback);
  }

  // ---------- 云端与语音（密钥在 Asset Store Kit，这里只放非密钥部分） ----------

  /** 云端配置的明面部分（base_url / model / 云联想开关 / 释义兜底开关） */
  public static cloudBaseUrl(): string {
    return ImePrefs.getString('cloudBaseUrl', '');
  }

  public static cloudModel(): string {
    return ImePrefs.getString('cloudModel', '');
  }

  public static cloudPredict(): boolean {
    return ImePrefs.getBool('cloudPredict', false);
  }

  public static glossFill(): boolean {
    return ImePrefs.getBool('glossFill', false);
  }

  public static setCloudConfig(baseUrl: string, model: string, predict: boolean,
    glossFill: boolean): void {
    ImePrefs.setString('cloudBaseUrl', baseUrl);
    ImePrefs.setString('cloudModel', model);
    ImePrefs.setBool('cloudPredict', predict);
    ImePrefs.setBool('glossFill', glossFill);
  }

  /** 语音配置的明面部分（provider / resource_id） */
  public static voiceProvider(): string {
    return ImePrefs.getString('voiceProvider', '');
  }

  public static voiceResourceId(): string {
    return ImePrefs.getString('voiceResourceId', '');
  }

  public static setVoiceConfig(provider: string, resourceId: string): void {
    ImePrefs.setString('voiceProvider', provider);
    ImePrefs.setString('voiceResourceId', resourceId);
  }

  /** Wi-Fi 下才用云端 */
  public static cloudWifiOnly(): boolean {
    return ImePrefs.getBool('cloudWifiOnly', false);
  }

  public static setCloudWifiOnly(on: boolean): void {
    ImePrefs.setBool('cloudWifiOnly', on);
  }
}
