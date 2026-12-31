//! `cfg(windows)`：TSF 文本服务的 COM 外壳。DLL 入口在这里，类厂在 [`factory`]，文本服务对象在 [`service`]，
//! 注册表 / TSF profile 在 [`registry`]。
//!
//! - [`key`]：按键翻译、单击中英切换键判定、翻译快捷键的保留键。
//! - [`mode`]：中 / 英模式的指示（转换模式 compartment、语言栏按钮）与反向同步（系统热键翻「输入法开 / 关」）。
//! - [`edit`]：编辑会话（写组句 / 读选区 / 读前文与输入范围）与候选窗口锚点；[`context`]：上下文的键盘禁用开关（密码框）。
//! - [`composition`]：组句 preedit；[`display_attribute`]：组句内联下划线；[`poll`]：轮询定时器。
//! - [`candidate_list`]：给自己画候选的应用（全屏游戏）的候选列表 UI 元素。
//! - [`candidates`]：系统界面宿主（开始屏幕 / 搜索 / 商店应用）里由 DLL 进程内自绘的候选窗。
#![allow(non_snake_case)] // 导出的 Dll* 入口按 COM 约定命名

pub(crate) mod candidate_list;
pub(crate) mod candidates;
pub(crate) mod composition;
pub(crate) mod context;
pub(crate) mod context_focus;
pub(crate) mod display_attribute;
pub(crate) mod edit;
pub(crate) mod factory;
pub(crate) mod focus;
pub(crate) mod key;
pub(crate) mod log;
pub(crate) mod mode;
pub(crate) mod poll;
pub(crate) mod profile;
pub(crate) mod registry;
pub(crate) mod service;
pub(crate) mod window_class;

use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicIsize, AtomicPtr, Ordering};

use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, E_FAIL, HINSTANCE, HMODULE, S_FALSE, S_OK,
};
use windows::Win32::System::Com::IClassFactory;
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::core::{BOOL, GUID, HRESULT, HSTRING, Interface};

use qingjian_platform::protocol::SessionId;

/// 文本服务的 CLSID。注册表 InprocServer32、TSF profile、[`DllGetClassObject`] 都认它。
pub(crate) const CLSID_QINGJIAN: GUID = GUID::from_u128(0x4fdca82d_e923_49bf_9e75_bb906b93b8bb);

/// [`CLSID_QINGJIAN`] 的注册表字符串形式，两者必须同步改。
pub(crate) const CLSID_QINGJIAN_STR: &str = "{4FDCA82D-E923-49BF-9E75-BB906B93B8BB}";

/// 语言 profile 的 GUID。
pub(crate) const GUID_PROFILE: GUID = GUID::from_u128(0x8119f8e0_cf81_423b_9189_c0d7374324b3);

/// zh-CN。
pub(crate) const LANGID_ZH_CN: u16 = 0x0804;

/// 输入法在系统里显示的名字。
pub(crate) const SERVICE_DESCRIPTION: &str = "青简";

/// 存活的 COM 对象 + LockServer 计数，[`DllCanUnloadNow`] 据它判断能否卸载。
static DLL_REFERENCES: AtomicIsize = AtomicIsize::new(0);

/// 本 DLL 的模块句柄，[`DllMain`] 加载时记下。
static DLL_MODULE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

pub(crate) fn lock_module() {
    DLL_REFERENCES.fetch_add(1, Ordering::SeqCst);
}

pub(crate) fn unlock_module() {
    DLL_REFERENCES.fetch_sub(1, Ordering::SeqCst);
}

/// 存活 COM 对象的模块锁：对象在就占着一份引用，析构时归还，
/// 防止 `DllCanUnloadNow` 在回调或 UI 元素尚未释放时把 DLL 卸载掉留下悬垂虚表。
pub(crate) struct ModuleLock;

impl ModuleLock {
    pub(crate) fn new() -> Self {
        lock_module();
        Self
    }
}

impl Drop for ModuleLock {
    fn drop(&mut self) {
        unlock_module();
    }
}

/// 本 DLL 的实例句柄（注册窗口类 / 建窗口用）。
pub(crate) fn dll_instance() -> HINSTANCE {
    HINSTANCE(DLL_MODULE.load(Ordering::SeqCst))
}

/// 本 DLL 在磁盘上的完整路径，注册 InprocServer32 用。
pub(crate) fn module_path() -> windows::core::Result<HSTRING> {
    let module = HMODULE(DLL_MODULE.load(Ordering::SeqCst));
    let mut buf = [0u16; 260];
    let len = unsafe { GetModuleFileNameW(Some(module), &mut buf) } as usize;
    if len == 0 || len >= buf.len() {
        return Err(E_FAIL.into());
    }
    Ok(HSTRING::from_wide(&buf[..len]))
}

/// 本线程的会话号：线程 id，全系统唯一（TSF 的 client id 各进程都是同样那几个值，会撞号）。
pub(crate) fn session_id() -> SessionId {
    SessionId(u64::from(unsafe { GetCurrentThreadId() }))
}

/// 宿主应用的 exe 文件名（`Code.exe`），开会话时报给 Server（对应 macOS 端的 bundle identifier）。
pub(crate) fn host_app_name() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let name = exe.file_name()?.to_string_lossy().into_owned();
    (!name.is_empty()).then_some(name)
}

#[unsafe(no_mangle)]
extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if rclsid.is_null() || riid.is_null() || ppv.is_null() {
        return E_FAIL;
    }
    if unsafe { *rclsid } != CLSID_QINGJIAN {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IClassFactory = factory::ClassFactory::new().into();
    unsafe { factory.query(riid, ppv) }
}

#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    if DLL_REFERENCES.load(Ordering::SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

#[unsafe(no_mangle)]
extern "system" fn DllRegisterServer() -> HRESULT {
    match registry::register() {
        Ok(()) => S_OK,
        Err(error) => {
            log::log(&format!("DllRegisterServer 失败: {error}"));
            error.code()
        }
    }
}

#[unsafe(no_mangle)]
extern "system" fn DllUnregisterServer() -> HRESULT {
    match registry::unregister() {
        Ok(()) => S_OK,
        Err(error) => error.code(),
    }
}

#[unsafe(no_mangle)]
extern "system" fn DllMain(hinst: HINSTANCE, reason: u32, _reserved: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        DLL_MODULE.store(hinst.0, Ordering::SeqCst);
        log::log("DllMain: DLL_PROCESS_ATTACH");
    }
    true.into()
}
