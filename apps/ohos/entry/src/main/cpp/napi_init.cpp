// qingjian Rust 内核的 NAPI 封装：把 libqingjian_ohos.so 的 C ABI（apps/ohos/core/src/out.rs）
// 包成 ArkTS 可调的出口。约定与安卓一致：句柄只在主线程用；Rust 侧已拦 panic，失败返回 null，
// 这里转成 undefined，壳当空帧处理；Rust 返回的字符串用完由 qj_free 归还。

#include "napi/native_api.h"

#include <cstdint>
#include <string>

extern "C" {
const char *qj_version();
int64_t qj_create(const char *data_dir, const char *user_dir);
void qj_destroy(int64_t handle);
char *qj_push(int64_t handle, const char *key);
char *qj_backspace(int64_t handle, int repeat);
char *qj_select(int64_t handle, int64_t index);
char *qj_space(int64_t handle);
char *qj_commit_raw(int64_t handle);
char *qj_clear(int64_t handle);
char *qj_reset(int64_t handle);
void qj_free(char *ptr);
}

namespace {

// 把 Rust 返回的 JSON 字符串转成 JS 字符串并归还内存；null 转成 undefined。
napi_value MakeFrame(napi_env env, char *json) {
    napi_value result;
    if (json == nullptr) {
        napi_get_undefined(env, &result);
        return result;
    }
    napi_create_string_utf8(env, json, NAPI_AUTO_LENGTH, &result);
    qj_free(json);
    return result;
}

napi_value GetVersion(napi_env env, napi_callback_info info) {
    (void)info;
    napi_value result;
    napi_create_string_utf8(env, qj_version(), NAPI_AUTO_LENGTH, &result);
    return result;
}

// 取前 count 个参数；参数不够的位保持 nullptr。
bool GetArgs(napi_env env, napi_callback_info info, size_t count, napi_value *args) {
    size_t argc = count;
    if (napi_get_cb_info(env, info, &argc, args, nullptr, nullptr) != napi_ok) {
        return false;
    }
    return argc >= count;
}

bool GetString(napi_env env, napi_value value, std::string *out) {
    size_t size = 0;
    if (value == nullptr || napi_get_value_string_utf8(env, value, nullptr, 0, &size) != napi_ok) {
        return false;
    }
    out->resize(size + 1);
    size_t written = 0;
    if (napi_get_value_string_utf8(env, value, &(*out)[0], out->size(), &written) != napi_ok) {
        return false;
    }
    out->resize(written);
    return true;
}

bool GetHandle(napi_env env, napi_value value, int64_t *out) {
    return value != nullptr && napi_get_value_int64(env, value, out) == napi_ok;
}

napi_value GetUndefined(napi_env env) {
    napi_value result;
    napi_get_undefined(env, &result);
    return result;
}

napi_value Create(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    if (!GetArgs(env, info, 2, args)) {
        return GetUndefined(env);
    }
    std::string data_dir;
    std::string user_dir;
    if (!GetString(env, args[0], &data_dir) || !GetString(env, args[1], &user_dir)) {
        return GetUndefined(env);
    }
    napi_value result;
    napi_create_int64(env, qj_create(data_dir.c_str(), user_dir.c_str()), &result);
    return result;
}

napi_value Destroy(napi_env env, napi_callback_info info) {
    napi_value args[1] = {nullptr};
    int64_t handle = 0;
    if (GetArgs(env, info, 1, args) && GetHandle(env, args[0], &handle)) {
        qj_destroy(handle);
    }
    return GetUndefined(env);
}

// 只带句柄的操作：space / commitRaw / clear / reset。
napi_value SessionOp(napi_env env, napi_callback_info info,
                     char *(*operate)(int64_t)) {
    napi_value args[1] = {nullptr};
    int64_t handle = 0;
    if (!GetArgs(env, info, 1, args) || !GetHandle(env, args[0], &handle)) {
        return GetUndefined(env);
    }
    return MakeFrame(env, operate(handle));
}

napi_value Push(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    std::string key;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle) ||
        !GetString(env, args[1], &key)) {
        return GetUndefined(env);
    }
    return MakeFrame(env, qj_push(handle, key.c_str()));
}

napi_value Backspace(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle)) {
        return GetUndefined(env);
    }
    bool repeat = false;
    napi_valuetype type = napi_undefined;
    if (napi_typeof(env, args[1], &type) == napi_ok && type == napi_boolean &&
        napi_get_value_bool(env, args[1], &repeat) != napi_ok) {
        return GetUndefined(env);
    }
    return MakeFrame(env, qj_backspace(handle, repeat ? 1 : 0));
}

napi_value Select(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    int64_t index = -1;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle) ||
        napi_get_value_int64(env, args[1], &index) != napi_ok) {
        return GetUndefined(env);
    }
    return MakeFrame(env, qj_select(handle, index));
}

napi_value Space(napi_env env, napi_callback_info info) {
    return SessionOp(env, info, qj_space);
}

napi_value CommitRaw(napi_env env, napi_callback_info info) {
    return SessionOp(env, info, qj_commit_raw);
}

napi_value Clear(napi_env env, napi_callback_info info) {
    return SessionOp(env, info, qj_clear);
}

napi_value Reset(napi_env env, napi_callback_info info) {
    return SessionOp(env, info, qj_reset);
}

EXTERN_C_START
napi_value Init(napi_env env, napi_value exports) {
    napi_property_descriptor desc[] = {
        {"version", nullptr, GetVersion, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"create", nullptr, Create, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"destroy", nullptr, Destroy, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"push", nullptr, Push, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"backspace", nullptr, Backspace, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"select", nullptr, Select, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"space", nullptr, Space, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"commitRaw", nullptr, CommitRaw, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"clear", nullptr, Clear, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"reset", nullptr, Reset, nullptr, nullptr, nullptr, napi_default, nullptr},
    };
    napi_define_properties(env, exports, sizeof(desc) / sizeof(desc[0]), desc);
    return exports;
}
EXTERN_C_END

static napi_module qingjianModule = {
    .nm_version = 1,
    .nm_flags = 0,
    .nm_filename = nullptr,
    .nm_register_func = Init,
    .nm_modname = "entry",
    .nm_priv = static_cast<void *>(nullptr),
    .reserved = {0},
};

extern "C" __attribute__((constructor)) void RegisterEntryModule(void) {
    napi_module_register(&qingjianModule);
}

} // namespace
