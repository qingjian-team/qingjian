//! 文档上下文级的开关：TSF 规定键盘类文本服务**必须**看 `GUID_COMPARTMENT_KEYBOARD_DISABLED`（非零 = 所有键原样放行、不组句），
//! 微软 SampleIME 连同 `GUID_COMPARTMENT_EMPTYCONTEXT` 一起查。密码框走的就是这条：微软文档明说密码框应当禁用文本服务
//! （`IS_PASSWORD` 只是标注、不提供保护），Chromium 系浏览器给密码框的上下文设的也是它。对应 macOS 的 Secure Input：直接不组句。

use windows::Win32::UI::TextServices::{
    GUID_COMPARTMENT_EMPTYCONTEXT, GUID_COMPARTMENT_KEYBOARD_DISABLED, ITfCompartmentMgr,
    ITfContext,
};
use windows::core::{GUID, Interface};

/// 这个上下文是被哪个标记禁了键盘输入（密码框、空上下文）：有就所有键放行。读不到按没禁。
pub(crate) fn keyboard_disabled_by(context: &ITfContext) -> Option<&'static str> {
    let manager = context.cast::<ITfCompartmentMgr>().ok()?;
    [
        (
            &GUID_COMPARTMENT_KEYBOARD_DISABLED,
            "KEYBOARD_DISABLED compartment",
        ),
        (&GUID_COMPARTMENT_EMPTYCONTEXT, "EMPTYCONTEXT compartment"),
    ]
    .into_iter()
    .find_map(|(guid, name)| flag(&manager, guid).then_some(name))
}

/// 上下文 compartment 里的 `DWORD` 非零。没设过 / 类型不对按 0。
fn flag(manager: &ITfCompartmentMgr, guid: &GUID) -> bool {
    unsafe { manager.GetCompartment(guid) }
        .and_then(|compartment| unsafe { compartment.GetValue() })
        .ok()
        .and_then(|variant| i32::try_from(&variant).ok())
        .is_some_and(|value| value != 0)
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::TextServices::{
        CLSID_TF_ThreadMgr, GUID_COMPARTMENT_EMPTYCONTEXT, GUID_COMPARTMENT_KEYBOARD_DISABLED,
        ITfCompartmentMgr, ITfThreadMgr,
    };
    use windows::core::Interface;

    use super::keyboard_disabled_by;

    /// 两个标记各自都算禁键盘，并报得出是哪一个；清零就恢复。
    #[test]
    fn either_flag_disables_the_keyboard_and_is_named() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let thread_mgr: ITfThreadMgr =
            unsafe { CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER) }.unwrap();
        let tid = unsafe { thread_mgr.Activate() }.unwrap();
        let document = unsafe { thread_mgr.CreateDocumentMgr() }.unwrap();
        let (mut context, mut cookie) = (None, 0);
        unsafe { document.CreateContext(tid, 0, None, &mut context, &mut cookie) }.unwrap();
        let context = context.unwrap();
        let manager: ITfCompartmentMgr = context.cast().unwrap();
        assert_eq!(keyboard_disabled_by(&context), None);

        for (guid, name) in [
            (
                GUID_COMPARTMENT_KEYBOARD_DISABLED,
                "KEYBOARD_DISABLED compartment",
            ),
            (GUID_COMPARTMENT_EMPTYCONTEXT, "EMPTYCONTEXT compartment"),
        ] {
            let compartment = unsafe { manager.GetCompartment(&guid) }.unwrap();
            unsafe { compartment.SetValue(tid, &VARIANT::from(1i32)) }.unwrap();
            assert_eq!(keyboard_disabled_by(&context), Some(name));
            unsafe { compartment.SetValue(tid, &VARIANT::from(0i32)) }.unwrap();
            assert_eq!(keyboard_disabled_by(&context), None);
        }

        let _ = unsafe { thread_mgr.Deactivate() };
    }
}
