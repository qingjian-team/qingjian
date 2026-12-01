/**
 * 键位表：26 键与九宫格，尺寸与角标按原型 k01/k03（docs/design/prototype）。
 * 键宽只描述「比例」：weight > 0 的键平分剩余宽度，weight = 0 的键用固定 width。
 * 实际像素由 QwertyKeyboard / NineKeyKeyboard 按面板宽度算出来再传给 KeyCap，
 * 这样不会被 Row 的默认测量撑破（旧版靠 layoutWeight 会溢出、把删除键挤出屏幕）。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState, OHOS_BAR_VP } from '../model/ImeState';

/** 键的行为类型 */
export enum KeyAct {
  /** 字母 */
  CHAR,
  /** 九宫格数字 */
  T9,
  /** 标点 */
  PUNCT,
  /** 大写 */
  SHIFT,
  /** 退格 */
  BACKSPACE,
  /** 空格 */
  SPACE,
  /** 回车 */
  ENTER,
  /** 中英切换 */
  CHINESE,
  /** 分词 */
  SPLIT,
  /** 重输 */
  REINPUT,
  /** 进 26 键符号键盘（「符」键） */
  SYMBOL,
  /** 进完整符号面板（符号键盘里的「更多」） */
  MORE_SYMBOL,
  /** 进数字九宫格（26 键与九宫格的「123」都走这里） */
  NUMBER,
  /** 回上一层键盘形态（数字键盘的「返回」） */
  BACK_PANEL,
  /** 26 键 / 九宫格切换 */
  SWITCH_KB,
  /** 收起键盘 */
  COLLAPSE,
  /** 切换系统输入法（地球，仅提示条态用） */
  LANG,
  /** 语音（打开语音未配置提示条） */
  VOICE,
  /** 成对符号：data 是整对（如 “”），上屏一对、光标退回中间（符号键盘的引号键） */
  PAIR,
  /** 符号原文上屏：点的是什么字符就上什么字符（符号键盘、数字键盘；不走引擎转换） */
  SYM,
  /** 无动作（符号键盘的行首标签） */
  NONE
}

/** 键的风格 */
export enum KeyStyle {
  /** 普通白键 */
  NORMAL,
  /** 功能键（灰） */
  FN,
  /** 强调键（分词） */
  ACCENT,
  /** 回车（品牌绿） */
  ENTER
}

/** 键定义 */
export class KeyDef {
  public act: KeyAct = KeyAct.CHAR;
  /** 行为参数：字母 / 数字 / 标点原文 */
  public data: string = '';
  /** 文本标签；为空时用 icon */
  public label: string = '';
  /** 内置符号图标（sys.symbol） */
  public icon: Resource | undefined = undefined;
  /** 激活态图标（大写键点亮时用） */
  public iconFill: Resource | undefined = undefined;
  /** 左上角标（数字行） */
  public sub: string = '';
  /** 顶部居中提示（上排符号） */
  public hint: string = '';
  /** 弹性宽度权重；> 0 时和同排其它弹性键平分剩余宽度 */
  public weight: number = 0;
  /** 固定宽（vp）；weight = 0 时生效 */
  public width: number = 0;
  public style: KeyStyle = KeyStyle.NORMAL;
  /** 字号缩放 */
  public fontScale: number = 1;
  /** 是可打字的字符键（按下时出气泡、可进组字） */
  public letter: boolean = false;
  /** 键面显示用（大写态时字母键要显示大写） */
  public upper: boolean = false;
  /** 长按气泡里的候选字符（字母键是「大写、角标、小写」）；空表示只有单字放大气泡 */
  public choices: string[] = [];
  /** 长按气泡不滑时默认选中第几个（字母键是角标） */
  public initialChoice: number = 0;

  public static flex(act: KeyAct, data: string, label: string, style: KeyStyle = KeyStyle.NORMAL,
    weight: number = 1, fontScale: number = 1): KeyDef {
    const k = new KeyDef();
    k.act = act;
    k.data = data;
    k.label = label;
    k.style = style;
    k.weight = weight;
    k.fontScale = fontScale;
    return k;
  }

  public static fixed(act: KeyAct, data: string, label: string, style: KeyStyle,
    width: number, fontScale: number = 1): KeyDef {
    const k = KeyDef.flex(act, data, label, style, 0, fontScale);
    k.width = width;
    return k;
  }

  /** 键面文字：字母键跟随大写态 */
  public text(): string {
    if (this.upper) {
      return this.label.toUpperCase();
    }
    return this.label;
  }
}

/** 派发按键：KeyCap 统一调这里 */
export function fireKey(k: KeyDef): void {
  switch (k.act) {
    case KeyAct.CHAR:
      ImeSession.inputChar(k.data);
      break;
    case KeyAct.T9:
      ImeSession.inputT9(k.data);
      break;
    case KeyAct.PUNCT:
      ImeSession.inputPunct(k.data);
      break;
    case KeyAct.SYM:
      ImeSession.inputSym(k.data);
      break;
    case KeyAct.PAIR:
      ImeSession.insertPair(k.data);
      break;
    case KeyAct.NONE:
    case KeyAct.LANG:
    case KeyAct.SHIFT:
      ImeSession.toggleShift();
      break;
    case KeyAct.BACKSPACE:
      ImeSession.backspace();
      break;
    case KeyAct.SPACE:
      ImeSession.space();
      break;
    case KeyAct.ENTER:
      ImeSession.enter();
      break;
    case KeyAct.CHINESE:
      ImeSession.toggleChinese();
      break;
    case KeyAct.SPLIT:
      ImeSession.split();
      break;
    case KeyAct.REINPUT:
      ImeSession.reinput();
      break;
    case KeyAct.SYMBOL:
      // 26 键先进符号键盘；九宫格 / 数字键盘直接进完整符号列表
      if (ImeState.mode() === ImeState.MODE_QWERTY) {
        ImeSession.openSymbolPad();
      } else {
        ImeSession.openSymbol(0);
      }
      break;
    case KeyAct.MORE_SYMBOL:
      ImeSession.openSymbol(0);
      break;
    case KeyAct.NUMBER:
      ImeSession.openNumberPad();
      break;
    case KeyAct.BACK_PANEL:
      ImeSession.backToPrevMode();
      break;
    case KeyAct.SWITCH_KB:
      ImeSession.switchKeyboard();
      break;
    case KeyAct.COLLAPSE:
      ImeSession.collapse();
      break;
    case KeyAct.VOICE:
      ImeSession.openVoice();
      break;
    case KeyAct.LANG:
    default:
      break;
  }
}

const ROW1_NUMS: string[] = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'];
const ROW1: string[] = ['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p'];
const ROW2: string[] = ['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l'];
const ROW2_HINTS: string[] = ['~', '!', '@', '#', '%', '“', '”', '*', '?'];
const ROW3: string[] = ['z', 'x', 'c', 'v', 'b', 'n', 'm'];
const ROW3_HINTS: string[] = ['(', ')', '-', '–', ':', ';', '/'];

/** 26 键四行键位（宽与角标按原型 k01） */
export function qwertyRows(): KeyDef[][] {
  const rows: KeyDef[][] = [];

  const row1: KeyDef[] = [];
  for (let i = 0; i < ROW1.length; i++) {
    const k = KeyDef.flex(KeyAct.CHAR, ROW1[i], ROW1[i], KeyStyle.NORMAL, 1);
    k.sub = ROW1_NUMS[i];
    k.letter = true;
    k.upper = true;
    // 长按气泡：大写、角标数字、小写；不滑抬手出角标（同安卓 Letter.choices）
    k.choices = [ROW1[i].toUpperCase(), ROW1_NUMS[i], ROW1[i]];
    k.initialChoice = 1;
    row1.push(k);
  }
  rows.push(row1);

  const row2: KeyDef[] = [];
  for (let i = 0; i < ROW2.length; i++) {
    const k = KeyDef.flex(KeyAct.CHAR, ROW2[i], ROW2[i], KeyStyle.NORMAL, 1);
    k.hint = ROW2_HINTS[i];
    k.letter = true;
    k.upper = true;
    k.choices = [ROW2[i].toUpperCase(), ROW2_HINTS[i], ROW2[i]];
    k.initialChoice = 1;
    row2.push(k);
  }
  rows.push(row2);

  const shift = KeyDef.fixed(KeyAct.SHIFT, '', '', KeyStyle.FN, 44);
  shift.icon = $r('sys.symbol.arrowshape_up');
  shift.iconFill = $r('sys.symbol.arrowshape_up_frame_fill');
  const row3: KeyDef[] = [shift];
  for (let i = 0; i < ROW3.length; i++) {
    const k = KeyDef.flex(KeyAct.CHAR, ROW3[i], ROW3[i], KeyStyle.NORMAL, 1);
    k.hint = ROW3_HINTS[i];
    k.letter = true;
    k.upper = true;
    k.choices = [ROW3[i].toUpperCase(), ROW3_HINTS[i], ROW3[i]];
    k.initialChoice = 1;
    row3.push(k);
  }
  const del = KeyDef.fixed(KeyAct.BACKSPACE, '', '', KeyStyle.FN, 44);
  del.icon = $r('sys.symbol.delete_left');
  row3.push(del);
  rows.push(row3);

  const symbolKey = KeyDef.fixed(KeyAct.SYMBOL, '', '符', KeyStyle.FN, 32, 0.8);
  const numberKey = KeyDef.fixed(KeyAct.NUMBER, '', '123', KeyStyle.FN, 44, 0.78);
  const spaceKey = KeyDef.flex(KeyAct.SPACE, '', '青简', KeyStyle.NORMAL, 1, 0.82);
  const chineseKey = KeyDef.fixed(KeyAct.CHINESE, '', '', KeyStyle.FN, 42);
  const enterKey = KeyDef.fixed(KeyAct.ENTER, '', '', KeyStyle.ENTER, 56);
  enterKey.icon = $r('sys.symbol.return_down_left');
  rows.push(mainBottomRow());
  return rows;
}

/** 26 键与注音共用的底行：符 / 123 / ，空格 。/ 中 / ⏎ */
function mainBottomRow(): KeyDef[] {
  const symbolKey = KeyDef.fixed(KeyAct.SYMBOL, '', '符', KeyStyle.FN, 32, 0.8);
  const numberKey = KeyDef.fixed(KeyAct.NUMBER, '', '123', KeyStyle.FN, 44, 0.78);
  const spaceKey = KeyDef.flex(KeyAct.SPACE, '', '青简', KeyStyle.NORMAL, 1, 0.82);
  const chineseKey = KeyDef.fixed(KeyAct.CHINESE, '', '', KeyStyle.FN, 42);
  const enterKey = KeyDef.fixed(KeyAct.ENTER, '', '', KeyStyle.ENTER, 56);
  enterKey.icon = $r('sys.symbol.return_down_left');
  return [symbolKey, numberKey, punctKey('，', 30), spaceKey, punctKey('。', 26),
    chineseKey, enterKey];
}

/** 中文标点键的全角样子与对应的半角字符（对齐安卓 KeyboardLayout.PUNCTUATION） */
const PUNCT_PAIRS: string[][] = [['，', ','], ['。', '.'], ['？', '?'], ['！', '!'], ['：', ':']];

/** 全角标点开关的当前值（AppStorage，ImePrefs 写、syncEngine 跨进程刷新） */
function fullWidthOn(): boolean {
  return AppStorage.get<boolean>(ImeState.FULL_WIDTH) ?? true;
}

/** 中文标点键：全角开着印全角的样子、关着印半角；data 恒为半角码，
 *  全 / 半角转换交给 Core（开关在引擎里热生效）。之前句号键直接传 '。'，
 *  开关关了也照样出全角——键面与上屏都看不到开关的效果。 */
export function punctKey(full: string, width: number): KeyDef {
  const hit = PUNCT_PAIRS.find((p: string[]): boolean => p[0] === full || p[1] === full);
  if (hit === undefined) {
    // 、… 这类没有半角对应的：原样上屏，键面不随开关变
    return KeyDef.fixed(KeyAct.PUNCT, full, full, KeyStyle.NORMAL, width);
  }
  const label = fullWidthOn() ? hit[0] : hit[1];
  return KeyDef.fixed(KeyAct.PUNCT, hit[1], label, KeyStyle.NORMAL, width);
}

/** 行尾缩进：第二行左右各内缩 16，其余 5（原型 .kr 的 padding） */
export function rowInset(rowIndex: number): number {
  return rowIndex === 1 ? 16 : 5;
}

// ---------- 注音大千键盘（方案 zhuyin 的中文态；键位对齐安卓 KeyboardLayout.zhuyin） ----------

/** 大千键位：注音符号与它在电脑键盘上的键，一行行对齐（同 Core 的 `zhuyin::layout::map_key`，
 *  data 发的就是那个 ASCII 码，引擎解码成注音）。 */
const ZHUYIN_CODES: string[] = ['1234567890-', 'qwertyuiop', 'asdfghjkl;', 'zxcvbnm,./'];
const ZHUYIN_SYMBOLS: string[] = ['ㄅㄉˇˋㄓˊ˙ㄚㄞㄢㄦ', 'ㄆㄊㄍㄐㄔㄗㄧㄛㄟㄣ',
  'ㄇㄋㄎㄑㄕㄘㄨㄜㄠㄤ', 'ㄈㄌㄏㄒㄖㄙㄩㄝㄡㄥ'];

/** 注音键：键面印注音符号，左上角标是大千键位的 ASCII 码（会上屏的那个码）。
 *  长按气泡选键面上显示的备用字符：注音符号（不滑抬手默认，同直接敲键）与左上角标的大千码；
 *  选中大千码字母（大小写都算）直接上屏，不进注音组字 */
function zhuyinKey(code: string, symbol: string, weight: number): KeyDef {
  const k = KeyDef.flex(KeyAct.CHAR, code, symbol, KeyStyle.NORMAL, weight);
  k.sub = code;
  k.letter = true;
  k.choices = [symbol, code];
  k.initialChoice = 0;
  return k;
}

/** 注音四行键位：首行 11 键平分自然略窄；末行十键缩 0.85 给删除让位（同安卓）。
 *  空格键是一声（组字中还缺声调时，引擎在 Session::space 里补）。 */
export function zhuyinRows(): KeyDef[][] {
  const rows: KeyDef[][] = [];
  for (let r = 0; r < ZHUYIN_CODES.length; r++) {
    const codes = ZHUYIN_CODES[r];
    const symbols = ZHUYIN_SYMBOLS[r];
    const row: KeyDef[] = [];
    for (let i = 0; i < codes.length; i++) {
      row.push(zhuyinKey(codes[i], symbols[i], r === 3 ? 0.85 : 1));
    }
    if (r === 3) {
      const del = KeyDef.fixed(KeyAct.BACKSPACE, '', '', KeyStyle.FN, 44);
      del.icon = $r('sys.symbol.delete_left');
      row.push(del);
    }
    rows.push(row);
  }
  rows.push(mainBottomRow());
  return rows;
}

/** 顶部条内容高度（vp）：同安卓 barHeight = 62 × max(1, 候选字号档)，工具栏与候选条同高 */
export function topStripContentVp(): number {
  const scale = AppStorage.get<number>(ImeState.CANDIDATE_SCALE) ?? 1;
  return 59 * Math.max(1, scale);
}

/** 键盘高度调节时多出的把手条（vp） */
export const RESIZE_STRIP_VP: number = 56;

/** 键盘可用高度（vp）：面板总高减去顶部条（内容 + 上下外边距 6 + 5）与开源鸿蒙底栏；
 *  面板还没测出来时兜底 150 */
export function keyboardAreaVp(panelH: number, resize: boolean): number {
  const fit = AppStorage.get<boolean>(ImeState.FULL_FIT) ?? false;
  const used = topStripContentVp() + 11 + (fit ? OHOS_BAR_VP : 0) + (resize ? RESIZE_STRIP_VP : 0);
  return Math.max(150, panelH - used);
}

/**
 * 一排键的实际宽度：固定宽键占固定值，weight > 0 的键平分剩余宽度。
 * inner 是该排可用宽度（已扣掉左右缩进），gap 是键距。
 */
export function rowWidths(row: KeyDef[], inner: number, gap: number): number[] {
  let fixedSum = 0;
  let weightSum = 0;
  for (let i = 0; i < row.length; i++) {
    const k = row[i];
    if (k.weight > 0) {
      weightSum += k.weight;
    } else {
      fixedSum += k.width;
    }
  }
  const flexTotal = Math.max(0, inner - fixedSum - gap * (row.length - 1));
  const unit = weightSum > 0 ? flexTotal / weightSum : 0;
  const out: number[] = [];
  for (let i = 0; i < row.length; i++) {
    const k = row[i];
    out.push(k.weight > 0 ? unit * k.weight : k.width);
  }
  return out;
}

/** 九宫格左列：一列可上下滑的标点（对齐安卓 sidePunctuation 的 7 个；
 *  ，。？！：五个键面随全角开关换、上屏码恒为半角，、与 … 没有半角对应原样上屏） */
const NINE_SIDE: string[] = ['，', '。', '？', '！', '、', '：', '…'];

export function nineLeftCol(): KeyDef[] {
  return NINE_SIDE.map((s: string): KeyDef => {
    const k = punctKey(s, 0);
    k.weight = 1;
    k.style = KeyStyle.FN;
    return k;
  });
}

/** 九宫格长按气泡的候选：小写字母 + 数字 + 大写字母（abc2ABC，对齐安卓 Key.Digit），
 *  不滑直接抬手出数字。选中小写字母直接进拼音组字（与敲键一致，没在组句也开始组字）；数字先顶首选再上屏 */
function t9Choices(digit: string, letters: string): string[] {
  const lower = letters.toLowerCase();
  const out: string[] = [];
  for (let i = 0; i < lower.length; i++) {
    out.push(lower[i]);
  }
  out.push(digit);
  for (let i = 0; i < letters.length; i++) {
    out.push(letters[i]);
  }
  return out;
}

/** 九宫格 1 键（分词）长按气泡的候选：数字和几个常用符号（对齐安卓 Key.Digit('1')） */
const SPLIT_CHOICES: string[] = ['1', '@', '-', '_', '/'];

export function nineGridRows(): KeyDef[][] {
  const t9Labels: string[] = ['分词', 'ABC', 'DEF', 'GHI', 'JKL', 'MNO', 'PQRS', 'TUV', 'WXYZ'];
  const rows: KeyDef[][] = [];
  for (let r = 0; r < 3; r++) {
    const row: KeyDef[] = [];
    for (let c = 0; c < 3; c++) {
      const n: number = r * 3 + c + 1;
      if (n === 1) {
        const k = KeyDef.flex(KeyAct.SPLIT, '', '分词', KeyStyle.ACCENT, 1, 0.82);
        k.sub = '1';
        k.choices = SPLIT_CHOICES;
        row.push(k);
      } else {
        const k = KeyDef.flex(KeyAct.T9, String(n), t9Labels[n - 1], KeyStyle.NORMAL, 1, 0.85);
        k.sub = String(n);
        k.choices = t9Choices(String(n), t9Labels[n - 1]);
        k.initialChoice = t9Labels[n - 1].length;
        row.push(k);
      }
    }
    rows.push(row);
  }
  return rows;
}

export function nineRightCol(): KeyDef[] {
  const del = KeyDef.flex(KeyAct.BACKSPACE, '', '', KeyStyle.FN, 1);
  del.icon = $r('sys.symbol.delete_left');
  const redo = KeyDef.flex(KeyAct.REINPUT, '', '重输', KeyStyle.FN, 1, 0.78);
  return [del, redo, KeyDef.flex(KeyAct.T9, '0', '0', KeyStyle.NORMAL, 1)];
}

/** 九宫格底行：符 / 123 / 空格 / 中 / ⏎ */
export function nineBottomRow(): KeyDef[] {
  const enterKey = KeyDef.fixed(KeyAct.ENTER, '', '', KeyStyle.ENTER, 56);
  enterKey.icon = $r('sys.symbol.return_down_left');
  return [
    KeyDef.fixed(KeyAct.SYMBOL, '', '符', KeyStyle.FN, 44, 0.8),
    KeyDef.fixed(KeyAct.NUMBER, '', '123', KeyStyle.FN, 44, 0.78),
    KeyDef.flex(KeyAct.SPACE, '', '青简', KeyStyle.NORMAL, 1, 0.82),
    KeyDef.fixed(KeyAct.CHINESE, '', '', KeyStyle.FN, 42),
    enterKey
  ];
}

// ---------- 26 键符号键盘（「符」键直达，键位对齐安卓 symbols()） ----------

/** 数字行（中英共用） */
const SYM_DIGITS: string[] = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'];

function symRow(chars: string[]): KeyDef[] {
  return chars.map((s: string): KeyDef => KeyDef.flex(KeyAct.SYM, s, s, KeyStyle.NORMAL, 1, 1.1));
}

/** 符号键：点按上屏 data（看到的字符就是输出的字符）；长按气泡列 alt（对面的全 / 半角字符） */
class SymKey {
  public label: string = '';
  public data: string = '';
  public alt: string = '';

  constructor(label: string, data: string, alt: string) {
    this.label = label;
    this.data = data;
    this.alt = alt;
  }
}

/** 中文符号第一行：长按出半角（英文字符）；引号是成对键（一次上屏一对、光标落中间） */
const SYM_ZH_KEYS_ROW1: SymKey[] = [
  new SymKey('-', '-', '－'),
  new SymKey('/', '/', '／'),
  new SymKey('：', '：', ':'),
  new SymKey('；', '；', ';'),
  new SymKey('（', '（', '('),
  new SymKey('）', '）', ')'),
  new SymKey('—', '—', '-'),
  new SymKey('“”', '“”', '""'),
  new SymKey('@', '@', '＠'),
  new SymKey('…', '…', '...')
];

/** 中文符号第二行（剩下的字符 + 补几个额外成对键） */
const SYM_ZH_KEYS_ROW2: SymKey[] = [
  new SymKey('～', '～', '~'),
  new SymKey('、', '、', ','),
  new SymKey('？', '？', '?'),
  new SymKey('！', '！', '!'),
  new SymKey('.', '.', '。'),
  new SymKey('‘’', '‘’', "''"),
  new SymKey('《》', '《》', '<>'),
  new SymKey('【】', '【】', '[]')
];

/** 英文符号第一行：长按出全角（中文字符） */
const SYM_EN_KEYS_ROW1: SymKey[] = [
  new SymKey('-', '-', '－'),
  new SymKey('/', '/', '／'),
  new SymKey(':', ':', '：'),
  new SymKey(';', ';', '；'),
  new SymKey('(', '(', '（'),
  new SymKey(')', ')', '）'),
  new SymKey('_', '_', '＿'),
  new SymKey('$', '$', '￥'),
  new SymKey('&', '&', '＆'),
  new SymKey('""', '""', '“”')
];

/** 英文符号第二行（剩下的字符 + 补几个额外符号） */
const SYM_EN_KEYS_ROW2: SymKey[] = [
  new SymKey('~', '~', '～'),
  new SymKey('…', '…', '……'),
  new SymKey('@', '@', '＠'),
  new SymKey('?', '?', '？'),
  new SymKey('!', '!', '！'),
  new SymKey("''", "''", '‘’'),
  new SymKey('+', '+', '＋'),
  new SymKey('=', '=', '＝'),
  new SymKey('*', '*', '＊')
];

/** 符号键 → KeyDef：点按 SYM 原文上屏；两字符的成对符走 PAIR（上屏一对、光标退一格）；
 *  长按气泡只有一个候选 = 对面的全 / 半角字符（中文行长按出英文半角，英文行长按出中文全角） */
function symKeyRow(keys: SymKey[]): KeyDef[] {
  return keys.map((s: SymKey): KeyDef => {
    const k = KeyDef.flex(s.data.length > 1 ? KeyAct.PAIR : KeyAct.SYM, s.data, s.label,
      KeyStyle.NORMAL, 1, 1.1);
    k.choices = [s.alt];
    return k;
  });
}

/** 26 键符号键盘四行（布局不变，换中英字符集）：数字 / 标点行 / 长标点行 + ⌫ / 底行。
 *  点按原文上屏（看到的字符就是输出的字符）；中文行长按气泡出半角（英文字符），
 *  英文行长按气泡出全角（中文字符）；引号是成对键（一次上屏一对、光标落中间）。 */
export function symbolPadRows(chinese: boolean): KeyDef[][] {
  const rows: KeyDef[][] = [];
  rows.push(symRow(SYM_DIGITS));
  rows.push(symKeyRow(chinese ? SYM_ZH_KEYS_ROW1 : SYM_EN_KEYS_ROW1));

  const third = symKeyRow(chinese ? SYM_ZH_KEYS_ROW2 : SYM_EN_KEYS_ROW2);
  const del = KeyDef.fixed(KeyAct.BACKSPACE, '', '', KeyStyle.FN, 44);
  del.icon = $r('sys.symbol.delete_left');
  third.push(del);
  rows.push(third);

  const enterKey = KeyDef.fixed(KeyAct.ENTER, '', '', KeyStyle.ENTER, 56);
  enterKey.icon = $r('sys.symbol.return_down_left');
  rows.push([
    KeyDef.fixed(KeyAct.BACK_PANEL, '', '返回', KeyStyle.FN, 44, 0.78),
    KeyDef.fixed(KeyAct.MORE_SYMBOL, '', '更多', KeyStyle.FN, 44, 0.78),
    KeyDef.flex(KeyAct.SPACE, '', '空格', KeyStyle.NORMAL, 1, 0.82),
    KeyDef.fixed(KeyAct.CHINESE, '', '', KeyStyle.FN, 42),
    enterKey
  ]);
  return rows;
}

// ---------- 数字九宫格（「123」键直达，键位对齐安卓 numbers()） ----------

/** 数字键盘左列符号：跟九宫格拼音列同一个位置的竖列，可以上下滑 */
const NUMBER_SIDE: string[] = ['%', '/', '-', '+', '=', '*', ',', ':', '(', ')', '#', '$'];

export function numberLeftCol(): KeyDef[] {
  return NUMBER_SIDE.map((s: string): KeyDef => KeyDef.flex(KeyAct.SYM, s, s, KeyStyle.FN, 1));
}

/** 中间 3×3：1–9（0 在底行，与安卓一致） */
export function numberGridRows(): KeyDef[][] {
  const rows: KeyDef[][] = [];
  for (let r = 0; r < 3; r++) {
    const row: KeyDef[] = [];
    for (let c = 0; c < 3; c++) {
      const n: string = String(r * 3 + c + 1);
      row.push(KeyDef.flex(KeyAct.SYM, n, n, KeyStyle.NORMAL, 1, 0.95));
    }
    rows.push(row);
  }
  return rows;
}

/** 右列：删除 / 小数点 / @ */
export function numberRightCol(): KeyDef[] {
  const del = KeyDef.flex(KeyAct.BACKSPACE, '', '', KeyStyle.FN, 1);
  del.icon = $r('sys.symbol.delete_left');
  return [
    del,
    KeyDef.flex(KeyAct.SYM, '.', '.', KeyStyle.NORMAL, 1),
    KeyDef.flex(KeyAct.SYM, '@', '@', KeyStyle.NORMAL, 1)
  ];
}

/** 数字键盘底行：符 / 返回 / 0 / 空格 / ⏎；返回与 0、空格同为弹性等宽 */
export function numberBottomRow(): KeyDef[] {
  const enterKey = KeyDef.fixed(KeyAct.ENTER, '', '', KeyStyle.ENTER, 56);
  enterKey.icon = $r('sys.symbol.return_down_left');
  return [
    KeyDef.fixed(KeyAct.SYMBOL, '', '符', KeyStyle.FN, 44, 0.8),
    KeyDef.flex(KeyAct.BACK_PANEL, '', '返回', KeyStyle.FN, 1, 0.78),
    KeyDef.flex(KeyAct.SYM, '0', '0', KeyStyle.NORMAL, 1, 0.95),
    KeyDef.flex(KeyAct.SPACE, '', '空格', KeyStyle.NORMAL, 1, 0.82),
    enterKey
  ];
}
