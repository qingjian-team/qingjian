#ifndef QJ_TRANSLATION_BRIDGE_H
#define QJ_TRANSLATION_BRIDGE_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/// 进程级能力：macOS 15+ 且 Translation 框架可用时返回 1。低版本恒为 0，调用方应完全不碰其余 API。
int qj_tr_available(void);

/// 异步预取一对语言的状态到缓存（不阻塞）。装配本地 provider 时先为每个目标语言调一次。
void qj_tr_prefetch_status(const char *source, const char *target);

/// 语言包状态（读缓存，未查过返回 3）：0 = installed，1 = supported（未下载），2 = unsupported。
/// source / target 是 ISO 639-1 码（zh / en / ja / es / vi / de）。
int qj_tr_language_status(const char *source, const char *target);

/// 异步翻译。text 为 UTF-8；source / target 为 ISO 639-1 码，source 必须显式（传空串会失败）。
/// 结果与错误都通过 callback 返回：成功时 text 非空、error 为空；失败时 text 为空、error 非空。
/// callback 在后台队列触发；两个字符串由桥分配，调用方用 qj_tr_free 释放。
/// sequence 原样回传，供调用方匹配请求。
typedef void (*qj_tr_callback)(uint64_t sequence, const char *text, const char *error, void *context);
void qj_tr_translate(uint64_t sequence,
                     const char *text,
                     const char *source,
                     const char *target,
                     qj_tr_callback callback,
                     void *context);

/// 释放桥分配的字符串。
void qj_tr_free(const char *s);

#ifdef __cplusplus
}
#endif

#endif
