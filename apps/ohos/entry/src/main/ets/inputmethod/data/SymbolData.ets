/**
 * 符号面板数据：分类与条目跟 Core 的面板目录同源——`crates/qingjian-core/data/panel/catalog.tsv`
 * 原样打进 `rawfile/panel/catalog.tsv`，第一次打开面板时读一次，之后常驻内存。
 * 这样鸿蒙端和其它设备的符号分类、顺序、条目完全一致（24 类，5297 个）。
 * 读不到时退回下面这份内置兜底，保证面板不空。
 */
import { common } from '@kit.AbilityKit';
import { util } from '@kit.ArkTS';

export class SymCategory {
  public name: string = '';
  public symbols: string[] = [];

  constructor(name: string, symbols: string[]) {
    this.name = name;
    this.symbols = symbols;
  }
}

/** 兜底分类：catalog 读不到（没打包 / 权限异常）时用 */
const FALLBACK: SymCategory[] = [
  new SymCategory('常用', [
    ',', '。', '!', '?', ';', ':',
    '、', '.', '“', '”', '‘', '’',
    '(', ')', '【', '】', '《', '》',
    '〈', '〉', '「', '」', '『', '』'
  ]),
  new SymCategory('中文标点', [
    '，', '。', '、', '；', '：', '？',
    '！', '“', '”', '‘', '’', '（',
    '）', '【', '】', '《', '》', '〈',
    '〉', '「', '」', '『', '』', '～'
  ]),
  new SymCategory('英文标点', [
    ',', '.', ';', ':', '?', '!',
    '(', ')', '[', ']', '{', '}',
    '@', '#', '$', '%', '^', '&',
    '*', '_', '=', '|', '/', '\\'
  ]),
  new SymCategory('数学', [
    '＋', '－', '×', '÷', '＝', '≠',
    '＜', '＞', '≤', '≥', '≈', '±',
    '√', '∑', '∫', '∞', 'π', '°',
    '′', '″', '℃', '‰', '％', '§'
  ])
];

/** catalog.tsv 里符号那一组的分组名 */
const GROUP: string = '符号';
/** rawfile 路径 */
const FILE: string = 'panel/catalog.tsv';

let cats: SymCategory[] = FALLBACK;
let loaded: boolean = false;
let loading: Promise<boolean> | undefined = undefined;

/** 当前分类表（同步读；没加载完就是兜底那份） */
export function symbolCategories(): SymCategory[] {
  return cats;
}

export function symbolCatalogLoaded(): boolean {
  return loaded;
}

/** 读一次面板目录；已加载或正在加载时直接复用 */
export function loadSymbolCatalog(ctx: common.Context): Promise<boolean> {
  if (loaded) {
    return Promise.resolve(true);
  }
  if (loading !== undefined) {
    return loading;
  }
  loading = ctx.resourceManager.getRawFileContent(FILE).then((data: Uint8Array): boolean => {
    const text = util.TextDecoder.create('utf-8').decodeToString(data);
    const parsed = parseCatalog(text);
    if (parsed.length > 0) {
      cats = parsed;
      loaded = true;
    }
    return loaded;
  }).catch((): boolean => {
    return false;
  });
  return loading;
}

/** `分组\t分类\t条目\t名字` 逐行解析，只取符号那一组；行序就是分类顺序 */
function parseCatalog(text: string): SymCategory[] {
  const out: SymCategory[] = [];
  const lines = text.split('\n');
  for (let i = 0; i < lines.length; i++) {
    let line = lines[i];
    if (line.length === 0) {
      continue;
    }
    if (line.charAt(line.length - 1) === '\r') {
      line = line.substring(0, line.length - 1);
    }
    const fields = line.split('\t');
    if (fields.length < 3 || fields[0] !== GROUP) {
      continue;
    }
    const name = fields[1];
    const item = fields[2];
    if (name.length === 0 || item.length === 0) {
      continue;
    }
    let last = out.length > 0 ? out[out.length - 1] : undefined;
    if (last === undefined || last.name !== name) {
      last = new SymCategory(name, []);
      out.push(last);
    }
    last.symbols.push(item);
  }
  return out;
}
