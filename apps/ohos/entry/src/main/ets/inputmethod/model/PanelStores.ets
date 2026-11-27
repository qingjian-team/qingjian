/**
 * 剪贴板历史与常用语的落盘（M4）：qingjian-learning 的 `clipboard.jsonl` 与 `phrases.json`，
 * 经内核 `clipboard` / `phrases` 出口读写（列表与操作都在内核，壳只发请求、拿回整份列表）。
 * 常用语改过之后调 `reloadPhrases` 重挂带输入码的短语（打输入码直接出）。
 * 内核没装好（store 返回 null）时保留 AppStorage 现状，面板照常可用。
 */
import { ClipItem, ImeState, PhraseItem } from './ImeState';
import { ImeEngine } from './ImeEngine';
import { ImePrefs } from './ImePrefs';
import { ClipRequestJson, PhraseRequestJson } from './SettingsJson';
import { jNum, jStr } from './Json';

/** 内核回的剪贴板条目（text + image?；图片条目 text 为空，这里不收） */
interface StoreClip {
  text: string;
  image?: string | null;
}

/** 内核回的常用语整页 */
interface StorePhrase {
  text: string;
  group: string;
  code: string;
}

export class ClipboardStore {
  /** 读整份历史进 AppStorage（打开面板、引擎装好时调）。列表是顶层数组 [{text, image?}] */
  public static reload(): void {
    const request: ClipRequestJson = { op: 'list' };
    const raw = ImeEngine.clipboard(request, ImePrefs.clipboardLimit());
    if (raw === null || !Array.isArray(raw)) {
      return;
    }
    const clips: ClipItem[] = [];
    for (const item of raw as StoreClip[]) {
      // Rust 的 Option<String> 序列化成 null（不是 undefined），文字条目要把 null 也算进去
      if ((item.image === undefined || item.image === null) && item.text.length > 0) {
        clips.push(new ClipItem(item.text, Date.now()));
      }
    }
    AppStorage.setOrCreate<ClipItem[]>(ImeState.CLIPS, clips);
  }

  /** 系统剪贴板新复制了一段：并进历史（同文置顶）；内核没装好时退回内存列表 */
  public static add(text: string): void {
    const request: ClipRequestJson = { op: 'add', text: text };
    const raw = ImeEngine.clipboard(request, ImePrefs.clipboardLimit());
    if (raw === null) {
      const list = (AppStorage.get<ClipItem[]>(ImeState.CLIPS) ?? []).slice();
      const idx = list.findIndex((c: ClipItem): boolean => c.text === text);
      if (idx >= 0) {
        list.splice(idx, 1);
      }
      list.unshift(new ClipItem(text, Date.now()));
      AppStorage.setOrCreate<ClipItem[]>(ImeState.CLIPS, list.slice(0, ImePrefs.clipboardLimit()));
      return;
    }
    ClipboardStore.reload();
  }

  public static remove(index: number): void {
    const request: ClipRequestJson = { op: 'remove', index: index };
    const raw = ImeEngine.clipboard(request, ImePrefs.clipboardLimit());
    if (raw !== null) {
      ClipboardStore.reload();
    }
  }

  /** 「编辑」：把原文是 from 的那条改掉，改完挪到最前 */
  public static edit(index: number, from: string, text: string): void {
    const request: ClipRequestJson = { op: 'edit', index: index, from: from, text: text };
    const raw = ImeEngine.clipboard(request, ImePrefs.clipboardLimit());
    if (raw !== null) {
      ClipboardStore.reload();
    }
  }

  public static clear(): void {
    const request: ClipRequestJson = { op: 'clear' };
    const raw = ImeEngine.clipboard(request, ImePrefs.clipboardLimit());
    if (raw !== null) {
      ClipboardStore.reload();
    } else {
      AppStorage.setOrCreate<ClipItem[]>(ImeState.CLIPS, []);
    }
    AppStorage.setOrCreate(ImeState.CLIP_OPEN, -1);
  }
}

export class PhraseStore {
  /** 读整份常用语进 AppStorage */
  public static reload(): void {
    const request: PhraseRequestJson = { op: 'list' };
    const raw = ImeEngine.phrases(request);
    if (raw === null) {
      return;
    }
    const page = raw as Record<string, object>;
    const phrases = page['phrases'];
    const items: PhraseItem[] = [];
    if (Array.isArray(phrases)) {
      for (const phrase of phrases as StorePhrase[]) {
        items.push(new PhraseItem(phrase.text, phrase.code, phrase.group));
      }
    }
    AppStorage.setOrCreate<PhraseItem[]>(ImeState.PHRASES, items);
    ImeEngine.reloadPhrases();
  }

  /** 加一条；code 非空时挂输入码（打输入码直接出） */
  public static add(text: string, code: string, group: string): void {
    const request: PhraseRequestJson = { op: 'add', text: text, group: group, code: code };
    const raw = ImeEngine.phrases(request);
    if (raw !== null) {
      PhraseStore.reload();
    }
  }

  public static update(index: number, text: string, code: string, group: string): void {
    const request: PhraseRequestJson = {
      op: 'update', index: index, text: text, group: group, code: code
    };
    const raw = ImeEngine.phrases(request);
    if (raw !== null) {
      PhraseStore.reload();
    }
  }

  public static remove(index: number): void {
    const request: PhraseRequestJson = { op: 'remove', index: index };
    const raw = ImeEngine.phrases(request);
    if (raw !== null) {
      PhraseStore.reload();
    }
  }

  /** 移到最前 */
  public static top(index: number): void {
    const request: PhraseRequestJson = { op: 'top', index: index };
    const raw = ImeEngine.phrases(request);
    if (raw !== null) {
      PhraseStore.reload();
    }
  }

  /** 编辑框的缺省分组与输入码长度（PhraseRules：{default_group, code_length}） */
  public static rules(): PhraseRulesUi {
    const raw = ImeEngine.phraseRules();
    if (raw !== null) {
      const rules = raw as Record<string, object>;
      const rulesUi: PhraseRulesUi = {
        group: jStr(rules['default_group'], '默认'),
        codeLength: jNum(rules['code_length'], 32)
      };
      return rulesUi;
    }
    const fallback: PhraseRulesUi = { group: '默认', codeLength: 32 };
    return fallback;
  }
}

/** 常用语编辑框的规则（给 UI 用的两个字段） */
export interface PhraseRulesUi {
  group: string;
  codeLength: number;
}
