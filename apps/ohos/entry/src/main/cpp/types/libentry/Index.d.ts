// libentry.so（napi_init.cpp）的出口；实现是 C ABI 包着 libqingjian_ohos.so 的 qingjian Rust 内核。
// 会话出口返回 Frame JSON 字符串（字段同安卓 qingjian-shell frame::Frame），失败返回 undefined。
// 候选条位图：renderStrip 出 StripMeta JSON，copyStrip 把预乘 RGBA 拷进壳备好的 ArrayBuffer。

export const version: () => string;
export const create: (dataDir: string, userDir: string) => number;
export const destroy: (handle: number) => void;
export const push: (handle: number, key: string) => string | undefined;
export const backspace: (handle: number, repeat: boolean) => string | undefined;
export const select: (handle: number, index: number) => string | undefined;
export const selectTranslation: (handle: number, index: number, sense: number) => string | undefined;
export const forget: (handle: number, index: number) => string | undefined;
export const toggleSingleChars: (handle: number) => string | undefined;
export const moveCaret: (handle: number, index: number) => string | undefined;
export const space: (handle: number) => string | undefined;
export const commitRaw: (handle: number) => string | undefined;
export const cleared: (handle: number, text: string) => string | undefined;
export const clear: (handle: number) => string | undefined;
export const reset: (handle: number) => string | undefined;
export const setNineKey: (handle: number, on: boolean) => string | undefined;
export const setTraditional: (handle: number, on: boolean) => string | undefined;
export const hasOffer: (handle: number) => boolean;
export const hasFollowUps: (handle: number) => boolean;
export const setAppearance: (handle: number, theme: string, textScale: number) => void;
export const renderStrip: (handle: number, highlighted: number, scale: number,
  dark: boolean, visibleWidth: number) => string | undefined;
export const copyStrip: (handle: number, buffer: ArrayBuffer) => boolean;
export const keyboardPalette: (theme: string, dark: boolean) => string | undefined;

// ---------- M3：方案、选项、手势 ----------
export const setOptions: (handle: number, options: string) => string | undefined;
export const pin: (handle: number, alternative: string) => string | undefined;
export const complete: (handle: number, beforeCursor: string) => string | undefined;
export const setEnglishMode: (handle: number, on: boolean) => string | undefined;
export const setZhuyin: (handle: number, on: boolean) => string | undefined;
export const setShuangpin: (handle: number, scheme: string, rawPreedit: boolean) => string | undefined;
export const setWubi: (handle: number, on: boolean, mixed: boolean) => string | undefined;
export const setJapanese: (handle: number, on: boolean) => string | undefined;
export const punctuate: (handle: number, codepoint: number) => string | undefined;
export const pairPunctuation: (handle: number, text: string, english: boolean) => string | undefined;
export const pairBackspace: (handle: number) => string | undefined;
export const setPrivate: (handle: number, privateInput: boolean) => void;
export const swipe: (handle: number, input: string) => string | undefined;
export const decodeSwipe: (handle: number, input: string) => string | undefined;
export const setContacts: (handle: number, contacts: string, details: boolean) => number;
export const expressionChar: (codepoint: number) => number;
export const mayEndCalculation: (codepoint: number) => boolean;

// ---------- M4：面板、剪贴板、常用语 ----------
export const panelCatalog: () => string | undefined;
export const skinTones: (text: string) => string | undefined;
export const panelCommon: (userDir: string, group: string) => string | undefined;
export const recordPanelUse: (userDir: string, item: string) => void;
export const clipboard: (userDir: string, request: string, max: number) => string | undefined;
export const phrases: (userDir: string, request: string) => string | undefined;
export const phraseRules: () => string | undefined;
export const textPieces: (handle: number, text: string) => string | undefined;
export const reloadPhrases: (handle: number, userDir: string) => void;
export const codeView: (text: string) => string | undefined;

// ---------- M5：store ----------
export const usageStats: (userDir: string) => string | undefined;
export const statsDetail: (dataDir: string, userDir: string, language: string) => string | undefined;
export const vocabulary: (dataDir: string, userDir: string, request: string) => string | undefined;
export const dictionaries: (dataDir: string, userDir: string, request: string) => string | undefined;
export const learningFiles: (userDir: string) => string | undefined;
export const clearLearning: (userDir: string, habits: boolean, vocabulary: boolean) => number;
export const settingChoices: () => string | undefined;
export const shuangpinChoices: () => string | undefined;
export const shuangpinKeycaps: (scheme: string) => string | undefined;
export const themes: () => string | undefined;

// ---------- M6：云端与语音 ----------
export const setCloud: (handle: number, settings: string | undefined | null) => boolean;
export const setGlossFill: (handle: number, settings: string | undefined | null) => boolean;
export const translate: (handle: number, text: string) => boolean;
export const pollTranslation: (handle: number) => string | undefined;
export const cancelTranslation: (handle: number) => void;
export const setMetered: (handle: number, metered: boolean) => void;
export const cloudTest: (settings: string) => string | undefined;
export const setSurrounding: (handle: number, before: string, after: string) => void;
export const pollPrediction: (handle: number) => string | undefined;
export const createTranslation: (dataDir: string, userDir: string, language: string) => number;
export const commitVoice: (handle: number, text: string) => string | undefined;
export const voiceAvailable: (handle: number) => boolean;
export const voiceStart: (handle: number, sampleRate: number) => void;
export const voiceFeed: (handle: number, samples: ArrayBuffer) => void;
export const voiceFinish: (handle: number) => void;
export const voiceCancel: (handle: number) => void;
export const pollVoice: (handle: number) => string | undefined;
export const setVoice: (handle: number, settings: string | undefined | null) => void;
export const voiceTest: (settings: string) => string | undefined;

// ---------- M7：手写识别 ----------
export const handwriteAvailable: (handle: number) => boolean;
export const handwriteLoad: (handle: number, modelDir: string) => boolean;
export const handwriteRecognize: (handle: number, strokes: string) => string | undefined;
export const handwriteClear: (handle: number) => string | undefined;
