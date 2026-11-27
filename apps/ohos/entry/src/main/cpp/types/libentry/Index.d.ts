// libentry.so（napi_init.cpp）的出口；实现是 C ABI 包着 libqingjian_ohos.so 的 qingjian Rust 内核。
// 会话出口返回 Frame JSON 字符串（字段同安卓 qingjian-shell frame::Frame），失败返回 undefined。

export const version: () => string;
export const create: (dataDir: string, userDir: string) => number;
export const destroy: (handle: number) => void;
export const push: (handle: number, key: string) => string | undefined;
export const backspace: (handle: number, repeat: boolean) => string | undefined;
export const select: (handle: number, index: number) => string | undefined;
export const space: (handle: number) => string | undefined;
export const commitRaw: (handle: number) => string | undefined;
export const clear: (handle: number) => string | undefined;
export const reset: (handle: number) => string | undefined;
