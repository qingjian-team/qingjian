<p align="center"><a href="../../README.md">简体中文</a> | <a href="README.zh-Hant.md">繁體中文</a> | <a href="README.en.md">English</a> | <a href="README.ja.md">日本語</a> | <a href="README.es.md">Español</a> | <b>Tiếng Việt</b> | <a href="README.de.md">Deutsch</a></p>

<p align="center">
  <img src="../../assets/icon/qingjian-mark.svg" alt="Biểu tượng Qingjian" height="108">
</p>

<h1 align="center">青简 Qingjian</h1>

<p align="center"><strong>Trí tuệ tại chỗ. Câu chữ chính xác.</strong></p>

<p align="center">
  <a href="https://qingjian.app/download"><img src="https://img.shields.io/github/v/release/qingjian-team/qingjian?label=stable" alt="stable release"></a>
  <a href="https://github.com/qingjian-team/qingjian/releases"><img src="https://img.shields.io/github/downloads/qingjian-team/qingjian/total?label=downloads" alt="GitHub downloads"></a>
  <a href="https://github.com/qingjian-team/qingjian/actions/workflows/ci.yml?query=branch%3Amain"><img src="https://img.shields.io/github/actions/workflow/status/qingjian-team/qingjian/ci.yml?branch=main&amp;label=CI" alt="CI"></a>
  <a href="https://github.com/qingjian-team/qingjian/stargazers"><img src="https://img.shields.io/github/stars/qingjian-team/qingjian?style=flat&amp;label=Stars" alt="GitHub Stars"></a>
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License: GPL-3.0-or-later"></a>
  <a href="https://qingjian.app/docs/getting-started/install"><img src="https://img.shields.io/badge/macOS-13%2B-blue?logo=apple&amp;logoColor=white" alt="macOS 13+"></a>
  <a href="https://qingjian.app/docs/getting-started/install"><img src="https://img.shields.io/badge/Windows-10%2F11-blue?logo=data:image/svg%2bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0id2hpdGUiIGQ9Ik0wIDBoMTEuNHYxMS40SDB6TTEyLjYgMEgyNHYxMS40SDEyLjZ6TTAgMTIuNmgxMS40VjI0SDB6TTEyLjYgMTIuNkgyNFYyNEgxMi42eiIvPjwvc3ZnPg==" alt="Windows 10/11"></a>
  <a href="https://qingjian.app/docs/platforms/linux"><img src="https://img.shields.io/badge/Linux-Fcitx5%20%7C%20IBus%20%7C%20Fcitx4-blue?logo=linux&amp;logoColor=white" alt="Linux: Fcitx5, IBus, Fcitx4"></a>
  <a href="https://qingjian.app/docs/platforms/android"><img src="https://img.shields.io/badge/Android-8.0%2B%20preview-lightgrey?logo=android&amp;logoColor=white" alt="Android 8.0+: bản xem trước"></a>
</p>

<p align="center">
  <a href="https://trendshift.io/repositories/233641?utm_source=trendshift-badge&amp;utm_medium=badge&amp;utm_campaign=badge-trendshift-233641"><img src="https://trendshift.io/api/badge/trendshift/repositories/233641/daily?language=Rust" alt="qingjian-team/qingjian | Trendshift" width="250" height="55"></a>
  <a href="https://trendshift.io/repositories/233641?utm_source=trendshift-badge&amp;utm_medium=badge&amp;utm_campaign=badge-trendshift-233641"><img src="https://trendshift.io/api/badge/trendshift/repositories/233641/daily" alt="qingjian-team/qingjian | Trendshift" width="250" height="55"></a>
</p>

Qingjian là bộ gõ pinyin thông minh, mã nguồn mở và đa nền tảng. Ghép câu, sửa lỗi và học thói quen đều diễn ra trên thiết bị của bạn: không cần tài khoản, không tải lên nội dung bạn gõ.

https://github.com/user-attachments/assets/d145fde9-a641-4543-8b15-dd7a2685de3d

Video minh họa Qingjian gõ câu dài bằng mô hình ghép câu cục bộ trên macOS.

## Điểm nổi bật

- **Mô hình ghép câu trên thiết bị**: hai mô hình chạy hoàn toàn ngoại tuyến, tải về trong mục «Thử nghiệm» của phần cài đặt. Zhiyi do tác giả của [Zhiyi IME](https://github.com/dd1000001000/zhiyi_ime) huấn luyện và cấp phép, đọc phần chữ trước con trỏ để chọn từ gợi ý đầu tiên; Hanzhang Tongbian do Qingjian tự huấn luyện, tạo cả câu trực tiếp từ pinyin. Xem [Ghép câu, viết tắt và sửa lỗi](https://qingjian.app/docs/input/sentence).
- **Ghép câu và sửa lỗi**: gõ cả câu, pinyin viết tắt, sửa lỗi chính tả và pinyin gần đúng.
- **Nhiều kiểu gõ**: pinyin đầy đủ, chín kiểu song bính, chú âm Đại Thiên, Ngũ Bút và mã phụ. Xem [Kiểu pinyin và pinyin gần đúng](https://qingjian.app/docs/input/fuzzy-and-shuangpin), [Ngũ Bút và gõ kết hợp](https://qingjian.app/docs/input/wubi).
- **Nhớ thói quen của bạn**: những từ bạn đã chọn, từ bạn tự tạo và các cụm hay dùng sẽ được xếp lên trước. Xem [Thói quen gõ](https://qingjian.app/docs/personalize/habits).
- **Máy tính và điện thoại**: chữ và hình ảnh đã sao chép được đồng bộ giữa các thiết bị trong cùng mạng, không qua máy chủ. Xem [Đồng bộ bộ nhớ tạm qua mạng cục bộ](https://qingjian.app/docs/personalize/clipboard-sync).
- **Bản dịch cạnh từ gợi ý**: bên phải mỗi từ gợi ý có thể kèm một bản dịch tiếng Anh, Nhật, Tây Ban Nha, Việt hoặc Đức, hoặc không hiển thị. Xem [Bản dịch cạnh từ gợi ý](https://qingjian.app/docs/learning/translation).

## Tải về và bắt đầu sử dụng

| Nền tảng | Cài đặt |
|---|---|
| macOS 13+, Windows 10 / 11 | [Tải bộ cài](https://qingjian.app/download); các bước xem [Cài đặt](https://qingjian.app/docs/getting-started/install) |
| Linux | Gói deb / rpm, AppImage hoặc cài từ mã nguồn; từ gợi ý dùng bảng gợi ý của Fcitx5, IBus hoặc Fcitx4. Xem [Linux](https://qingjian.app/docs/platforms/linux) |
| Android 8.0+ | Bản xem trước. Tải APK arm64 tại [GitHub Releases](https://github.com/qingjian-team/qingjian/releases/latest); cách bật xem [Android](https://qingjian.app/docs/platforms/android), build từ mã nguồn xem [apps/android](../../apps/android/README.md) |

Mỗi nền tảng hỗ trợ những gì, xem [Khác biệt giữa các nền tảng](https://qingjian.app/docs/platforms/differences). Cài xong, chọn Qingjian trong danh sách bộ gõ của hệ thống là có thể gõ; lần đầu sử dụng, bạn có thể đọc [Lần nhập đầu tiên](https://qingjian.app/docs/getting-started/first-input).

**Kênh phát hành chính thức**: hiện chỉ có các kênh dưới đây; «Qingjian» ở bất kỳ nơi nào khác đều không phải bản phát hành chính thức.

- [Trang tải về trên website](https://qingjian.app/download)
- [GitHub Releases](https://github.com/qingjian-team/qingjian/releases)
- Liên kết Quark Drive ghi trong nhật ký thay đổi của từng phiên bản

Qingjian hiện chưa có trên bất kỳ trình quản lý gói nào.

## Dữ liệu và quyền riêng tư

- **Không cần tài khoản, không gửi số liệu thống kê, không có máy chủ riêng.**
- Chuyển đổi pinyin, từ điển, mô hình cục bộ và việc học thói quen gõ đều chạy trên thiết bị của bạn; lượng chữ đã gõ và nhật ký từ vựng cũng chỉ lưu trên máy này. Nhật ký nhập có thể tắt hoặc xóa trong phần cài đặt.
- Kiểm tra cập nhật sẽ hỏi website danh sách phiên bản, có thể tắt trong phần cài đặt.
- **Dịch vụ AI mặc định tắt.** Khi bật, Qingjian gửi nội dung đang nhập và văn bản xung quanh trực tiếp đến nhà cung cấp do chính bạn cấu hình, không đi qua Qingjian; không bao giờ gửi gì từ ô mật khẩu.

Qingjian kết nối mạng để làm gì và lưu gì trên máy, xem [Quyền riêng tư](https://qingjian.app/docs/help/privacy).

## Tài liệu, góp ý và tham gia phát triển

- [Tài liệu người dùng](https://qingjian.app/docs): cài đặt, thiết lập, nhập liệu, gỡ cài đặt và câu hỏi thường gặp.
- [Báo lỗi hoặc góp ý](https://github.com/qingjian-team/qingjian/issues/new/choose); bạn cũng có thể tham gia [nhóm thử nghiệm trên QQ](https://qm.qq.com/q/jBvn2gGTxm).
- Muốn tham gia phát triển? Hãy bắt đầu từ [tài liệu dành cho nhà phát triển](../) và [quy ước phát triển](../contributing.md).

Qingjian được cung cấp miễn phí qua [kênh chính thức](https://qingjian.app/download). Mã nguồn được cấp phép theo [GPL-3.0-or-later](../../LICENSE); tên dự án và logo không nằm trong giấy phép mã nguồn. Dữ liệu đi kèm có nguồn gốc và giấy phép riêng, xem [danh sách nguồn dữ liệu](../design/landscape.md).

## Dự án cộng đồng

Các công cụ và tài nguyên do nhà phát triển trong cộng đồng làm cho Qingjian. Tác giả tự duy trì; đội ngũ Qingjian không kiểm duyệt nội dung.

| Dự án | Mô tả |
| --- | --- |
| [Kỹ năng làm từ điển Qingjian](https://skillhub.cn/skills/user_7ce48f6f/qingjian-dict-skillhub) (SkillHub) | Cho AI agent xây dựng, mở rộng và kiểm tra từ điển pinyin và Ngũ Bút cho Qingjian. |
| [Bộ sưu tập từ điển Qingjian](https://gitee.com/seaworld/qingjian-vocabulary-bank) | Các từ điển chuyên ngành tạo bằng kỹ năng trên (toán, vật lý, cơ khí, vật liệu, tiếng lóng mạng…); nhập trực tiếp qua «Từ điển → Nhập từ điển» trong phần cài đặt. |

Bạn đã làm dự án dựa trên Qingjian? [Mở issue](https://github.com/qingjian-team/qingjian/issues/new/choose) để cho chúng tôi biết.

## Star History

<p align="center">
  <a href="https://www.star-history.com/#qingjian-team/qingjian&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=qingjian-team/qingjian&type=Date&theme=dark">
      <img src="https://api.star-history.com/svg?repos=qingjian-team/qingjian&type=Date" alt="Biểu đồ số sao GitHub của Qingjian" width="600">
    </picture>
  </a>
</p>
