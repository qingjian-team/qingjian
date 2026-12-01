/**
 * 输入法界面状态：统一走 AppStorage，子组件用 @StorageLink 订阅。
 * 框架事件由 PanelController 写入，按键动作由 ImeSession 写入，UI 只读。
 */
import { NativeCandidate, NativeFrame } from './Native';
import { DeviceKind } from './DeviceKind';

/** 开源鸿蒙适配底栏的高度（vp）：面板加高与键盘扣高共用这一个数 */
export const OHOS_BAR_VP: number = 34;

/** 剪贴板条目 */
export class ClipItem {
  public text: string = '';
  /** 毫秒时间戳 */
  public time: number = 0;

  constructor(text: string, time: number) {
    this.text = text;
    this.time = time;
  }
}

/** 常用语条目 */
export class PhraseItem {
  public text: string = '';
  /** 输入码（只收字母） */
  public code: string = '';
  public group: string = '默认';

  constructor(text: string, code: string, group: string) {
    this.text = text;
    this.code = code;
    this.group = group;
  }
}

/** 工具项：工具栏可定制的工具，顺序即展示顺序 */
export class ToolDef {
  public id: string = '';
  public label: string = '';

  constructor(id: string, label: string) {
    this.id = id;
    this.label = label;
  }
}

/** 全部可选工具（定制工具栏的「全部工具」） */
export const ALL_TOOLS: ToolDef[] = [
  new ToolDef('safepaste', '安全粘贴'),
  new ToolDef('emoji', '表情'),
  new ToolDef('keyboard', '切换键盘'),
  new ToolDef('voice', '语音'),
  // 手写（K22）：键盘区整块换书写区，与 K23 / K24 同一入口
  new ToolDef('handwrite', '手写'),
  new ToolDef('symbol', '符号'),
  new ToolDef('clipboard', '剪贴板'),
  new ToolDef('translate', '翻译'),
  new ToolDef('resize', '键盘高度')
];

/** 工具 id → 图标；$r 只能用字面量，所以集中在这里用分支 */
export function toolIcon(id: string): Resource {
  if (id === 'safepaste') {
    return $r('sys.symbol.doc_text_on_doc_text');
  }
  if (id === 'emoji') {
    return $r('sys.symbol.face_smiling');
  }
  if (id === 'keyboard') {
    return $r('sys.symbol.keyboard');
  }
  if (id === 'voice') {
    return $r('sys.symbol.mic');
  }
  if (id === 'handwrite') {
    return $r('sys.symbol.paintbrush');
  }
  if (id === 'symbol') {
    return $r('sys.symbol.hash');
  }
  if (id === 'clipboard') {
    return $r('sys.symbol.doc_text_on_doc_text');
  }
  if (id === 'translate') {
    return $r('sys.symbol.translate');
  }
  if (id === 'resize') {
    return $r('sys.symbol.arrow_up_and_down_square_portrait');
  }
  return $r('sys.symbol.circle');
}

export function toolLabel(id: string): string {
  const hit = ALL_TOOLS.find((t: ToolDef): boolean => t.id === id);
  return hit === undefined ? id : hit.label;
}

export class ImeState {
  /** 键盘形态：qwerty 26 键 / nine 九宫格 / 各覆盖面板 */
  public static readonly MODE: string = 'imeMode';
  /** 面板返回时要回到的键盘形态 */
  public static readonly PREV_MODE: string = 'imePrevMode';
  /** 切英文前的中文键盘形态：切回中文时回到它（九宫格方案就回九宫格） */
  public static readonly ZH_MODE: string = 'imeZhMode';
  /** 数字九宫格依托的基础键盘（26 键 / 九宫格），数字键盘的「返回」回它 */
  public static readonly PAD_BASE: string = 'imePadBase';
  /** 组字串（字母或数字） */
  public static readonly CODE: string = 'imeCode';
  /** 组字串显示形式（Core 帧的 preedit，含分词与纠错分段） */
  public static readonly PREEDIT: string = 'imePreedit';
  /** 光标在 preedit 里的字符下标（点拼音行挪过光标时在中间） */
  public static readonly PREEDIT_CURSOR: string = 'imePreeditCursor';
  /** 候选词列表（Core 帧候选的 text） */
  public static readonly CANDIDATE_KEY: string = 'imeCandidates';
  /** 完整候选（含译文 / 可删标记）：候选长按气泡用 */
  public static readonly CANDIDATE_FULL: string = 'imeCandidateFull';
  /** 每个候选的译文（展开面板词下面那行，与候选同下标；无译文是空串） */
  public static readonly CANDIDATE_SENSES: string = 'imeCandidateSenses';
  /** 九宫格拼音列（第一个没定下来的位置上的写法） */
  public static readonly PINYIN_CHOICES: string = 'imePinyinChoices';
  /** 拼音行右侧的一句话提示（删候选的结果），下一帧就没了 */
  public static readonly NOTICE: string = 'imeNotice';
  /** 组句处在算式 / 码点里：数字与运算符交进缓冲区 */
  public static readonly EXPRESSION: string = 'imeExpression';
  /** 这段组句在单字模式（展开面板的「单字」亮着） */
  public static readonly SINGLE_CHARS: string = 'imeSingleChars';
  /** 是否处于组字状态（候选条替换工具栏） */
  public static readonly HAS_COMPOSITION: string = 'imeHasComposition';
  /** 有没有候选（组字候选或上屏后的联想词）：入口页只订阅这个布尔，
   *  不订阅候选数组本身——数组每键都换新实例，订阅它会整页每键重建一遍 */
  public static readonly HAS_CANDIDATES: string = 'imeHasCandidates';
  /** 上屏计数（帧 commit 非空时 +1）：手写面板据此清笔迹 */
  public static readonly HANDWRITE_COMMIT: string = 'handwriteCommit';
  /** 手写面板的田字参考格（A12 手写设置，缺省开） */
  public static readonly HW_GRID: string = 'imeHandwriteGrid';
  /** 中 / 英 */
  public static readonly CHINESE: string = 'imeChinese';
  /** 大写键状态（ImeState.SHIFT_OFF / SHIFT_ONCE / SHIFT_LOCKED） */
  public static readonly SHIFT: string = 'imeShift';
  /** 大写键：灭 */
  public static readonly SHIFT_OFF: number = 0;
  /** 大写键：单次（英文态，上屏一个大写字母后自动熄掉） */
  public static readonly SHIFT_ONCE: number = 1;
  /** 大写键：锁定（连续大写，再点一次解除） */
  public static readonly SHIFT_LOCKED: number = 2;
  /** 输入框回车键类型（editorAttribute.enterKeyType） */
  public static readonly ENTER_TYPE: string = 'imeEnterType';
  /** 符号面板锁定：上屏一个符号后不回键盘 */
  public static readonly SYMBOL_LOCK: string = 'imeSymbolLock';
  /** 符号面板当前分类下标 */
  public static readonly SYMBOL_CAT: string = 'imeSymbolCat';
  /** 符号面板左手布局（分类竖排到左列） */
  public static readonly LEFT_HAND: string = 'imeLeftHand';
  /** 表情面板：0 Emoji / 1 颜文字 */
  public static readonly EMOJI_TAB: string = 'imeEmojiTab';
  /** 表情面板当前小类下标 */
  public static readonly EMOJI_CAT: string = 'imeEmojiCat';
  /** 剪贴板面板：0 剪贴板 / 1 常用语 */
  public static readonly CLIP_TAB: string = 'imeClipTab';
  /** 剪贴板里展开操作行的条目下标，-1 为都收起 */
  public static readonly CLIP_OPEN: string = 'imeClipOpen';
  /** 功能面板：0 常用功能 / 1 键盘设置 */
  public static readonly FN_TAB: string = 'imeFnTab';
  /** 当前输入方案 id */
  public static readonly SCHEME: string = 'imeScheme';
  /** 工具栏已选工具 id（按顺序） */
  public static readonly TOOLS: string = 'imeTools';
  /** 键盘高度缩放（1 = 100%） */
  public static readonly KB_SCALE: string = 'imeKbScale';
  /** 候选字号档（0.85/1/1.15/1.3）：候选条、工具栏的高度都跟它走（同安卓 62dp×max(1,档)） */
  public static readonly CANDIDATE_SCALE: string = 'imeCandidateScale';
  /** 繁体输出 */
  public static readonly TRAD: string = 'imeTrad';
  /** 按键震动 */
  public static readonly KEY_SOUND: string = 'imeKeySound';
  /** 按键声音 */
  public static readonly KEY_CLICK_SOUND: string = 'imeKeyClickSound';
  /** 按键气泡 */
  public static readonly KEY_POPUP: string = 'imeKeyPopup';
  /** 开源鸿蒙适配（原「全面屏适配」）：开源鸿蒙默认开、鸿蒙 OS 默认关 */
  public static readonly FULL_FIT: string = 'imeFullFit';
  /** 中文标点全角（A3「中文标点」）：标点键的键面与转换跟着它走（KeyLayout 读） */
  public static readonly FULL_WIDTH: string = 'imeFullWidth';
  /** 换语言时保留中文 */
  public static readonly KEEP_CHINESE: string = 'imeKeepChinese';
  /** 剪贴板条目 */
  public static readonly CLIPS: string = 'imeClips';
  /** 常用语条目 */
  public static readonly PHRASES: string = 'imePhrases';
  /** 常用语编辑中的文本 */
  public static readonly PHRASE_DRAFT: string = 'imePhraseDraft';
  /** 常用语编辑中的输入码 */
  public static readonly PHRASE_CODE: string = 'imePhraseCode';
  /** 滑动选词面板里待处理的文本 */
  public static readonly PIECE_TEXT: string = 'imePieceText';
  /** 面板实际宽度（vp），由 PanelController 按屏幕密度算好后写入 */
  public static readonly PANEL_W: string = 'imePanelW';
  /** 面板实际高度（vp），键盘按它算键高，随键盘高度缩放变化 */
  public static readonly PANEL_H: string = 'imePanelH';
  /** 候选条快照（位图 + 命中区 + 条底色 + 兜底要用的帧数据），一次写入、一次重建 */
  public static readonly STRIP: string = 'imeStrip';
  /** 双拼键印（方案 → {initial, finals} 的 JSON），26 键在双拼方案下显示 */
  public static readonly SP_CAPS: string = 'imeSpCaps';

  // ---------- 键盘配色（keyboardPalette 出的 Palette，切主题 / 深浅色即时生效） ----------

  /** 实际是深色（锁定浅色的主题在深色模式下也是 false）；候选条按它画 */
  public static readonly PAL_DARK: string = 'palDark';
  /** 键盘底板 */
  public static readonly PAL_BOARD: string = 'palBoard';
  /** 字母键与候选条的面 */
  public static readonly PAL_KEY: string = 'palKey';
  /** 功能键 */
  public static readonly PAL_KEY_FN: string = 'palKeyFn';
  /** 按下与首选高亮 */
  public static readonly PAL_PRESSED: string = 'palPressed';
  /** 回车键与品牌色 */
  public static readonly PAL_BRAND: string = 'palBrand';
  /** 品牌色上的文字 / 图标 */
  public static readonly PAL_ON_BRAND: string = 'palOnBrand';
  /** 键的下影 */
  public static readonly PAL_SHADOW: string = 'palShadow';
  /** 键面文字 */
  public static readonly PAL_TEXT: string = 'palText';
  /** 次要文字（角标、提示、图标） */
  public static readonly PAL_GLOSS: string = 'palGloss';
  /** 分隔线 */
  public static readonly PAL_FAINT: string = 'palFaint';
  /** 生词橙标 */
  public static readonly PAL_FRESH: string = 'palFresh';
  /** 云联想的词与整句 */
  public static readonly PAL_CLOUD: string = 'palCloud';
  /** 键的圆角（vp）；0 用各处自己的缺省 */
  public static readonly PAL_KEY_RADIUS: string = 'palKeyRadius';
  /** 工具栏卡片与长按气泡的圆角（vp）；0 用各处自己的缺省 */
  public static readonly PAL_RADIUS: string = 'palRadius';

  /** 26 键 */
  public static readonly MODE_QWERTY: string = 'qwerty';
  /** 九宫格 */
  public static readonly MODE_NINE: string = 'nine';
  /** 数字九宫格 */
  public static readonly MODE_NUMBER: string = 'number';
  /** 26 键符号键盘（「符」键直达，里面的「更多」才进完整符号面板） */
  public static readonly MODE_SYMBOL_PAD: string = 'symbolPad';
  /** 符号面板 */
  public static readonly MODE_SYMBOL: string = 'symbol';
  /** 候选展开 */
  public static readonly MODE_EXPAND: string = 'expand';
  /** 表情 / 颜文字 */
  public static readonly MODE_EMOJI: string = 'emoji';
  /** 剪贴板 / 常用语 */
  public static readonly MODE_CLIPBOARD: string = 'clipboard';
  /** 添加常用语 */
  public static readonly MODE_PHRASE_EDIT: string = 'phraseEdit';
  /** 滑动选词 */
  public static readonly MODE_PIECES: string = 'pieces';
  /** 输入方式 */
  public static readonly MODE_PICKER: string = 'picker';
  /** 功能面板 */
  public static readonly MODE_FUNCTIONS: string = 'functions';
  /** 定制工具栏 */
  public static readonly MODE_TOOLBAR_TUNE: string = 'toolbarTune';
  /** 键盘高度 */
  public static readonly MODE_RESIZE: string = 'resize';
  /** 语音未配置提示条（不覆盖键盘） */
  public static readonly MODE_VOICE_NOTICE: string = 'voiceNotice';
  /** 翻译未配置提示条（不覆盖键盘） */
  public static readonly MODE_TRANSLATE_NOTICE: string = 'translateNotice';
  /** 手写输入（开源鸿蒙底栏右键进出，覆盖键盘；候选条保留） */
  public static readonly MODE_HANDWRITE: string = 'handwrite';
  /** 设置（键盘面板里的设置二级页，M5） */
  public static readonly MODE_SETTINGS: string = 'settings';
  /** 语音录入面板（配好识别服务后，M6） */
  public static readonly MODE_VOICE: string = 'voice';
  /** 快捷翻译条（配好云端后，M6） */
  public static readonly MODE_TRANSLATE: string = 'translateBar';

  /** 默认工具栏工具 */
  public static readonly DEFAULT_TOOLS: string[] =
    ['safepaste', 'emoji', 'keyboard', 'voice', 'symbol', 'clipboard'];

  /** 已初始化标记：init 在每个 inputStart 都会调，不能把用户改过的开关冲回默认 */
  private static inited: boolean = false;

  /** 进程内初始化一次；inputStop 复位走 resetSession，不走这里 */
  public static init(): void {
    if (ImeState.inited) {
      return;
    }
    ImeState.inited = true;
    AppStorage.setOrCreate(ImeState.MODE, ImeState.MODE_QWERTY);
    AppStorage.setOrCreate(ImeState.PREV_MODE, ImeState.MODE_QWERTY);
    AppStorage.setOrCreate(ImeState.ZH_MODE, ImeState.MODE_QWERTY);
    AppStorage.setOrCreate(ImeState.PAD_BASE, ImeState.MODE_QWERTY);
    AppStorage.setOrCreate(ImeState.CODE, '');
    AppStorage.setOrCreate(ImeState.PREEDIT, '');
    AppStorage.setOrCreate(ImeState.PREEDIT_CURSOR, 0);
    AppStorage.setOrCreate<string[]>(ImeState.CANDIDATE_KEY, []);
    AppStorage.setOrCreate<NativeCandidate[]>(ImeState.CANDIDATE_FULL, []);
    AppStorage.setOrCreate<string[]>(ImeState.PINYIN_CHOICES, []);
    AppStorage.setOrCreate(ImeState.NOTICE, '');
    AppStorage.setOrCreate(ImeState.EXPRESSION, false);
    AppStorage.setOrCreate(ImeState.SINGLE_CHARS, false);
    AppStorage.setOrCreate(ImeState.HAS_COMPOSITION, false);
    AppStorage.setOrCreate(ImeState.HAS_CANDIDATES, false);
    AppStorage.setOrCreate(ImeState.CHINESE, true);
    AppStorage.setOrCreate(ImeState.SHIFT, ImeState.SHIFT_OFF);
    AppStorage.setOrCreate(ImeState.ENTER_TYPE, 0);
    AppStorage.setOrCreate(ImeState.SYMBOL_LOCK, false);
    AppStorage.setOrCreate(ImeState.SYMBOL_CAT, 0);
    AppStorage.setOrCreate(ImeState.LEFT_HAND, false);
    AppStorage.setOrCreate(ImeState.EMOJI_TAB, 0);
    AppStorage.setOrCreate(ImeState.EMOJI_CAT, 0);
    AppStorage.setOrCreate(ImeState.CLIP_TAB, 0);
    AppStorage.setOrCreate(ImeState.CLIP_OPEN, -1);
    AppStorage.setOrCreate(ImeState.FN_TAB, 0);
    AppStorage.setOrCreate(ImeState.SCHEME, 'pinyin26');
    AppStorage.setOrCreate<string[]>(ImeState.TOOLS, ImeState.DEFAULT_TOOLS);
    AppStorage.setOrCreate(ImeState.KB_SCALE, 1);
    AppStorage.setOrCreate(ImeState.CANDIDATE_SCALE, 1);
    AppStorage.setOrCreate(ImeState.TRAD, false);
    AppStorage.setOrCreate(ImeState.KEY_SOUND, true);
    AppStorage.setOrCreate(ImeState.KEY_CLICK_SOUND, true);
    AppStorage.setOrCreate(ImeState.KEY_POPUP, true);
    // 开源鸿蒙缺系统底栏，缺省开适配；商业版鸿蒙有系统底栏，缺省关（老用户以存盘为准）
    AppStorage.setOrCreate(ImeState.FULL_FIT, DeviceKind.isOhos());
    AppStorage.setOrCreate(ImeState.FULL_WIDTH, true);
    AppStorage.setOrCreate(ImeState.KEEP_CHINESE, true);
    AppStorage.setOrCreate<ClipItem[]>(ImeState.CLIPS, []);
    AppStorage.setOrCreate<PhraseItem[]>(ImeState.PHRASES, []);
    AppStorage.setOrCreate(ImeState.PHRASE_DRAFT, '');
    AppStorage.setOrCreate(ImeState.PHRASE_CODE, '');
    AppStorage.setOrCreate(ImeState.PIECE_TEXT, '');
    AppStorage.setOrCreate(ImeState.PANEL_W, 360);
    AppStorage.setOrCreate(ImeState.PANEL_H, 272);
    AppStorage.setOrCreate<object | null>(ImeState.STRIP, null);
    // 键盘配色兜底：内核起来前先用现在这套内置浅色（值与 resources 的 ime_* 一致）
    AppStorage.setOrCreate(ImeState.PAL_DARK, false);
    AppStorage.setOrCreate(ImeState.PAL_BOARD, '#E7EBE3');
    AppStorage.setOrCreate(ImeState.PAL_KEY, '#FFFFFF');
    AppStorage.setOrCreate(ImeState.PAL_KEY_FN, '#D3D7CC');
    AppStorage.setOrCreate(ImeState.PAL_PRESSED, '#D3D7CC');
    AppStorage.setOrCreate(ImeState.PAL_BRAND, '#6E9237');
    AppStorage.setOrCreate(ImeState.PAL_ON_BRAND, '#1F221A');
    AppStorage.setOrCreate(ImeState.PAL_SHADOW, '#BDC1BA');
    AppStorage.setOrCreate(ImeState.PAL_TEXT, '#272727');
    AppStorage.setOrCreate(ImeState.PAL_GLOSS, '#595959');
    AppStorage.setOrCreate(ImeState.PAL_FAINT, '#D8D8DC');
    AppStorage.setOrCreate(ImeState.PAL_FRESH, '#C2410C');
    AppStorage.setOrCreate(ImeState.PAL_CLOUD, '#3B82F6');
    AppStorage.setOrCreate(ImeState.PAL_KEY_RADIUS, 0);
    AppStorage.setOrCreate(ImeState.PAL_RADIUS, 0);
  }

  /** 中文态基准键盘形态：存盘的布局（ZH_MODE），英文态没有九宫格一律 26 键 */
  public static baseMode(): string {
    const chinese = AppStorage.get<boolean>(ImeState.CHINESE) ?? true;
    return chinese && AppStorage.get<string>(ImeState.ZH_MODE) === ImeState.MODE_NINE
      ? ImeState.MODE_NINE : ImeState.MODE_QWERTY;
  }

  /** 一轮输入会话结束（inputStop）：清组字，形态回用户选的键盘布局（不再硬编码 26 键，
   *  否则九宫格每收起一次就被打回 26 键，重启后更是回不到） */
  public static resetSession(): void {
    ImeState.setCode('');
    const base = ImeState.baseMode();
    AppStorage.setOrCreate(ImeState.MODE, base);
    AppStorage.setOrCreate(ImeState.PREV_MODE, base);
    AppStorage.setOrCreate(ImeState.SHIFT, ImeState.SHIFT_OFF);
    AppStorage.setOrCreate(ImeState.SYMBOL_LOCK, false);
    AppStorage.setOrCreate(ImeState.CLIP_OPEN, -1);
  }

  // ---------- 变了才写的守卫：AppStorage.setOrCreate 值没变也会惊动一串订阅组件，
  //  打字时一帧十来个键全写一遍，键盘与顶区就每键白白重建一轮 ----------

  private static setString(key: string, value: string): void {
    if ((AppStorage.get<string>(key) ?? '') !== value) {
      AppStorage.setOrCreate(key, value);
    }
  }

  private static setNumber(key: string, value: number): void {
    if ((AppStorage.get<number>(key) ?? 0) !== value) {
      AppStorage.setOrCreate(key, value);
    }
  }

  private static setBool(key: string, value: boolean): void {
    if ((AppStorage.get<boolean>(key) ?? false) !== value) {
      AppStorage.setOrCreate(key, value);
    }
  }

  /** 字符串数组：逐项比对（候选一页就十几条，比整份换新实例再让组件重建便宜） */
  private static setStringArray(key: string, value: string[]): void {
    const cur = AppStorage.get<string[]>(key) ?? [];
    if (cur.length === value.length) {
      let same = true;
      for (let i = 0; i < value.length; i++) {
        if (cur[i] !== value[i]) {
          same = false;
          break;
        }
      }
      if (same) {
        return;
      }
    }
    AppStorage.setOrCreate(key, value);
  }

  public static setCode(code: string): void {
    ImeState.setString(ImeState.CODE, code);
    ImeState.setBool(ImeState.HAS_COMPOSITION, code.length > 0);
    if (code.length === 0) {
      ImeState.setStringArray(ImeState.CANDIDATE_KEY, []);
      AppStorage.setOrCreate<NativeCandidate[]>(ImeState.CANDIDATE_FULL, []);
      ImeState.setStringArray(ImeState.CANDIDATE_SENSES, []);
      ImeState.setString(ImeState.PREEDIT, '');
      ImeState.setBool(ImeState.HAS_CANDIDATES, false);
    }
  }

  /** 把 Core 的一帧写进界面状态（ImeSession 上屏完调用） */
  public static applyFrame(frame: NativeFrame): void {
    const composing = frame.preedit.length > 0;
    ImeState.setCode(composing ? frame.preedit : '');
    ImeState.setString(ImeState.PREEDIT, frame.preedit);
    ImeState.setNumber(ImeState.PREEDIT_CURSOR, frame.preedit_cursor);
    // 每个候选的第一条译文（展开面板词下面那行），写法同安卓 CandidateGrid.glossText
    const senses = frame.candidates.map((c: NativeCandidate): string => {
      const sense = c.senses.length > 0 ? c.senses[0] : undefined;
      if (sense === undefined) {
        return '';
      }
      return sense.pos !== undefined ? `${sense.pos} ${sense.text}` : sense.text;
    });
    const texts: string[] = [];
    for (const c of frame.candidates) {
      texts.push(c.text);
    }
    ImeState.setStringArray(ImeState.CANDIDATE_KEY, texts);
    AppStorage.setOrCreate<NativeCandidate[]>(ImeState.CANDIDATE_FULL, frame.candidates);
    ImeState.setStringArray(ImeState.CANDIDATE_SENSES, senses);
    ImeState.setStringArray(ImeState.PINYIN_CHOICES, frame.pinyin_choices);
    ImeState.setString(ImeState.NOTICE, frame.notice);
    ImeState.setBool(ImeState.EXPRESSION, frame.expression);
    ImeState.setBool(ImeState.SINGLE_CHARS, frame.single_chars);
    ImeState.setBool(ImeState.HAS_COMPOSITION, composing);
    ImeState.setBool(ImeState.HAS_CANDIDATES, texts.length > 0);
    if (frame.commit.length > 0) {
      AppStorage.setOrCreate<number>(ImeState.HANDWRITE_COMMIT,
        (AppStorage.get<number>(ImeState.HANDWRITE_COMMIT) ?? 0) + 1);
    }
  }

  /** 是否在组字中（候选条替换工具栏） */
  public static hasComposition(): boolean {
    return AppStorage.get<boolean>(ImeState.HAS_COMPOSITION) ?? false;
  }

  /** 读当前候选（组件与动作层共用） */
  public static candidates(): string[] {
    return AppStorage.get<string[]>(ImeState.CANDIDATE_KEY) ?? [];
  }

  public static clips(): ClipItem[] {
    return AppStorage.get<ClipItem[]>(ImeState.CLIPS) ?? [];
  }

  public static phrases(): PhraseItem[] {
    return AppStorage.get<PhraseItem[]>(ImeState.PHRASES) ?? [];
  }

  public static mode(): string {
    return AppStorage.get<string>(ImeState.MODE) ?? ImeState.MODE_QWERTY;
  }
}
