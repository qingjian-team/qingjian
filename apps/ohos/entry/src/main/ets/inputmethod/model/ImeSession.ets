/**
 * 按键动作统一入口：所有子组件的按键都调到这里，再由它调 ImeEngine（Rust NAPI）出 Frame、
 * 把 Frame 翻成 InputClient 调用（commit → insertText、replace → 先删后插）并写 AppStorage。
 * UI 组件不直接碰框架接口。引擎没装好时字母原样上屏。
 */
import { inputMethod } from '@kit.IMEKit';
import { pasteboard } from '@kit.BasicServicesKit';
import { connection } from '@kit.NetworkKit';
import { ImeState } from './ImeState';
import { ImeEngine } from './ImeEngine';
import { ImePrefs } from './ImePrefs';
import { NativeFrame } from './Native';
import { PanelController } from './PanelController';
import { Palette } from './Palette';
import { ClipboardStore, PhraseStore } from './PanelStores';
import { CloudCfg, VoiceCfg } from './SettingsJson';
import { SecretStore } from './SecretStore';
import { ShuangpinKeys } from './ShuangpinKeys';
import { StripRenderer } from './StripRenderer';

export class ImeSession {
  /** 九宫格方案在引擎里的开关：跟当前键盘形态走，换形态时同步一次 */
  private static nineSynced: boolean = false;

  /** 注册会话复位；在 InputMethodService.onCreate 里调用 */
  public static init(): void {
    ImeState.init();
    Palette.refresh();
    PanelController.resetHook = (): void => {
      ImeState.resetSession();
      ImeEngine.reset();
      StripRenderer.clear();
    };
    PanelController.startHook = (): void => {
      ImeSession.syncEngine();
    };
  }

  /** 引擎装好（或换输入框）后同步一次方案与外观 */
  public static syncEngine(): void {
    if (!ImeEngine.ready()) {
      return;
    }
    ImeSession.applyOptions();
    ImeSession.applyScheme(ImePrefs.scheme());
    ImeSession.syncNineKey();
    // 中英状态与引擎对齐（进程重启后 AppStorage 回中文缺省，引擎也是中文）
    ImeSession.applyFrame(ImeEngine.setEnglishMode(!(AppStorage.get<boolean>(ImeState.CHINESE) ?? true)));
    ShuangpinKeys.refresh();
    // 剪贴板历史与常用语从盘里读进来（面板打开时也会再刷）
    ClipboardStore.reload();
    PhraseStore.reload();
    // 云端与语音（异步：密钥经 Asset Store Kit 读）
    ImeSession.applyCloudVoice();
    StripRenderer.setAppearance(ImePrefs.theme(), ImePrefs.candidateScale());
    StripRenderer.update();
  }

  /** 外观页改主题 / 候选字号后立刻同步键盘配色与候选条，不等下一次输入 */
  public static applyAppearance(): void {
    Palette.refresh();
    // 字号档即时生效：候选条与工具栏的高度跟它走（键盘按新顶区高度重排）
    AppStorage.setOrCreate(ImeState.CANDIDATE_SCALE, ImePrefs.candidateScale());
    if (ImeEngine.ready()) {
      StripRenderer.setAppearance(ImePrefs.theme(), ImePrefs.candidateScale());
      StripRenderer.update();
    }
  }

  /** InputOptions 全量交进引擎（M3）：模糊音、纠错、学习、繁体字形、学习语言等 */
  public static applyOptions(): void {
    if (!ImeEngine.ready()) {
      return;
    }
    ImeSession.applyFrame(ImeEngine.setOptions(ImePrefs.optionsObject()));
  }

  // ---------- M6：云端与语音 ----------

  /**
   * 云联想 / 释义兜底 / 语音识别按设置接进引擎（设置页存好、inputStart 各一次）。
   * 密钥从 Asset Store Kit 读（明文只在这一瞬间的 JSON 里）；没配密钥就是 null（引擎断开，静默降级）。
   */
  public static async applyCloudVoice(): Promise<void> {
    if (!ImeEngine.ready()) {
      return;
    }
    const baseUrl = ImePrefs.cloudBaseUrl();
    const model = ImePrefs.cloudModel();
    const apiKey = await SecretStore.get(SecretStore.CLOUD_KEY);
    // 「只在 Wi-Fi 下用」：当前网络是计费网络时按未配置处理（静默降级）
    let netOk = true;
    if (ImePrefs.cloudWifiOnly()) {
      netOk = await ImeSession.onUnmetered();
    }
    let cloud: CloudCfg | null = null;
    if (baseUrl.length > 0 && model.length > 0 && apiKey !== null && apiKey.length > 0 && netOk) {
      cloud = {
        base_url: baseUrl,
        model: model,
        api_key: apiKey,
        predict: ImePrefs.cloudPredict()
      };
    }
    ImeEngine.setCloud(cloud);
    // 释义兜底是独立开关（手机上不随云联想开）
    ImeEngine.setGlossFill(cloud !== null && ImePrefs.glossFill() ? cloud : null);

    const voiceKey = await SecretStore.get(SecretStore.VOICE_KEY);
    const provider = ImePrefs.voiceProvider();
    let voice: VoiceCfg | null = null;
    if (provider === 'volcengine' && voiceKey !== null && voiceKey.length > 0) {
      voice = {
        provider: provider,
        api_key: voiceKey,
        resource_id: ImePrefs.voiceResourceId()
      };
    }
    ImeEngine.setVoice(voice);
  }

  /** 云联想结果轮询（停键后的防抖由引擎负责；有新帧就翻给界面） */
  public static pollPrediction(): void {
    const frame = ImeEngine.pollPrediction();
    if (frame !== null) {
      ImeSession.applyFrame(frame);
    }
  }

  /** 快捷翻译：发一句（译文经 pollTranslation 轮询取，面板自己驱动） */
  public static requestTranslation(text: string): boolean {
    return ImeEngine.translate(text);
  }

  public static pollTranslation(): string | null {
    return ImeEngine.pollTranslation();
  }

  public static cancelTranslation(): void {
    ImeEngine.cancelTranslation();
  }

  /** 浮动编辑条开着时关输入统计（快捷翻译 / 常用语编辑） */
  public static setMetered(metered: boolean): void {
    ImeEngine.setMetered(metered);
  }

  /** 当前网络是不是不计量（Wi-Fi）；取不到按 true（网络判断失败时不拦云端） */
  private static async onUnmetered(): Promise<boolean> {
    try {
      const netHandle = await connection.getDefaultNet();
      const capabilities = await connection.getNetCapabilities(netHandle);
      const caps: number[] = capabilities.networkCap ?? [];
      return caps.indexOf(connection.NetCap.NET_CAPABILITY_NOT_METERED) >= 0;
    } catch (err) {
      return true;
    }
  }

  /** 输入方案进引擎：pinyin26 全关；双拼 / 五笔 / 注音 / 日语各开各的（M3） */
  public static applyScheme(id: string): void {
    if (!ImeEngine.ready()) {
      return;
    }
    // 先把别的方案都关掉，再开当前方案（引擎侧互斥）
    ImeSession.applyFrame(ImeEngine.setShuangpin('', false));
    ImeSession.applyFrame(ImeEngine.setWubi(false, false));
    ImeSession.applyFrame(ImeEngine.setZhuyin(false));
    ImeSession.applyFrame(ImeEngine.setJapanese(false));
    if (id === 'shuangpin') {
      ImeSession.applyFrame(
        ImeEngine.setShuangpin(ImePrefs.shuangpinScheme(), ImePrefs.shuangpinRaw()));
    } else if (id === 'wubi86') {
      ImeSession.applyFrame(ImeEngine.setWubi(true, ImePrefs.wubiMixed()));
    } else if (id === 'zhuyin') {
      ImeSession.applyFrame(ImeEngine.setZhuyin(true));
    } else if (id === 'japanese') {
      ImeSession.applyFrame(ImeEngine.setJapanese(true));
    }
    // pinyin9 / pinyin26 / english26 不需要额外开关，九宫格由 syncNineKey 按键盘形态交
  }

  /** 键盘形态（九宫格）同步进引擎 */
  private static syncNineKey(): void {
    const nine = ImeState.mode() === ImeState.MODE_NINE;
    if (ImeSession.nineSynced === nine) {
      return;
    }
    ImeSession.nineSynced = nine;
    ImeSession.applyFrame(ImeEngine.setNineKey(nine));
  }

  /** 清空组字与候选（重输键）；候选条上放着「撤销」等补全时先只收起它们 */
  public static reinput(): void {
    ImeSession.exitNotice();
    ImeSession.applyFrame(ImeEngine.escape());
  }

  /** 提示条（语音/翻译未配置）只是提示，一旦真的开始敲键盘就退回原键盘形态 */
  private static exitNotice(): void {
    const cur = ImeState.mode();
    if (cur === ImeState.MODE_VOICE_NOTICE || cur === ImeState.MODE_TRANSLATE_NOTICE) {
      ImeSession.backToPrevMode();
    }
  }

  /** 26 键字母 */
  public static inputChar(ch: string): void {
    ImeSession.exitNotice();
    const chinese = AppStorage.get<boolean>(ImeState.CHINESE) ?? true;
    if (!chinese) {
      const shift = AppStorage.get<boolean>(ImeState.SHIFT) ?? false;
      const c = shift ? ch.toUpperCase() : ch.toLowerCase();
      if (shift) {
        // 一次性大写：上屏一个字母后自动回落
        AppStorage.setOrCreate(ImeState.SHIFT, false);
      }
      ImeSession.commit(c);
      return;
    }
    const frame = ImeEngine.push(ch.toLowerCase());
    if (frame === null) {
      // 引擎没装好：字母原样上屏
      ImeSession.commit(ch.toLowerCase());
      return;
    }
    ImeSession.applyFrame(frame);
  }

  /** 九宫格数字键 */
  public static inputT9(digit: string): void {
    ImeSession.exitNotice();
    const chinese = AppStorage.get<boolean>(ImeState.CHINESE) ?? true;
    if (!chinese) {
      // 英文态九宫格直接上屏数字
      ImeSession.commit(digit);
      return;
    }
    const frame = ImeEngine.push(digit);
    if (frame === null) {
      ImeSession.commit(digit);
      return;
    }
    ImeSession.applyFrame(frame);
  }

  /**
   * 长按气泡里选的字符上屏（同安卓 Composer.onKeyChoice）：
   * 小写字母当普通敲键；其余（数字、大写、符号）先把组字首选顶上屏，再按标点口径上屏。
   */
  public static inputChoice(text: string): void {
    ImeSession.exitNotice();
    if (text.length === 1 && text >= 'a' && text <= 'z') {
      ImeSession.inputChar(text);
      return;
    }
    if (ImeState.hasComposition()) {
      ImeSession.applyFrame(ImeEngine.select(0));
    }
    ImeSession.commit(ImeSession.mapPunct(text));
  }

  /** 分词键：组字中插入分词点，未组字无操作 */
  public static split(): void {
    ImeSession.exitNotice();
    if (!ImeState.hasComposition()) {
      return;
    }
    ImeSession.applyFrame(ImeEngine.push("'"));
  }

  /** 标点键：组字中先上屏首选再上标点 */
  public static inputPunct(raw: string): void {
    ImeSession.exitNotice();
    if (ImeState.hasComposition()) {
      ImeSession.applyFrame(ImeEngine.select(0));
    }
    ImeSession.commit(ImeSession.mapPunct(raw));
  }

  /** 中英文标点映射：中文态输出全角 */
  public static mapPunct(raw: string): string {
    const chinese = AppStorage.get<boolean>(ImeState.CHINESE) ?? true;
    if (!chinese) {
      return raw === '。' ? '.' : raw;
    }
    if (raw === ',') {
      return '，';
    }
    if (raw === '?') {
      return '？';
    }
    if (raw === '!') {
      return '！';
    }
    return raw;
  }

  /** 退格：组字中缩码，否则删输入框字符；候选条上的补全先只收起 */
  public static backspace(repeat: boolean = false): void {
    ImeSession.exitNotice();
    if (!ImeState.hasComposition() && ImeEngine.hasOffer()) {
      ImeSession.applyFrame(ImeEngine.escape());
      return;
    }
    if (ImeState.hasComposition()) {
      ImeSession.applyFrame(ImeEngine.backspace(repeat));
      return;
    }
    PanelController.deleteForward(1);
  }

  /** 空格：组字中上首选，否则上空格 */
  public static space(): void {
    ImeSession.exitNotice();
    if (ImeState.hasComposition()) {
      ImeSession.applyFrame(ImeEngine.space());
      return;
    }
    ImeSession.commit(' ');
  }

  /** 回车：组字中敲的字母原样上屏，否则按输入框的回车类型发送 */
  public static enter(): void {
    ImeSession.exitNotice();
    if (ImeState.hasComposition()) {
      ImeSession.applyFrame(ImeEngine.enter());
      return;
    }
    PanelController.sendEnter();
  }

  /** 点选候选（index 从 0 起，0 是首选）；拼音没吃完就接着组句 */
  public static selectCandidate(index: number): void {
    ImeSession.applyFrame(ImeEngine.select(index));
  }

  /** 长按气泡里选了译文：上屏第 index 个候选的第 sense 条译文 */
  public static selectTranslation(index: number, sense: number): void {
    ImeSession.applyFrame(ImeEngine.selectTranslation(index, sense));
  }

  /** 长按气泡里选了「删除」：删候选（用户词、学习记录），结果在帧的 notice 里 */
  public static forgetCandidate(index: number): void {
    ImeSession.applyFrame(ImeEngine.forget(index));
  }

  /** 点拼音行把光标挪到第 index 个字之后 */
  public static moveCaret(index: number): void {
    ImeSession.applyFrame(ImeEngine.moveCaret(index));
  }

  /** 展开面板的「全部 / 单字」切换单字模式 */
  public static toggleSingleChars(): void {
    ImeSession.applyFrame(ImeEngine.toggleSingleChars());
  }

  /** 直接上屏（符号 / 表情 / 剪贴板 / 常用语）；未锁定时上屏一个就回键盘 */
  public static commitRaw(text: string): void {
    ImeSession.commit(text);
    const mode = ImeState.mode();
    const panelMode = mode === ImeState.MODE_SYMBOL || mode === ImeState.MODE_EMOJI;
    if (!ImeState.hasComposition() && panelMode
      && !(AppStorage.get<boolean>(ImeState.SYMBOL_LOCK) ?? false)) {
      ImeSession.backToPrevMode();
    }
  }

  /** 上屏并留在面板里（表情面板按原型：上屏后留在面板） */
  public static commitKeep(text: string): void {
    ImeSession.commit(text);
  }

  /** 大写键：英文态切换大小写 */
  public static toggleShift(): void {
    ImeSession.exitNotice();
    const cur = AppStorage.get<boolean>(ImeState.SHIFT) ?? false;
    AppStorage.setOrCreate(ImeState.SHIFT, !cur);
  }

  /** 中 / 英切换：英文统一 26 键，切回中文时回到原来的中文形态（九宫格方案回九宫格） */
  public static toggleChinese(): void {
    const cur = AppStorage.get<boolean>(ImeState.CHINESE) ?? true;
    const next = !cur;
    const mode = ImeState.mode();
    AppStorage.setOrCreate(ImeState.CHINESE, next);
    // 组句中的字母先原样上屏再切（引擎的 reset 只丢组句，落盘交 destroy / inputStop）
    if (ImeState.hasComposition()) {
      ImeSession.applyFrame(ImeEngine.enter());
    }
    ImeState.setCode('');
    if (!next) {
      // 记下当前中文键盘形态；数字键盘、面板等临时形态不当成中文形态
      if (mode === ImeState.MODE_NINE || mode === ImeState.MODE_QWERTY) {
        AppStorage.setOrCreate(ImeState.ZH_MODE, mode);
      }
      AppStorage.setOrCreate(ImeState.MODE, ImeState.MODE_QWERTY);
      AppStorage.setOrCreate(ImeState.PREV_MODE, ImeState.MODE_QWERTY);
      AppStorage.setOrCreate(ImeState.SHIFT, false);
    } else {
      let back = AppStorage.get<string>(ImeState.ZH_MODE) ?? ImeState.MODE_QWERTY;
      if (back !== ImeState.MODE_NINE && back !== ImeState.MODE_QWERTY) {
        back = ImeState.MODE_QWERTY;
      }
      AppStorage.setOrCreate(ImeState.MODE, back);
      AppStorage.setOrCreate(ImeState.PREV_MODE, back);
    }
    inputMethod.switchCurrentInputMethodSubtype({
      id: next ? 'chinesePinyin' : 'english',
      name: $r('app.media.foreground').bundleName,
      locale: next ? 'zh-CN' : 'en-US',
      language: next ? 'chinese' : 'english',
    }).catch((): void => {
    });
  }

  /** 切换键盘形态（26 键 ↔ 九宫格 ↔ 面板）；面板类形态记下来源便于返回 */
  public static setMode(mode: string): void {
    const cur = ImeState.mode();
    if (cur === mode) {
      return;
    }
    const curIsBase = cur === ImeState.MODE_QWERTY || cur === ImeState.MODE_NINE;
    // 面板的返回目标：基础键盘，或数字九宫格（从它进的列表返回不跳过它）；
    // 26 键符号键盘不作为返回目标——从它进列表时保持 PREV 为其基础键盘
    if (curIsBase || cur === ImeState.MODE_NUMBER) {
      AppStorage.setOrCreate(ImeState.PREV_MODE, cur);
    }
    // 进数字九宫格记住依托的基础键盘；只有基础键盘切换才覆盖 PREV，
    // 否则数字键盘自己的「返回」退不回进它之前的九宫格 / 26 键
    if (mode === ImeState.MODE_NUMBER && curIsBase) {
      AppStorage.setOrCreate(ImeState.PAD_BASE, cur);
    }
    if (mode === ImeState.MODE_QWERTY || mode === ImeState.MODE_NINE) {
      AppStorage.setOrCreate(ImeState.PREV_MODE, mode);
    }
    AppStorage.setOrCreate(ImeState.MODE, mode);
    AppStorage.setOrCreate(ImeState.CLIP_OPEN, -1);
    ImeSession.syncNineKey();
    PanelController.applyKeyboardScale();
  }

  /** 面板返回键：回进入前的键盘形态 */
  public static backToPrevMode(): void {
    let prev = AppStorage.get<string>(ImeState.PREV_MODE) ?? ImeState.MODE_QWERTY;
    // 26 键符号键盘不作为面板的返回目标（跳过回 26 键）；数字九宫格要保留
    if (prev !== ImeState.MODE_QWERTY && prev !== ImeState.MODE_NINE
      && prev !== ImeState.MODE_NUMBER) {
      prev = ImeState.MODE_QWERTY;
    }
    AppStorage.setOrCreate(ImeState.MODE, prev);
    // 退回数字九宫格后，它下一次「返回」回它依托的基础键盘，
    // 避免 PREV 还停在自己身上、再按返回出不去
    if (prev === ImeState.MODE_NUMBER) {
      AppStorage.setOrCreate(ImeState.PREV_MODE,
        AppStorage.get<string>(ImeState.PAD_BASE) ?? ImeState.MODE_QWERTY);
    }
    AppStorage.setOrCreate(ImeState.CLIP_OPEN, -1);
    ImeSession.syncNineKey();
    PanelController.applyKeyboardScale();
  }

  /** 切换键盘（26 键 ↔ 九宫格） */
  public static switchKeyboard(): void {
    const cur = ImeState.mode();
    const next = cur === ImeState.MODE_NINE ? ImeState.MODE_QWERTY : ImeState.MODE_NINE;
    AppStorage.setOrCreate(ImeState.MODE, next);
    AppStorage.setOrCreate(ImeState.PREV_MODE, next);
    // 中文态下的形态切换要记住，切回中文时回这里
    if (AppStorage.get<boolean>(ImeState.CHINESE) ?? true) {
      AppStorage.setOrCreate(ImeState.ZH_MODE, next);
    }
    ImeSession.syncNineKey();
    PanelController.applyKeyboardScale();
  }

  /** 收起键盘：回 26 键形态并通知框架；组句丢掉 */
  public static collapse(): void {
    AppStorage.setOrCreate(ImeState.MODE, ImeState.MODE_QWERTY);
    AppStorage.setOrCreate(ImeState.PREV_MODE, ImeState.MODE_QWERTY);
    ImeSession.applyFrame(ImeEngine.reset());
    ImeState.setCode('');
    PanelController.hidePanel();
  }

  /** 打开符号面板并定位分类 */
  public static openSymbol(cat: number): void {
    AppStorage.setOrCreate(ImeState.SYMBOL_CAT, cat);
    ImeSession.setMode(ImeState.MODE_SYMBOL);
  }

  /** 进 26 键符号键盘（「符」键）；里面的「更多」再进完整符号面板 */
  public static openSymbolPad(): void {
    ImeSession.setMode(ImeState.MODE_SYMBOL_PAD);
  }

  /** 进数字九宫格（「123」键）；返回键回进入前的键盘形态 */
  public static openNumberPad(): void {
    ImeSession.setMode(ImeState.MODE_NUMBER);
  }

  /** 打开表情面板（可指定 Emoji / 颜文字） */
  public static openEmoji(tab: number): void {
    AppStorage.setOrCreate(ImeState.EMOJI_TAB, tab);
    ImeSession.setMode(ImeState.MODE_EMOJI);
  }

  /** 打开剪贴板并读一次系统剪贴板（历史落盘见 ClipboardStore） */
  public static openClipboard(tab: number): void {
    AppStorage.setOrCreate(ImeState.CLIP_TAB, tab);
    ImeSession.setMode(ImeState.MODE_CLIPBOARD);
    ImeSession.syncPasteboard();
    if (tab === 0) {
      ClipboardStore.reload();
    } else {
      PhraseStore.reload();
    }
  }

  /** 打开功能面板 */
  public static openFunctions(tab: number): void {
    AppStorage.setOrCreate(ImeState.FN_TAB, tab);
    ImeSession.setMode(ImeState.MODE_FUNCTIONS);
  }

  /** 打开输入方式 */
  public static openPicker(): void {
    ImeSession.setMode(ImeState.MODE_PICKER);
  }

  /** 打开键盘面板里的设置（不依赖主应用；导入 / 通讯录只有主应用能做） */
  public static openSettings(): void {
    ImeSession.setMode(ImeState.MODE_SETTINGS);
  }

  /** 语音入口（工具栏 / 底部话筒，M6）：配好识别服务进语音面板，没配走提示条 */
  public static openVoice(): void {
    if (ImeEngine.voiceAvailable()) {
      ImeSession.setMode(ImeState.MODE_VOICE);
    } else {
      ImeSession.setMode(ImeState.MODE_VOICE_NOTICE);
    }
  }

  /** 语音识别出的一段文字上屏（VoicePanel 发送） */
  public static commitVoiceText(text: string): void {
    ImeSession.applyFrame(ImeEngine.commitVoice(text));
  }

  /** 快捷翻译入口（工具栏「翻译」，M6）：配好云端进翻译条，没配走提示条 */
  public static openTranslate(): void {
    if (ImePrefs.cloudBaseUrl().length > 0) {
      ImeSession.setMode(ImeState.MODE_TRANSLATE);
    } else {
      ImeSession.setMode(ImeState.MODE_TRANSLATE_NOTICE);
    }
  }

  /**
   * 快捷翻译条的引擎侧：轻量 Engine（只做翻译，不占输入会话的云端词槽）。
   * 返回发没发出去；译文经 translationPolling 取。
   */
  public static ensureTranslation(): boolean {
    return ImeEngine.ensureTranslation(ImePrefs.learningLanguage());
  }

  public static translateText(text: string): boolean {
    const sent = ImeSession.ensureTranslation() && ImeEngine.translate(text);
    if (!sent) {
      ImeSession.destroyTranslation();
    }
    return sent;
  }

  public static translationPolling(): string | null {
    const text = ImeEngine.pollTranslation();
    if (text !== null) {
      ImeSession.destroyTranslation();
    }
    return text;
  }

  public static destroyTranslation(): void {
    ImeEngine.destroyTranslation();
  }

  /** 打开定制工具栏 */
  public static openToolbarTune(): void {
    ImeSession.setMode(ImeState.MODE_TOOLBAR_TUNE);
  }

  /** 打开键盘高度调节 */
  public static openResize(): void {
    ImeSession.setMode(ImeState.MODE_RESIZE);
  }

  /** 打开滑动选词（对剪贴板里的一段文字） */
  public static openPieces(text: string): void {
    AppStorage.setOrCreate(ImeState.PIECE_TEXT, text);
    ImeSession.setMode(ImeState.MODE_PIECES);
  }

  /** 打开添加常用语；从剪贴板记录进来时带原文，用户确认后再存（可填输入码） */
  public static openPhraseEditor(draft: string = ''): void {
    AppStorage.setOrCreate(ImeState.PHRASE_DRAFT, draft);
    AppStorage.setOrCreate(ImeState.PHRASE_CODE, '');
    ImeSession.setMode(ImeState.MODE_PHRASE_EDIT);
  }

  /** 切换输入方案（输入方式面板 K14 与 A3 输入页）：方案持久化并同步进引擎 */
  public static selectScheme(id: string): void {
    ImePrefs.setScheme(id);
    // 英文方案切英文态，其余方案回中文态
    const english = id === 'english26';
    if ((AppStorage.get<boolean>(ImeState.CHINESE) ?? true) !== !english) {
      AppStorage.setOrCreate(ImeState.CHINESE, !english);
      if (ImeEngine.ready()) {
        ImeSession.applyFrame(ImeEngine.setEnglishMode(english));
      }
    }
    ImeSession.applyScheme(id);
    ShuangpinKeys.refresh();
    const mode = id === 'pinyin9' ? ImeState.MODE_NINE : ImeState.MODE_QWERTY;
    AppStorage.setOrCreate(ImeState.MODE, mode);
    AppStorage.setOrCreate(ImeState.PREV_MODE, mode);
    if (AppStorage.get<boolean>(ImeState.CHINESE) ?? true) {
      AppStorage.setOrCreate(ImeState.ZH_MODE, mode);
    }
    ImeSession.syncNineKey();
    PanelController.applyKeyboardScale();
  }

  /** 键盘高度缩放（0.8–1.3），并让面板跟着改高；持久化 */
  public static setKeyboardScale(scale: number): void {
    const v = Math.min(1.3, Math.max(0.8, scale));
    ImePrefs.setKeyboardScale(v);
    PanelController.applyKeyboardScale();
  }

  /** 工具开关（繁体 / 左手 / 震动 / 气泡 / 全面屏 / 保留中文）：写盘并接引擎 */
  public static toggleBool(key: string): void {
    const next = ImePrefs.toggleFlag(key);
    if (key === ImeState.TRAD) {
      ImeSession.applyFrame(ImeEngine.setTraditional(next));
    }
  }

  // ---------- 工具栏 ----------

  public static addTool(id: string): void {
    const list = (AppStorage.get<string[]>(ImeState.TOOLS) ?? []).slice();
    if (list.indexOf(id) >= 0) {
      return;
    }
    list.push(id);
    ImePrefs.setTools(list);
  }

  public static removeTool(id: string): void {
    const list = (AppStorage.get<string[]>(ImeState.TOOLS) ?? [])
      .filter((t: string): boolean => t !== id);
    ImePrefs.setTools(list);
  }

  public static resetTools(): void {
    ImePrefs.setTools(ImeState.DEFAULT_TOOLS.slice());
  }

  // ---------- 剪贴板（历史落盘见 ClipboardStore，M4 接） ----------

  /** 读系统剪贴板并并入列表（去重，最多 1000 条） */
  public static syncPasteboard(): void {
    try {
      pasteboard.getSystemPasteboard().getData().then((data: pasteboard.PasteData): void => {
        try {
          const text = data.getPrimaryText();
          if (text !== undefined && text.length > 0) {
            ImeSession.addClip(text);
          }
        } catch (err) {
          // 取不到文本就当剪贴板为空
        }
      }).catch((): void => {
      });
    } catch (err) {
      // 没有权限或设备不支持时保留本地列表
    }
  }

  /**
   * 工具栏「安全粘贴」：PasteButton 授权成功后才走到这里，读系统剪贴板入历史并上屏。
   * 空剪贴板或读取失败退回历史里最近一条（同简单输入法工具栏）。
   */
  public static safePaste(): void {
    if (!PanelController.fullAccess()) {
      ImeSession.pasteLastClip();
      return;
    }
    try {
      pasteboard.getSystemPasteboard().getData().then((data: pasteboard.PasteData): void => {
        let text = '';
        try {
          text = data.getPrimaryText() ?? '';
        } catch (err) {
          text = '';
        }
        if (text.length > 0) {
          ImeSession.addClip(text);
          ImeSession.commitRaw(text);
        } else {
          ImeSession.pasteLastClip();
        }
      }).catch((): void => {
        ImeSession.pasteLastClip();
      });
    } catch (err) {
      ImeSession.pasteLastClip();
    }
  }

  /** 剪贴板读不到时退回历史里最近一条 */
  public static pasteLastClip(): void {
    const clips = ImeState.clips();
    if (clips.length > 0 && clips[0].text.length > 0) {
      ImeSession.commitRaw(clips[0].text);
    }
  }

  /** 加入一条剪贴板记录（同文置顶；落盘在 ClipboardStore） */
  public static addClip(text: string): void {
    ClipboardStore.add(text);
  }

  public static removeClip(index: number): void {
    ClipboardStore.remove(index);
    AppStorage.setOrCreate(ImeState.CLIP_OPEN, -1);
  }

  public static clearClips(): void {
    ClipboardStore.clear();
  }

  /** 剪贴板「编辑」：把原文是 from 的那条改掉 */
  public static editClip(index: number, from: string, text: string): void {
    ClipboardStore.edit(index, from, text);
  }

  /** 整条写回系统剪贴板（复制按钮） */
  public static copyToPasteboard(text: string): void {
    try {
      const data = pasteboard.createData(pasteboard.MIMETYPE_TEXT_PLAIN, text);
      pasteboard.getSystemPasteboard().setData(data).catch((): void => {
      });
    } catch (err) {
    }
  }

  // ---------- 常用语（落盘在 PhraseStore，带输入码的短语重挂进引擎） ----------

  public static addPhrase(text: string, code: string): void {
    const body = text.trim();
    if (body.length === 0) {
      return;
    }
    PhraseStore.add(body, code.trim().toLowerCase(), PhraseStore.rules().group);
  }

  public static removePhrase(index: number): void {
    PhraseStore.remove(index);
  }

  /** 把 Core 的一帧翻译成壳的动作：先上屏（replace 是先删光标前几个字符），再写界面状态与候选条位图 */
  private static applyFrame(frame: NativeFrame | null): void {
    if (frame === null) {
      return;
    }
    if (frame.replace > 0) {
      PanelController.deleteForward(frame.replace);
    }
    if (frame.commit.length > 0) {
      PanelController.insertText(frame.commit);
    }
    ImeState.applyFrame(frame);
    StripRenderer.update();
  }

  /** 上屏并收尾：组字串、候选清空（面板与英文态直上用，不经引擎） */
  private static commit(text: string): void {
    PanelController.insertText(text);
    ImeState.setCode('');
    StripRenderer.clear();
  }
}
