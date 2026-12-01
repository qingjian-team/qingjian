/**
 * 组字引擎：Rust NAPI 出口的封装（引擎本体在 `libqingjian_ohos.so`，装配与输入会话在 qingjian-shell）。
 * 按 docs/design/harmony-ui.md「与 Rust 帧的对接」：每个动作调 Native 的对应出口，
 * 拿回 Frame JSON 交给 ImeSession 翻译成 InputClient 调用与界面状态。
 * 引擎没装配好（handle 为 0，数据解包或装配失败）时出口返回 null，壳让字母原样上屏。
 */
import { Native, NativeFrame, NativePalette } from './Native';

export class ImeEngine {
  /** 输入会话句柄；0 是没装好，字母原样上屏 */
  public static handle: number = 0;
  /** 随包数据目录与学习数据目录（store 出口按目录读，不要句柄），start 时记下 */
  public static dataDir: string = '';
  public static userDir: string = '';
  /** 「青简翻译」浮动条的独立句柄（用到才建，0 是没建） */
  public static translationHandle: number = 0;

  /** 引擎是否已装配（onCreate 里建好） */
  public static ready(): boolean {
    return ImeEngine.handle !== 0;
  }

  /** 建会话：随包数据目录 + 学习数据目录（InputMethodService.onCreate 调一次） */
  public static start(dataDir: string, userDir: string): void {
    ImeEngine.dataDir = dataDir;
    ImeEngine.userDir = userDir;
    ImeEngine.handle = Native.create(dataDir, userDir);
  }

  /** 主应用进程里没有引擎，但 store 出口按目录读：把共享沙箱的目录记进来（EntryAbility 调） */
  public static setDirs(dataDir: string, userDir: string): void {
    ImeEngine.dataDir = dataDir;
    ImeEngine.userDir = userDir;
  }

  /** 销毁会话并落盘学习数据（onDestroy） */
  public static stop(): void {
    Native.destroy(ImeEngine.handle);
    ImeEngine.handle = 0;
  }

  /** 输入框换了或键盘收起：丢组句、断上文、学习数据落盘 */
  public static reset(): NativeFrame | null {
    return Native.reset(ImeEngine.handle);
  }

  /** 敲一个字符（字母 / 数字 / 分词点 `'`），返回操作后的一帧 */
  public static push(ch: string): NativeFrame | null {
    return Native.push(ImeEngine.handle, ch);
  }

  /** 退格；repeat 是长按连删的重发 */
  public static backspace(repeat: boolean): NativeFrame | null {
    return Native.backspace(ImeEngine.handle, repeat);
  }

  /** 选中上一帧的第 index 个候选 */
  public static select(index: number): NativeFrame | null {
    return Native.select(ImeEngine.handle, index);
  }

  /** 上屏第 index 个候选的第 sense 条译文（长按气泡） */
  public static selectTranslation(index: number, sense: number): NativeFrame | null {
    return Native.selectTranslation(ImeEngine.handle, index, sense);
  }

  /** 长按气泡的「删除」：删第 index 个候选（用户词、学习记录） */
  public static forget(index: number): NativeFrame | null {
    return Native.forget(ImeEngine.handle, index);
  }

  /** 展开面板的「全部 / 单字」切换单字模式 */
  public static toggleSingleChars(): NativeFrame | null {
    return Native.toggleSingleChars(ImeEngine.handle);
  }

  /** 点拼音行把光标挪到第 index 个字之后 */
  public static moveCaret(index: number): NativeFrame | null {
    return Native.moveCaret(ImeEngine.handle, index);
  }

  /** 空格：有候选选首选，没有原样上屏 */
  public static space(): NativeFrame | null {
    return Native.space(ImeEngine.handle);
  }

  /** 回车：敲的字母原样上屏 */
  public static enter(): NativeFrame | null {
    return Native.commitRaw(ImeEngine.handle);
  }

  // ---------- 手写识别（K21，模型 ochwpro） ----------

  /** 手写识别模型装好没有 */
  public static handwriteAvailable(): boolean {
    return Native.handwriteAvailable(ImeEngine.handle);
  }

  /** 加载手写识别模型（dataDir 下的 handwriting/），成功返回 true；同步，进面板调一次 */
  public static handwriteLoad(): boolean {
    return Native.handwriteLoad(ImeEngine.handle, `${ImeEngine.dataDir}/handwriting`);
  }

  /** 累计笔迹交识别（[[[x, y], …], …]，书写区像素坐标），返回带候选的一帧 */
  public static handwriteRecognize(strokes: number[][][]): NativeFrame | null {
    return Native.handwriteRecognize(ImeEngine.handle, strokes);
  }

  /** 收掉手写候选（重输、回键盘） */
  public static handwriteClear(): NativeFrame | null {
    return Native.handwriteClear(ImeEngine.handle);
  }

  /** 删除键上划清掉了光标前的 text（壳已经删了）：候选条放一个「撤销」 */
  public static cleared(text: string): NativeFrame | null {
    return Native.cleared(ImeEngine.handle, text);
  }

  /** 清空组句（重输键） */
  public static escape(): NativeFrame | null {
    return Native.clear(ImeEngine.handle);
  }

  /** 九宫格方案开关（进 / 出九宫格键盘时交一次） */
  public static setNineKey(on: boolean): NativeFrame | null {
    return Native.setNineKey(ImeEngine.handle, on);
  }

  /** 繁体输出开关（功能面板「繁体」） */
  public static setTraditional(on: boolean): NativeFrame | null {
    return Native.setTraditional(ImeEngine.handle, on);
  }

  /** 候选条换主题与字号档（键盘建起和设置改了时交） */
  public static setAppearance(theme: string, textScale: number): void {
    Native.setAppearance(ImeEngine.handle, theme, textScale);
  }

  /** 候选条上放着电话邮箱、撤销这类补全：删除、重输先只收起它们 */
  public static hasOffer(): boolean {
    return Native.hasOffer(ImeEngine.handle);
  }

  /** 候选条上放着上屏后的联想词：退格删词并收起候选条 */
  public static hasFollowUps(): boolean {
    return Native.hasFollowUps(ImeEngine.handle);
  }

  // ---------- M3：方案、选项、手势 ----------

  /** 键盘选项整份交进来（InputOptions，字段名同 PC 配置） */
  public static setOptions(options: object): NativeFrame | null {
    return Native.setOptions(ImeEngine.handle, options);
  }

  /** 长按候选把一个别选法的词钉到首选位 */
  public static pin(alternative: string): NativeFrame | null {
    return Native.pin(ImeEngine.handle, alternative);
  }

  /** 光标前的字像算式 / 码点的结尾：交进去问补全 */
  public static complete(beforeCursor: string): NativeFrame | null {
    return Native.complete(ImeEngine.handle, beforeCursor);
  }

  public static setEnglishMode(on: boolean): NativeFrame | null {
    return Native.setEnglishMode(ImeEngine.handle, on);
  }

  public static setZhuyin(on: boolean): NativeFrame | null {
    return Native.setZhuyin(ImeEngine.handle, on);
  }

  /** 双拼方案（Core 方案名，空串为全拼）与 preedit 写法 */
  public static setShuangpin(scheme: string, rawPreedit: boolean): NativeFrame | null {
    return Native.setShuangpin(ImeEngine.handle, scheme, rawPreedit);
  }

  public static setWubi(on: boolean, mixed: boolean): NativeFrame | null {
    return Native.setWubi(ImeEngine.handle, on, mixed);
  }

  public static setJapanese(on: boolean): NativeFrame | null {
    return Native.setJapanese(ImeEngine.handle, on);
  }

  /** 中文标点键：返回要上屏的文字 */
  public static punctuate(codepoint: number): string | null {
    return Native.punctuate(ImeEngine.handle, codepoint);
  }

  /** 成对符号：照常上屏时返回 null */
  public static pairPunctuation(text: string, english: boolean): string | null {
    return Native.pairPunctuation(ImeEngine.handle, text, english);
  }

  /** 没在组句时的退格：刚补完一对时回这一对 */
  public static pairBackspace(): string | null {
    return Native.pairBackspace(ImeEngine.handle);
  }

  /** 私密输入开关 */
  public static setPrivate(privateInput: boolean): void {
    Native.setPrivate(ImeEngine.handle, privateInput);
  }

  /** 滑行输入：input 是 {points: [{x,y}], keys: [{letter,x,y,width,height}]} */
  public static swipe(input: object): NativeFrame | null {
    return Native.swipe(ImeEngine.handle, input);
  }

  /** 只解码不进组句（字母直接上屏的英文键盘） */
  public static decodeSwipe(input: object): string {
    return Native.decodeSwipe(ImeEngine.handle, input);
  }

  /** 通讯录整份交进来（Contact 数组），返回收进来的名字数 */
  public static setContacts(contacts: object, details: boolean): number {
    return Native.setContacts(ImeEngine.handle, contacts, details);
  }

  /** 算式里按了这个键：回要交给 push 的字符码点，不是算式字符回 0 */
  public static expressionChar(codepoint: number): number {
    return Native.expressionChar(codepoint);
  }

  /** 这个字符可能是一道算式的结尾 */
  public static mayEndCalculation(codepoint: number): boolean {
    return Native.mayEndCalculation(codepoint);
  }

  // ---------- M4：面板、剪贴板、常用语（store 出口按目录读，不要句柄） ----------

  public static panelCatalog(): object | null {
    return Native.panelCatalog();
  }

  public static panelCommon(group: string): string[] {
    return Native.panelCommon(ImeEngine.userDir, group);
  }

  public static recordPanelUse(item: string): void {
    Native.recordPanelUse(ImeEngine.userDir, item);
  }

  /** 剪贴板历史操作（ClipboardRequest：list/add/remove/edit/clear），回操作后的整份列表 */
  public static clipboard(request: object, max: number): object | null {
    return Native.clipboard(ImeEngine.userDir, request, max);
  }

  /** 常用语操作（PhraseRequest：list/add/update/remove/top），回操作后的整页 */
  public static phrases(request: object): object | null {
    return Native.phrases(ImeEngine.userDir, request);
  }

  public static phraseRules(): object | null {
    return Native.phraseRules();
  }

  public static textPieces(text: string): string[] {
    return Native.textPieces(ImeEngine.handle, text);
  }

  public static reloadPhrases(): void {
    Native.reloadPhrases(ImeEngine.handle, ImeEngine.userDir);
  }

  public static codeView(text: string): object | null {
    return Native.codeView(text);
  }

  // ---------- M5：store（设置应用页面数据，按目录读） ----------

  public static usageStats(): object | null {
    return Native.usageStats(ImeEngine.userDir);
  }

  public static statsDetail(language: string): object | null {
    return Native.statsDetail(ImeEngine.dataDir, ImeEngine.userDir, language);
  }

  public static vocabulary(request: object): object | null {
    return Native.vocabulary(ImeEngine.dataDir, ImeEngine.userDir, request);
  }

  /** 词库页（含导入 / 删除），dataDir / userDir 由调用方给（主应用导入用自己的目录） */
  public static dictionariesAt(dataDir: string, userDir: string, request: object): object | null {
    return Native.dictionaries(dataDir, userDir, request);
  }

  public static learningFiles(): object | null {
    return Native.learningFiles(ImeEngine.userDir);
  }

  /** 清空学习数据（A9 数据页）：先落盘，删完重装引擎，返回删掉的文件数；-1 是失败 */
  public static rebuildAfterClear(): number {
    if (!Native.available()) {
      return -1;
    }
    if (ImeEngine.handle !== 0) {
      Native.reset(ImeEngine.handle);
    }
    const removed = Native.clearLearning(ImeEngine.userDir, true, true);
    if (removed < 0) {
      return -1;
    }
    if (ImeEngine.handle !== 0) {
      Native.destroy(ImeEngine.handle);
      ImeEngine.handle = 0;
    }
    ImeEngine.handle = Native.create(ImeEngine.dataDir, ImeEngine.userDir);
    return removed;
  }

  public static settingChoices(): object | null {
    return Native.settingChoices();
  }

  public static shuangpinChoices(): object | null {
    return Native.shuangpinChoices();
  }

  public static shuangpinKeycaps(scheme: string): object | null {
    return Native.shuangpinKeycaps(scheme);
  }

  /** 主题清单（外观页的主题网格） */
  public static themes(): object | null {
    return Native.themes();
  }

  /** 主题在 dark 外观下的键盘配色（外观页画主题格子用） */
  public static keyboardPaletteRaw(theme: string, dark: boolean): NativePalette | null {
    return Native.keyboardPalette(theme, dark);
  }

  // ---------- M6：云端与语音 ----------

  public static setCloud(settings: object | null): boolean {
    return Native.setCloud(ImeEngine.handle, settings);
  }

  public static setGlossFill(settings: object | null): boolean {
    return Native.setGlossFill(ImeEngine.handle, settings);
  }

  public static translate(text: string): boolean {
    return Native.translate(ImeEngine.translateTarget(), text);
  }

  public static pollTranslation(): string | null {
    return Native.pollTranslation(ImeEngine.translateTarget());
  }

  public static cancelTranslation(): void {
    Native.cancelTranslation(ImeEngine.translateTarget());
  }

  /** 翻译请求发到独立的轻量句柄（开着时），否则走主会话 */
  private static translateTarget(): number {
    return ImeEngine.translationHandle !== 0 ? ImeEngine.translationHandle : ImeEngine.handle;
  }

  public static setMetered(metered: boolean): void {
    Native.setMetered(ImeEngine.handle, metered);
  }

  public static setSurrounding(before: string, after: string): void {
    Native.setSurrounding(ImeEngine.handle, before, after);
  }

  public static pollPrediction(): NativeFrame | null {
    return Native.pollPrediction(ImeEngine.handle);
  }

  /** 浮动「青简翻译」条：要用了才建句柄，用完 destroyTranslation */
  public static ensureTranslation(language: string): boolean {
    if (ImeEngine.translationHandle === 0) {
      ImeEngine.translationHandle =
        Native.createTranslation(ImeEngine.dataDir, ImeEngine.userDir, language);
    }
    return ImeEngine.translationHandle !== 0;
  }

  public static destroyTranslation(): void {
    if (ImeEngine.translationHandle !== 0) {
      Native.destroy(ImeEngine.translationHandle);
      ImeEngine.translationHandle = 0;
    }
  }

  public static commitVoice(text: string): NativeFrame | null {
    return Native.commitVoice(ImeEngine.handle, text);
  }

  public static voiceAvailable(): boolean {
    return Native.voiceAvailable(ImeEngine.handle);
  }

  public static voiceStart(sampleRate: number): void {
    Native.voiceStart(ImeEngine.handle, sampleRate);
  }

  public static voiceFeed(samples: ArrayBuffer): void {
    Native.voiceFeed(ImeEngine.handle, samples);
  }

  public static voiceFinish(): void {
    Native.voiceFinish(ImeEngine.handle);
  }

  public static voiceCancel(): void {
    Native.voiceCancel(ImeEngine.handle);
  }

  public static pollVoice(): object | null {
    return Native.pollVoice(ImeEngine.handle);
  }

  public static setVoice(settings: object | null): void {
    Native.setVoice(ImeEngine.handle, settings);
  }
}
