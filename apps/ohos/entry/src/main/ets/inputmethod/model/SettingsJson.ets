/**
 * 壳 ↔ 内核（store / 云端出口）之间的 JSON 字面量类型：ArkTS 不允许没有类型声明的
 * 对象字面量（arkts-no-untyped-obj-literals），发请求、拼配置都先在这里声明接口。
 * 字段名与内核（qingjian-shell）的 serde 结构一致。
 */

/** InputOptions（字段名同 PC 配置，qingjian-shell options.rs） */
export interface InputOptionsJson {
  fuzzy: string[];
  full_width_punctuation: boolean;
  pair_punctuation: boolean;
  english_pair_punctuation: boolean;
  blocked: string[];
  english_in_chinese: boolean;
  chinese_first: boolean;
  learning_language: string;
  traditional_variant: string;
  learning: boolean;
  hold_selections: boolean;
  spelling_correction: boolean;
  follow_ups: boolean;
  domains: string[];
  emoji: number;
  kaomoji: number;
  symbols: number;
}

/** 剪贴板请求（ClipboardRequest，op 区分） */
export interface ClipRequestJson {
  op: string;
  text?: string;
  index?: number;
  from?: string;
}

/** 常用语请求（PhraseRequest，op 区分） */
export interface PhraseRequestJson {
  op: string;
  text?: string;
  group?: string;
  code?: string;
  index?: number;
}

/** 生词本请求（VocabularyRequest / change 同一份） */
export interface VocabularyRequestJson {
  language: string;
  search?: string;
  filter?: number;
  level?: string;
  text?: string;
  change?: string;
}

/** 词库页请求（DictionaryRequest：列出 / 导入 / 删除） */
export interface DictRequestJson {
  op?: string;
  import?: string;
  remove?: string;
}

/** 云端配置（CloudSettings，密钥是解出来的明文，只在这一瞬间的 JSON 里） */
export interface CloudCfg {
  base_url: string;
  model: string;
  api_key: string;
  predict: boolean;
}

/** 语音识别配置（VoiceSettings） */
export interface VoiceCfg {
  provider: string;
  api_key: string;
  resource_id: string;
}

/** 通讯录条目（Contact：名字 + 电话邮箱明细；鸿蒙侧只给名字） */
export interface ContactJson {
  name: string;
  details: string[];
}

/** 同步清单（共享沙箱里的 manifest.json） */
export interface ManifestJson {
  last_message: string;
  time: number;
}
