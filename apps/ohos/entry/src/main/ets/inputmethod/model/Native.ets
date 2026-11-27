/**
 * Rust 内核的 ArkTS 封装：`libentry.so`（napi_init.cpp）包着 `libqingjian_ohos.so` 的 C ABI。
 * 约定同安卓：句柄只在主线程用；内核已拦 panic，失败返回 undefined，这里转成 null。
 * Frame JSON 字段与安卓共用（qingjian-shell 的 frame 模块）。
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
  single_chars: boolean;
}

/** 内核返回 undefined（panic 或句柄失效）时给 null */
function parseFrame(json: string | undefined): NativeFrame | null {
  if (json === undefined) {
    return null;
  }
  return JSON.parse(json) as NativeFrame;
}

export class Native {
  /** 内核版本号，冒烟用：`.so` 加载成功就能拿到 */
  public static version(): string {
    return native.version();
  }

  /** 建会话：随包数据目录 + 学习数据目录；失败返回 0（引擎没装好，字母原样上屏） */
  public static create(dataDir: string, userDir: string): number {
    return native.create(dataDir, userDir);
  }

  public static destroy(handle: number): void {
    native.destroy(handle);
  }

  /** 敲一个字符，返回操作后的一帧 */
  public static push(handle: number, key: string): NativeFrame | null {
    return parseFrame(native.push(handle, key));
  }

  public static backspace(handle: number, repeat: boolean): NativeFrame | null {
    return parseFrame(native.backspace(handle, repeat));
  }

  /** 选中上一帧的第 index 个候选 */
  public static select(handle: number, index: number): NativeFrame | null {
    return parseFrame(native.select(handle, index));
  }

  /** 空格：有候选选首选，没有原样上屏 */
  public static space(handle: number): NativeFrame | null {
    return parseFrame(native.space(handle));
  }

  /** 回车：敲的字母原样上屏 */
  public static commitRaw(handle: number): NativeFrame | null {
    return parseFrame(native.commitRaw(handle));
  }

  /** 清空组句（重输键） */
  public static clear(handle: number): NativeFrame | null {
    return parseFrame(native.clear(handle));
  }

  /** 输入框换了或键盘收起：丢组句、断上文、学习数据落盘 */
  public static reset(handle: number): NativeFrame | null {
    return parseFrame(native.reset(handle));
  }
}
