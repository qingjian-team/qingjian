//! 验证码识别、裸数字历史边界与 Unicode 输入回归。

use super::{Code, detect};

#[test]
fn bare_numbers_are_suggestions_without_context() {
    for text in ["2026", "88888", "482913", "01234567"] {
        assert_eq!(
            detect(text),
            Some(Code {
                code: text.to_owned(),
                contextual: false,
            }),
        );
    }
}

#[test]
fn grouped_totp_preserves_leading_zero_without_claiming_context() {
    for (text, expected) in [
        ("012 345", "012345"),
        ("1234-5678", "12345678"),
        (" 012\u{a0}345 ", "012345"),
    ] {
        assert_eq!(
            detect(text),
            Some(Code {
                code: expected.to_owned(),
                contextual: false,
            }),
        );
    }
}

#[test]
fn labels_on_either_side_mark_contextual_codes() {
    for (text, expected) in [
        ("验证码：901244，请在五分钟内使用", "901244"),
        ("动态码 012 345", "012345"),
        ("校验码：1234-5678", "12345678"),
        ("验证代码 482913", "482913"),
        ("認証コード：482913", "482913"),
        ("482913 is your verification code", "482913"),
        ("Your SECURITY CODE: 012345", "012345"),
        ("One-time password: 482913", "482913"),
        ("OTP: 482913", "482913"),
        ("TOTP: 012345", "012345"),
        ("passcode 482913", "482913"),
    ] {
        assert_eq!(
            detect(text),
            Some(Code {
                code: expected.to_owned(),
                contextual: true,
            }),
            "{text}",
        );
    }
}

#[test]
fn unrelated_or_partial_numbers_are_not_codes() {
    for text in [
        "",
        "123",
        "123456789",
        "13800138000",
        "订单号 482913",
        "Order 123456 delivered",
        "手机号 13800138000，验证码见下一条",
        "验证码：13800138000",
        "验证码：A123456",
        "验证码：123456B",
        "123456B is your verification code",
        "xOTP: 482913",
        "验证码：１２３４５６",
    ] {
        assert_eq!(detect(text), None, "{text}");
    }
}

#[test]
fn unicode_context_and_scan_limit_do_not_truncate_a_long_number() {
    assert_eq!(
        detect(&format!("{}验证码 012345", "字".repeat(50)))
            .unwrap()
            .code,
        "012345"
    );
    assert_eq!(detect(&format!("{}验证码 012345", "字".repeat(4096))), None);
    assert_eq!(
        detect(&format!("{}验证码 123456789", "字".repeat(4086))),
        None
    );
}
