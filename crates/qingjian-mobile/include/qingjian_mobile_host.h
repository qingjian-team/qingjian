#ifndef QINGJIAN_MOBILE_HOST_H
#define QINGJIAN_MOBILE_HOST_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

void qj_host_string_free(char *ptr);

/* 火山引擎流式语音识别 */
char *qj_host_voice_test(const char *api_key, const char *resource_id);
uint8_t qj_host_voice_start(const char *api_key, const char *resource_id, uint32_t sample_rate);
void qj_host_voice_feed(const int16_t *pcm, size_t len);
void qj_host_voice_finish(void);
void qj_host_voice_cancel(void);
char *qj_host_voice_poll(void);

/* 局域网剪贴板同步（SPAKE2 + Noise XX） */
char *qj_host_clipboard_sync_default_name(const char *user_dir, uint8_t chinese);
uint8_t qj_host_clipboard_sync_start(
    const char *user_dir,
    const char *name,
    const char *model,
    uint32_t limit
);
void qj_host_clipboard_sync_stop(void);
char *qj_host_clipboard_sync_info(void);
void qj_host_clipboard_sync_found(
    const char *device_id,
    const char *name,
    const char *model,
    const char *address
);
void qj_host_clipboard_sync_gone(const char *device_id);
void qj_host_clipboard_sync_changed(void);
char *qj_host_clipboard_sync_poll(uint32_t timeout_ms);
char *qj_host_clipboard_sync_devices(void);
void qj_host_clipboard_sync_watch(uint8_t watching);
char *qj_host_clipboard_sync_begin_pairing(void);
void qj_host_clipboard_sync_cancel_pairing(void);
uint8_t qj_host_clipboard_sync_join(const char *address, const char *code);
void qj_host_clipboard_sync_unpair(const char *device_id);

/* 词库 / 下载 / 生词本 / 统计 / 学习数据管理 */
char *qj_host_dictionaries_json(
    const char *data_dir,
    const char *user_dir,
    const char *request_json
);
char *qj_host_schemes_json(
    const char *data_dir,
    const char *user_dir,
    const char *request_json
);
char *qj_host_downloads_json(const char *user_dir, const char *request_json);
char *qj_host_vocabulary_json(
    const char *data_dir,
    const char *user_dir,
    const char *request_json
);
char *qj_host_stats_detail_json(
    const char *data_dir,
    const char *user_dir,
    const char *language
);
char *qj_host_learning_export_files_json(const char *user_dir);
uint32_t qj_host_clear_learning(const char *user_dir, uint8_t habits, uint8_t vocabulary);
char *qj_host_themes_json(uint8_t dark);
uint8_t qj_host_has_glossary(const char *data_dir, const char *user_dir, const char *language);

#ifdef __cplusplus
}
#endif

#endif /* QINGJIAN_MOBILE_HOST_H */
