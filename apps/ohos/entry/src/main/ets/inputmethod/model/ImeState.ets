/**
 * 输入法界面状态：统一走 AppStorage，子组件用 @StorageLink 订阅。
 * 框架事件由 PanelController 写入，按键动作由 ImeSession 写入，UI 只读。
 */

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
  new ToolDef('emoji', '表情'),
  new ToolDef('keyboard', '切换键盘'),
  new ToolDef('voice', '语音'),
  new ToolDef('symbol', '符号'),
  new ToolDef('clipboard', '剪贴板'),
  new ToolDef('translate', '翻译'),
  new ToolDef('resize', '键盘高度')
];

/** 工具 id → 图标；$r 只能用字面量，所以集中在这里用分支 */
export function toolIcon(id: string): Resource {
  if (id === 'emoji') {
    return $r('sys.symbol.face_smiling');
  }
  if (id === 'keyboard') {
    return $r('sys.symbol.keyboard');
  }
  if (id === 'voice') {
    return $r('sys.symbol.mic');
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
  /** 组字串显示形式（分词后的 m't'hao 样式） */
  public static readonly PREEDIT: string = 'imePreedit';
  /** 候选词列表 */
  public static readonly CANDIDATE_KEY: string = 'imeCandidates';
  /** 是否处于组字状态（候选条替换工具栏） */
  public static readonly HAS_COMPOSITION: string = 'imeHasComposition';
  /** 中 / 英 */
  public static readonly CHINESE: string = 'imeChinese';
  /** 大写锁定（英文态） */
  public static readonly SHIFT: string = 'imeShift';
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
  /** 繁体输出 */
  public static readonly TRAD: string = 'imeTrad';
  /** 按键震动 */
  public static readonly KEY_SOUND: string = 'imeKeySound';
  /** 按键气泡 */
  public static readonly KEY_POPUP: string = 'imeKeyPopup';
  /** 全面屏适配 */
  public static readonly FULL_FIT: string = 'imeFullFit';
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

  /** 默认工具栏工具 */
  public static readonly DEFAULT_TOOLS: string[] = ['emoji', 'keyboard', 'voice', 'symbol', 'clipboard'];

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
    AppStorage.setOrCreate<string[]>(ImeState.CANDIDATE_KEY, []);
    AppStorage.setOrCreate(ImeState.HAS_COMPOSITION, false);
    AppStorage.setOrCreate(ImeState.CHINESE, true);
    AppStorage.setOrCreate(ImeState.SHIFT, false);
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
    AppStorage.setOrCreate(ImeState.TRAD, false);
    AppStorage.setOrCreate(ImeState.KEY_SOUND, true);
    AppStorage.setOrCreate(ImeState.KEY_POPUP, true);
    AppStorage.setOrCreate(ImeState.FULL_FIT, true);
    AppStorage.setOrCreate(ImeState.KEEP_CHINESE, true);
    AppStorage.setOrCreate<ClipItem[]>(ImeState.CLIPS, []);
    AppStorage.setOrCreate<PhraseItem[]>(ImeState.PHRASES, []);
    AppStorage.setOrCreate(ImeState.PHRASE_DRAFT, '');
    AppStorage.setOrCreate(ImeState.PHRASE_CODE, '');
    AppStorage.setOrCreate(ImeState.PIECE_TEXT, '');
    AppStorage.setOrCreate(ImeState.PANEL_W, 360);
    AppStorage.setOrCreate(ImeState.PANEL_H, 272);
  }

  /** 一轮输入会话结束（inputStop）：清组字，形态回 26 键 */
  public static resetSession(): void {
    ImeState.setCode('');
    AppStorage.setOrCreate(ImeState.MODE, ImeState.MODE_QWERTY);
    AppStorage.setOrCreate(ImeState.PREV_MODE, ImeState.MODE_QWERTY);
    AppStorage.setOrCreate(ImeState.SHIFT, false);
    AppStorage.setOrCreate(ImeState.SYMBOL_LOCK, false);
    AppStorage.setOrCreate(ImeState.CLIP_OPEN, -1);
  }

  public static setCode(code: string): void {
    AppStorage.setOrCreate(ImeState.CODE, code);
    AppStorage.setOrCreate(ImeState.HAS_COMPOSITION, code.length > 0);
    if (code.length === 0) {
      AppStorage.setOrCreate<string[]>(ImeState.CANDIDATE_KEY, []);
      AppStorage.setOrCreate(ImeState.PREEDIT, '');
    }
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
