/**
 * 双拼键印（M3）：进双拼方案时从内核取当前方案的声韵母表（`shuangpinKeycaps` 出口），
 * 26 键键盘在每个字母键上印出翘舌声母（键上方）与韵母（键下方）。
 * 键印是 `{key: "q", initial: "zh"? , finals: ["iu"]}` 数组的 JSON，这里摊成
 * `字母 → [initial, finals]` 的 JSON 放 AppStorage，KeyCap 直接读。
 */
import { ImeEngine } from './ImeEngine';
import { ImePrefs } from './ImePrefs';
import { ImeState } from './ImeState';

/** 单个键的印：initial 是键上方的翘舌声母，finals 是键下方的韵母（可空） */
export interface SpCap {
  initial: string;
  finals: string;
}

interface RawKeycap {
  key: string;
  initial: string;
  finals: string[];
}

export class ShuangpinKeys {
  /** 当前方案的键印表（字母小写 → 印）；非双拼方案是空表 */
  private static cache: Record<string, SpCap> = {};

  /** 按当前方案刷新键印（切方案、引擎装好时调） */
  public static refresh(): void {
    const caps: Record<string, SpCap> = {};
    const raw = ImeEngine.shuangpinKeycaps(ImePrefs.shuangpinScheme());
    if (raw !== null && Array.isArray(raw)) {
      for (const item of raw as RawKeycap[]) {
        const key = (item.key ?? '').toLowerCase();
        if (key.length === 1) {
          caps[key] = { initial: item.initial ?? '', finals: (item.finals ?? []).join(' ') };
        }
      }
    }
    ShuangpinKeys.cache = caps;
    AppStorage.setOrCreate(ImeState.SP_CAPS, JSON.stringify(caps));
  }

  /** KeyCap 用：从 AppStorage 的 JSON 读键印（解析失败返回空表） */
  public static of(json: string, letter: string): SpCap | undefined {
    if (json.length === 0) {
      return undefined;
    }
    try {
      const caps = JSON.parse(json) as Record<string, SpCap>;
      return caps[letter.toLowerCase()];
    } catch (err) {
      return undefined;
    }
  }
}
