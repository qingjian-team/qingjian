/**
 * Rust 内核的 ArkTS 封装：`libentry.so`（napi_init.cpp）包着 `libqingjian_ohos.so` 的 C ABI。
 * 约定同安卓：句柄只在主线程用；内核已拦 panic，失败返回 undefined，这里转成 null。
 * Frame JSON 字段与安卓共用（qingjian-shell 的 frame 模块）。
 *
 * `.so` 没装上（加载失败时 libentry.so 的模块对象是 undefined，真机踩过）：
 * 所有出口退回安全值，壳按「引擎没装好」降级，字母原样上屏，不让输入法崩。
 */
import native from 'libentry.so';

/** 帧里的一条译文（qingjian-shell frame::FrameSense） */
export interface NativeSense {
  pos?: string;
  text: string;
  reading?: string;
  fresh: boolean;
}

/** 帧里的一个候选（qingjian-shell frame::FrameCandidate） */
export interface NativeCandidate {
  text: string;
  senses: NativeSense[];
  forgettable: boolean;
  cloud: boolean;
  contact: boolean;
}

/** 一次操作之后壳要做的事（qingjian-shell frame::Frame） */
export interface NativeFrame {
  commit: string;
  replace: number;
  preedit: string;
  preedit_cursor: number;
  preedit_pinned: number[];
  notice: string;
  pinyin_choices: string[];
  candidates: NativeCandidate[];
  expression: boolean;
  /** 手写态拼音行位的文字（「手写 · N 笔」），不在手写态为空 */
  handwriting_status: string;
  single_chars: boolean;
}

/** 候选条位图上的一块可点区域（qingjian-shell strip::StripHit，位图像素坐标） */
export interface NativeStripHit {
  candidate: number;
  /** 有值时是这个候选下面的第几条译文 */
  sense?: number;
  x: number;
  y: number;
  width: number;
  height: number;
}

/** renderStrip 返回的候选条说明（qingjian-shell strip::StripMeta，位图像素坐标） */
export interface NativeStripMeta {
  width: number;
  height: number;
  /** 这一行以上是拼音行；以下的候选随横向滚动 */
  candidates_top: number;
  /** 主题底色（ARGB） */
  background: number;
  hits: NativeStripHit[];
  /** 拼音行上各字之间那道缝的 x，第 i 个是第 i 个字之前 */
  preedit_edges: number[];
  preedit_top: number;
  preedit_bottom: number;
  /** 渲染器画不出彩色 emoji 的候选下标：壳在词的位置上自己画 */
  emoji: number[];
}

/** keyboardPalette 返回的键盘配色（qingjian-shell appearance::KeyboardPalette，ARGB 整数） */
export interface NativePalette {
  dark: boolean;
  board: number;
  key: number;
  function_key: number;
  pressed: number;
  brand: number;
  on_brand: number;
  shadow: number;
  text: number;
  gloss: number;
  faint: number;
  fresh: number;
  cloud: number;
  key_radius?: number;
  radius?: number;
}

/** 内核返回 undefined（panic 或句柄失效）时给 null */
function parseFrame(json: string | undefined): NativeFrame | null {
  if (json === undefined) {
    return null;
  }
  return JSON.parse(json) as NativeFrame;
}

export class Native {
  /** `.so` 没加载上时模块对象是 undefined：各出口退回安全值，壳降级 */
  public static available(): boolean {
    return native !== undefined;
  }

  /** 内核版本号，冒烟用：`.so` 加载成功就能拿到 */
  public static version(): string {
    return native === undefined ? '' : native.version();
  }

  /** 建会话：随包数据目录 + 学习数据目录；失败返回 0（引擎没装好，字母原样上屏） */
  public static create(dataDir: string, userDir: string): number {
    return native === undefined ? 0 : native.create(dataDir, userDir);
  }

  public static destroy(handle: number): void {
    if (native !== undefined) {
      native.destroy(handle);
    }
  }

  /** 敲一个字符，返回操作后的一帧 */
  public static push(handle: number, key: string): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.push(handle, key));
  }

  public static backspace(handle: number, repeat: boolean): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.backspace(handle, repeat));
  }

  /** 选中上一帧的第 index 个候选 */
  public static select(handle: number, index: number): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.select(handle, index));
  }

  /** 上屏第 index 个候选的第 sense 条译文 */
  public static selectTranslation(handle: number, index: number, sense: number): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.selectTranslation(handle, index, sense));
  }

  /** 删掉第 index 个候选（用户词、学习记录），结果在帧的 notice 里 */
  public static forget(handle: number, index: number): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.forget(handle, index));
  }

  /** 展开面板的「全部 / 单字」切换单字模式 */
  public static toggleSingleChars(handle: number): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.toggleSingleChars(handle));
  }

  /** 点拼音行把光标挪到第 index 个字之后 */
  public static moveCaret(handle: number, index: number): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.moveCaret(handle, index));
  }

  /** 空格：有候选选首选，没有原样上屏 */
  public static space(handle: number): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.space(handle));
  }

  /** 回车：敲的字母原样上屏 */
  public static commitRaw(handle: number): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.commitRaw(handle));
  }

  /** 删除键上划清掉了光标前的 text（壳已经删了）：候选条放一个「撤销」 */
  public static cleared(handle: number, text: string): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.cleared(handle, text));
  }

  /** 清空组句（重输键） */
  public static clear(handle: number): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.clear(handle));
  }

  /** 输入框换了或键盘收起：丢组句、断上文、学习数据落盘 */
  public static reset(handle: number): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.reset(handle));
  }

  /** 九宫格方案开关 */
  public static setNineKey(handle: number, on: boolean): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.setNineKey(handle, on));
  }

  /** 繁体输出开关 */
  public static setTraditional(handle: number, on: boolean): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.setTraditional(handle, on));
  }

  /** 候选条上放着电话邮箱、撤销这类补全：删除、重输先只收起它们 */
  public static hasOffer(handle: number): boolean {
    return native !== undefined && native.hasOffer(handle);
  }

  /** 候选条上放着上屏后的联想词：退格删词并收起候选条 */
  public static hasFollowUps(handle: number): boolean {
    return native !== undefined && native.hasFollowUps(handle);
  }

  /** 候选条画笔换主题与字号档 */
  public static setAppearance(handle: number, theme: string, textScale: number): void {
    if (native !== undefined) {
      native.setAppearance(handle, theme, textScale);
    }
  }

  /** 画最新一帧候选条，返回 StripMeta JSON；失败（引擎没装好、字体没起来）返回 null */
  public static renderStrip(handle: number, highlighted: number, scale: number,
    dark: boolean, visibleWidth: number): NativeStripMeta | null {
    if (native === undefined) {
      return null;
    }
    const json = native.renderStrip(handle, highlighted, scale, dark, visibleWidth);
    if (json === undefined) {
      return null;
    }
    return JSON.parse(json) as NativeStripMeta;
  }

  /** 把上次 renderStrip 画的像素拷进 buffer（预乘 RGBA，宽 × 高 × 4 字节） */
  public static copyStrip(handle: number, buffer: ArrayBuffer): boolean {
    return native !== undefined && native.copyStrip(handle, buffer);
  }

  /** 主题在 dark 外观下的键盘配色；失败返回 null（壳用内置色） */
  public static keyboardPalette(theme: string, dark: boolean): NativePalette | null {
    if (native === undefined) {
      return null;
    }
    const json = native.keyboardPalette(theme, dark);
    if (json === undefined) {
      return null;
    }
    return JSON.parse(json) as NativePalette;
  }

  // ---------- M3：方案、选项、手势 ----------

  /** 键盘选项整份交进来（InputOptions 的 JSON）；解不开返回 null（设置保持原样） */
  public static setOptions(handle: number, options: object): NativeFrame | null {
    if (native === undefined) {
      return null;
    }
    return parseFrame(native.setOptions(handle, JSON.stringify(options)));
  }

  /** 长按候选把一个别选法的词钉到首选位 */
  public static pin(handle: number, alternative: string): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.pin(handle, alternative));
  }

  /** 光标前的字像算式 / 码点的结尾：交进去问补全 */
  public static complete(handle: number, beforeCursor: string): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.complete(handle, beforeCursor));
  }

  public static setEnglishMode(handle: number, on: boolean): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.setEnglishMode(handle, on));
  }

  public static setZhuyin(handle: number, on: boolean): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.setZhuyin(handle, on));
  }

  public static setShuangpin(handle: number, scheme: string, rawPreedit: boolean): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.setShuangpin(handle, scheme, rawPreedit));
  }

  public static setWubi(handle: number, on: boolean, mixed: boolean): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.setWubi(handle, on, mixed));
  }

  public static setJapanese(handle: number, on: boolean): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.setJapanese(handle, on));
  }

  /** 中文标点键：返回要上屏的文字；句柄无效时原样返回这个字符的码点 */
  public static punctuate(handle: number, codepoint: number): string | null {
    if (native === undefined) {
      return null;
    }
    const text = native.punctuate(handle, codepoint);
    return text === undefined ? null : text;
  }

  /** 成对符号：照常上屏时返回 null */
  public static pairPunctuation(handle: number, text: string, english: boolean): string | null {
    if (native === undefined) {
      return null;
    }
    const pair = native.pairPunctuation(handle, text, english);
    return pair === undefined ? null : pair;
  }

  /** 没在组句时的退格：刚补完一对时回这一对，否则 null */
  public static pairBackspace(handle: number): string | null {
    if (native === undefined) {
      return null;
    }
    const pair = native.pairBackspace(handle);
    return pair === undefined ? null : pair;
  }

  public static setPrivate(handle: number, privateInput: boolean): void {
    if (native !== undefined) {
      native.setPrivate(handle, privateInput);
    }
  }

  /** 滑行输入：input 是 {points, keys} 的 JSON */
  public static swipe(handle: number, input: object): NativeFrame | null {
    if (native === undefined) {
      return null;
    }
    return parseFrame(native.swipe(handle, JSON.stringify(input)));
  }

  /** 只解码不进组句；解不出是空串 */
  public static decodeSwipe(handle: number, input: object): string {
    return native === undefined ? '' : (native.decodeSwipe(handle, JSON.stringify(input)) ?? '');
  }

  /** 通讯录整份交进来，返回收进来的名字数；-1 是解不开 */
  public static setContacts(handle: number, contacts: object, details: boolean): number {
    if (native === undefined) {
      return -1;
    }
    return native.setContacts(handle, JSON.stringify(contacts), details);
  }

  /** 算式里按了这个键：回要交给 push 的字符码点，不是算式字符回 0 */
  public static expressionChar(codepoint: number): number {
    return native === undefined ? 0 : native.expressionChar(codepoint);
  }

  /** 这个字符可能是一道算式的结尾 */
  public static mayEndCalculation(codepoint: number): boolean {
    return native !== undefined && native.mayEndCalculation(codepoint);
  }

  // ---------- M4：面板、剪贴板、常用语 ----------

  /** 符号与表情目录（CatalogSection 列表的 JSON）；失败返回 null */
  public static panelCatalog(): object | null {
    return parseJson(native === undefined ? undefined : native.panelCatalog());
  }

  /** 一个 emoji 的五档肤色；不能接肤色的是空数组 */
  public static skinTones(text: string): string[] | null {
    const tones = parseJson(native === undefined ? undefined : native.skinTones(text));
    return tones === null ? null : tones as string[];
  }

  /** 「常用」该显示的条目，用过的在前 */
  public static panelCommon(userDir: string, group: string): string[] {
    const items = parseJson(native === undefined ? undefined : native.panelCommon(userDir, group));
    return items === null ? [] : items as string[];
  }

  /** 面板里点了一格，记一次使用 */
  public static recordPanelUse(userDir: string, item: string): void {
    if (native !== undefined) {
      native.recordPanelUse(userDir, item);
    }
  }

  /** 剪贴板历史操作（ClipboardRequest JSON），回操作之后的整份列表；失败返回 null */
  public static clipboard(userDir: string, request: object, max: number): object | null {
    if (native === undefined) {
      return null;
    }
    return parseJson(native.clipboard(userDir, JSON.stringify(request), max));
  }

  /** 常用语操作（PhraseRequest JSON），回操作之后的整页 */
  public static phrases(userDir: string, request: object): object | null {
    if (native === undefined) {
      return null;
    }
    return parseJson(native.phrases(userDir, JSON.stringify(request)));
  }

  /** 常用语编辑框的缺省分组与输入码长度 */
  public static phraseRules(): object | null {
    return parseJson(native === undefined ? undefined : native.phraseRules());
  }

  /** 拆词：一段文字切成可点选的小块 */
  public static textPieces(handle: number, text: string): string[] {
    const pieces = parseJson(native === undefined ? undefined : native.textPieces(handle, text));
    return pieces === null ? [] : pieces as string[];
  }

  /** 常用语改过之后重挂带输入码的那些 */
  public static reloadPhrases(handle: number, userDir: string): void {
    if (native !== undefined) {
      native.reloadPhrases(handle, userDir);
    }
  }

  /** 剪贴板卡片的代码显示：像不像代码、高亮片段 */
  public static codeView(text: string): object | null {
    return parseJson(native === undefined ? undefined : native.codeView(text));
  }

  // ---------- M5：store（设置应用页面数据） ----------

  public static usageStats(userDir: string): object | null {
    return parseJson(native === undefined ? undefined : native.usageStats(userDir));
  }

  public static statsDetail(dataDir: string, userDir: string, language: string): object | null {
    return parseJson(native === undefined ? undefined : native.statsDetail(dataDir, userDir, language));
  }

  public static vocabulary(dataDir: string, userDir: string, request: object): object | null {
    if (native === undefined) {
      return null;
    }
    return parseJson(native.vocabulary(dataDir, userDir, JSON.stringify(request)));
  }

  public static dictionaries(dataDir: string, userDir: string, request: object): object | null {
    if (native === undefined) {
      return null;
    }
    return parseJson(native.dictionaries(dataDir, userDir, JSON.stringify(request)));
  }

  /** 导出数据要打包的文件清单 */
  public static learningFiles(userDir: string): object | null {
    return parseJson(native === undefined ? undefined : native.learningFiles(userDir));
  }

  /** 清空学习数据，返回删掉的文件数；-1 是失败（先关掉开着的引擎） */
  public static clearLearning(userDir: string, habits: boolean, vocabulary: boolean): number {
    return native === undefined ? -1 : native.clearLearning(userDir, habits, vocabulary);
  }

  /** 键盘设置页的选项清单与缺省值 */
  public static settingChoices(): object | null {
    return parseJson(native === undefined ? undefined : native.settingChoices());
  }

  /** 九套双拼方案的清单 */
  public static shuangpinChoices(): object | null {
    return parseJson(native === undefined ? undefined : native.shuangpinChoices());
  }

  /** 一个双拼方案的键印 */
  public static shuangpinKeycaps(scheme: string): object | null {
    return parseJson(native === undefined ? undefined : native.shuangpinKeycaps(scheme));
  }

  /** 主题清单（外观页的主题网格） */
  public static themes(): object | null {
    return parseJson(native === undefined ? undefined : native.themes());
  }

  // ---------- M6：云端与语音 ----------

  /** 接上（settings 非空）或断开云端；返回接没接上 */
  public static setCloud(handle: number, settings: object | null): boolean {
    if (native === undefined) {
      return false;
    }
    const json = settings === null ? undefined : JSON.stringify(settings);
    return native.setCloud(handle, json) === true;
  }

  /** 开（settings 非空）或关释义兜底 */
  public static setGlossFill(handle: number, settings: object | null): boolean {
    if (native === undefined) {
      return false;
    }
    const json = settings === null ? undefined : JSON.stringify(settings);
    return native.setGlossFill(handle, json) === true;
  }

  /** 发一条翻译请求；没接云端或文字为空返回 false */
  public static translate(handle: number, text: string): boolean {
    return native !== undefined && native.translate(handle, text);
  }

  /** 取译文：null 是还没到，空串是模型没给出内容 */
  public static pollTranslation(handle: number): string | null {
    if (native === undefined) {
      return null;
    }
    const text = native.pollTranslation(handle);
    return text === undefined ? null : text;
  }

  public static cancelTranslation(handle: number): void {
    if (native !== undefined) {
      native.cancelTranslation(handle);
    }
  }

  /** 浮动编辑框开着时关输入统计 */
  public static setMetered(handle: number, metered: boolean): void {
    if (native !== undefined) {
      native.setMetered(handle, metered);
    }
  }

  /** 测试连接（阻塞，后台线程调）：{ok, message} */
  public static cloudTest(settings: object): object | null {
    if (native === undefined) {
      return null;
    }
    return parseJson(native.cloudTest(JSON.stringify(settings)));
  }

  /** 这段组句的光标前后文（云联想用），每段组句开头交一次 */
  public static setSurrounding(handle: number, before: string, after: string): void {
    if (native !== undefined) {
      native.setSurrounding(handle, before, after);
    }
  }

  /** 取回云联想结果：插进候选后的一帧；没有新结果为 null */
  public static pollPrediction(handle: number): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.pollPrediction(handle));
  }

  /** 「青简翻译」用的句柄（轻量 Engine，只做翻译）；失败返回 0 */
  public static createTranslation(dataDir: string, userDir: string, language: string): number {
    return native === undefined ? 0 : native.createTranslation(dataDir, userDir, language);
  }

  /** 识别出的一段文字上屏 */
  public static commitVoice(handle: number, text: string): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.commitVoice(handle, text));
  }

  public static voiceAvailable(handle: number): boolean {
    return native !== undefined && native.voiceAvailable(handle);
  }

  public static voiceStart(handle: number, sampleRate: number): void {
    if (native !== undefined) {
      native.voiceStart(handle, sampleRate);
    }
  }

  /** 一截录音：单声道 16 位 PCM（Int16Array 的 buffer） */
  public static voiceFeed(handle: number, samples: ArrayBuffer): void {
    if (native !== undefined) {
      native.voiceFeed(handle, samples);
    }
  }

  public static voiceFinish(handle: number): void {
    if (native !== undefined) {
      native.voiceFinish(handle);
    }
  }

  public static voiceCancel(handle: number): void {
    if (native !== undefined) {
      native.voiceCancel(handle);
    }
  }

  /** 取一件识别的事（VoiceEvent 的 JSON），没有为 null */
  public static pollVoice(handle: number): object | null {
    return parseJson(native === undefined ? undefined : native.pollVoice(handle));
  }

  /** 按「语音识别」设置换识别方（null 是没配） */
  public static setVoice(handle: number, settings: object | null): void {
    if (native !== undefined) {
      const json = settings === null ? undefined : JSON.stringify(settings);
      native.setVoice(handle, json);
    }
  }

  /** 语音识别页的测试连接（阻塞，后台线程调）：{ok, message} */
  public static voiceTest(settings: object): object | null {
    if (native === undefined) {
      return null;
    }
    return parseJson(native.voiceTest(JSON.stringify(settings)));
  }

  // ---------- M7：手写识别 ----------

  /** 手写识别模型装好没有（handwriteLoad 成功过没有） */
  public static handwriteAvailable(handle: number): boolean {
    return native !== undefined && native.handwriteAvailable(handle);
  }

  /** 加载手写识别模型（modelDir 下要有 ochw_model_fp16.safetensors 与 char_index.json），成功返回 true。
   *  同步加载（3MB 权重 + 建图），进手写面板时调一次。 */
  public static handwriteLoad(handle: number, modelDir: string): boolean {
    return native !== undefined && native.handwriteLoad(handle, modelDir);
  }

  /** 累计笔迹交识别（strokes 是 [[[x, y], …], …]，书写区像素坐标），返回带候选的一帧 */
  public static handwriteRecognize(handle: number, strokes: number[][][]): NativeFrame | null {
    if (native === undefined) {
      return null;
    }
    return parseFrame(native.handwriteRecognize(handle, JSON.stringify(strokes)));
  }

  /** 收掉手写候选（重输、回键盘），返回空候选的一帧；笔迹由壳清 */
  public static handwriteClear(handle: number): NativeFrame | null {
    return native === undefined ? null : parseFrame(native.handwriteClear(handle));
  }
}

/** JSON 字符串转对象；undefined / 解析失败返回 null */
function parseJson(json: string | undefined): object | null {
  if (json === undefined) {
    return null;
  }
  try {
    return JSON.parse(json) as object;
  } catch (err) {
    return null;
  }
}
