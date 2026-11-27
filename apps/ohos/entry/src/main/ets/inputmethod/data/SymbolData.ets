/**
 * 面板目录数据：符号与表情的分类条目都来自 Core（`panelCatalog` 出口，编在内核里的目录），
 * 与其它设备完全一致；不再用 rawfile 手工副本。第一次取是同步调用（出口很快，目录是常量表）。
 * 「常用」分类按 `panelCommon`（用户使用记录）在每次打开面板时刷新，用过的排前面。
 * 内核目录取不到时退回内置兜底，保证面板不空。
 */
import { ImeEngine } from '../model/ImeEngine';

export class SymCategory {
  public name: string = '';
  public items: string[] = [];

  constructor(name: string, items: string[]) {
    this.name = name;
    this.items = items;
  }
}

interface RawSection {
  group: string;
  name: string;
  items: string[];
}

/** 兜底分类：目录取不到（内核没装好）时用 */
const FALLBACK_SYMBOLS: SymCategory[] = [
  new SymCategory('常用', [',', '。', '!', '?', ';', ':', '、', '.', '“', '”', '‘', '’']),
  new SymCategory('中文标点', ['，', '。', '、', '；', '：', '？', '！', '“', '”', '‘', '’', '（',
    '）', '【', '】', '《', '》', '～']),
  new SymCategory('英文标点', [',', '.', ';', ':', '?', '!', '(', ')', '[', ']', '{', '}',
    '@', '#', '$', '%', '&', '*', '/', '\\']),
  new SymCategory('数学', ['＋', '－', '×', '÷', '＝', '≠', '＜', '＞', '≤', '≥', '≈', '±',
    '√', '∑', '∞', 'π', '°', '℃'])
];

const FALLBACK_EMOJI: SymCategory[] = [
  new SymCategory('常用', ['😀', '😂', '🥰', '😍', '😭', '😅', '👍', '🙏', '🎉', '❤️', '🤝', '👌'])
];

let sections: RawSection[] = [];
let loaded = false;

/** 读一次目录（同步）；成功后 symbolCategories / emojiCategories 都有数据 */
export function loadPanelCatalog(): boolean {
  if (loaded) {
    return true;
  }
  const raw = ImeEngine.panelCatalog();
  if (raw === null || !Array.isArray(raw)) {
    return false;
  }
  sections = raw as RawSection[];
  loaded = sections.length > 0;
  return loaded;
}

/** 取一组的分类（`group` 是「符号」或「表情」）；目录没加载好时给兜底 */
export function panelCategories(group: string): SymCategory[] {
  if (!loaded) {
    return group === '符号' ? FALLBACK_SYMBOLS : FALLBACK_EMOJI;
  }
  const out: SymCategory[] = [];
  for (const section of sections) {
    if (section.group === group) {
      out.push(new SymCategory(section.name, section.items.slice()));
    }
  }
  return out;
}

/** 符号面板的分类 */
export function symbolCategories(): SymCategory[] {
  return panelCategories('符号');
}

/** 表情面板 Emoji 页的分类（颜文字单独一页） */
export function emojiCategories(): SymCategory[] {
  return panelCategories('表情').filter((c: SymCategory): boolean =>
    c.name !== '颜文字' && c.items.length > 0 && isEmoji(c.items[0]));
}

/** 表情面板颜文字页的条目 */
export function kaomojiItems(): string[] {
  const hit = panelCategories('表情').find((c: SymCategory): boolean =>
    c.name === '颜文字' || (c.items.length > 0 && !isEmoji(c.items[0])));
  return hit === undefined ? [] : hit.items;
}

/** 粗判一个条目是不是 emoji：首字符在 emoji 区段（颜文字由标点符号组成） */
function isEmoji(item: string): boolean {
  const code = item.codePointAt(0) ?? 0;
  return code >= 0x1F000 || (code >= 0x2600 && code <= 0x27BF) ||
    (code >= 0x2190 && code <= 0x21FF && item.length > 1 && item.codePointAt(0)! >= 0x1F000);
}

/** 「常用」该显示的条目（用过的在前），打开面板时刷新；记录为空时返回空数组（面板不显示常用页） */
export function panelCommon(group: string): string[] {
  return ImeEngine.panelCommon(group);
}

/** 面板里点了一格，记一次使用 */
export function recordPanelUse(item: string): void {
  ImeEngine.recordPanelUse(item);
}

/**
 * 面板打开时的分类表：Core 目录自带「常用」分类（使用记录排序），这里用它自己的那份，
 * 使用记录非空时排在最前；表情组滤掉颜文字（它单独一页）与非 emoji 的分类。
 */
export function categoriesWithCommon(group: string): SymCategory[] {
  let base = panelCategories(group);
  if (group === GROUP_EMOJI) {
    base = base.filter((c: SymCategory): boolean =>
      c.name !== '颜文字' && c.items.length > 0 && isEmoji(c.items[0]));
  }
  const rest = base.filter((c: SymCategory): boolean => c.name !== '常用');
  const common = panelCommon(group);
  if (common.length === 0) {
    return rest;
  }
  return [new SymCategory('常用', common)].concat(rest);
}

/** 保持引用：分组名常量放这里给两个面板共用 */
export const GROUP_SYMBOLS = '符号';
export const GROUP_EMOJI = '表情';
