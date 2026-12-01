/**
 * 开源许可页（设置 → 关于 → 开源许可）：列出鸿蒙版随包使用的开源库与数据资源。
 * 与仓库 deny.toml 的许可证清单、assets/ 各 README 的来源说明对应；
 * 换了依赖或随包数据要同步这份清单。
 */
import { SetGroup, SetGroupTitle } from './SettingsUI';

/** 每条：[名称, 许可, 说明] */
const LIBS: string[][] = [
  ['serde / serde_json', 'MIT / Apache-2.0', '配置、帧数据与落盘存储的序列化'],
  ['tracing', 'MIT / Apache-2.0', '结构化日志'],
  ['thiserror', 'MIT / Apache-2.0', '错误类型定义'],
  ['jiff', 'MIT / Apache-2.0', '日期与时间（快捷候选、输入统计）'],
  ['foldhash', 'Apache-2.0', '热路径字符串哈希（词频、语言模型）'],
  ['memmap2 / zerocopy', 'Apache-2.0 / MIT / BSD-2', '词库 .qj 容器的 mmap 零拷贝读取'],
  ['ferrous-opencc', 'Apache-2.0', '简繁转换（OpenCC 的纯 Rust 实现）'],
  ['candle-core / candle-nn', 'Apache-2.0 / MIT', '神经模型推理（含章整句、知意选词、手写识别）'],
  ['rayon', 'MIT / Apache-2.0', '多线程数据并行'],
  ['cosmic-text', 'MIT / Apache-2.0', '文字排版与整形（含 harfrust 整形，本仓库维护 opsz 补丁分支）'],
  ['swash / zeno', 'MIT / Apache-2.0', '字形栅格化与轮廓'],
  ['ttf-parser / fontdb', 'MIT / Apache-2.0', '字体解析、按清单加载'],
  ['tiny-skia', 'BSD-3-Clause', '2D 栅格化（候选条、面板位图）'],
  ['taffy', 'MIT / Apache-2.0', 'flexbox / grid 布局（自绘界面）'],
  ['kurbo', 'MIT / Apache-2.0', '贝塞尔曲线与几何运算'],
  ['tokio', 'MIT', '异步运行时（云联想、语音识别、剪贴板同步）'],
  ['reqwest / hyper', 'MIT / Apache-2.0', 'HTTP 客户端'],
  ['rustls / ring', 'Apache-2.0 / MIT / ISC / OpenSSL', 'TLS 加密连接'],
  ['webpki-roots', 'CDLA-Permissive-2.0', '内置的 Mozilla 根证书库'],
  ['async-openai', 'Apache-2.0 / MIT', 'OpenAI 兼容接口客户端（云联想、释义兜底）'],
  ['RustCrypto（aes-gcm、chacha20poly1305、curve25519-dalek、hkdf、hmac、blake2）', 'MIT / Apache-2.0', '剪贴板同步的加密通道'],
  ['mdns-sd', 'MIT / Apache-2.0', '局域网设备发现（mDNS）'],
  ['uuid', 'Apache-2.0 / MIT', '设备与请求标识'],
  ['icu4x / unicode-*', 'Unicode-3.0 / MIT / Apache-2.0', 'Unicode 字符数据（分类、规范、断行）'],
];

/** 随包数据资源的来源与许可 */
const RESOURCES: string[][] = [
  ['Unicode CLDR emoji 注解', 'Unicode License v3', 'emoji 联想词表（emoji-zh/en.tsv），随包附 LICENSE-unicode.txt'],
  ['CNS11643 全字庫筆順資料', 'OFL-1.1', '笔画辅码（codes/stroke.qj），随包附 LICENSE-CNS11643.txt'],
  ['ochwpro 手写识别模型', '许可确认中', 'StrokeTransformer 权重，来源 github.com/ximeiorg/ochwpro（ModelScope bikeand/ochwpro），训练数据 CASIA-OLHWDB；再分发条款确认前仅随包提供'],
  ['CEFR-J Wordlist 1.5（Yukio Tono）', '研究与商业免费，须署名', '英语词汇等级表 A1–B2；C1–C2 取自 Octanove Vocabulary Profile（CC BY-SA 4.0）'],
  ['JLPT 词表（Jonathan Waller，tanos.co.uk）', 'CC BY', '日语词汇等级表 N5–N1；CSV 整理版来自 elzup/jlpt-word-list（MIT）'],
  ['极点五笔 86 码表', 'Apache-2.0', '五笔 86 方案（wubi86.qj）'],
  ['青简词库仓库（qingjian-dicts）', '各本见词库页', '随包的词库、释义表与语言模型；领域词库含 THUOCL，每本的许可与署名在「设置 → 词库」逐本写明'],
];

@Component
export struct LicensesPage {
  @Builder
  itemRows(items: string[][]) {
    Column() {
      ForEach(items, (item: string[], index: number) => {
        Row({ space: 10 }) {
          Column() {
            Row() {
              Text(item[0])
                .fontSize(16)
                .fontColor($r('app.color.set_text'))
                .layoutWeight(1)
              Text(item[1])
                .fontSize(12)
                .fontColor($r('app.color.set_sub'))
                .margin({ left: 8 })
            }
            .width('100%')
            .alignItems(VerticalAlign.Center)

            Text(item[2])
              .fontSize(12)
              .fontColor($r('app.color.set_sub'))
              .margin({ top: 3 })
          }
          .alignItems(HorizontalAlign.Start)
          .layoutWeight(1)
        }
        .width('100%')
        .padding({ left: 14, right: 14, top: 10, bottom: 10 })
        .border({
          width: { bottom: index === items.length - 1 ? 0 : 0.5 },
          color: $r('app.color.set_line')
        })
        .alignItems(VerticalAlign.Center)
      }, (item: string[]) => `li_${item[0]}`)
    }
    .width('100%')
    .backgroundColor($r('app.color.set_card'))
    .borderRadius(12)
    .padding({ top: 4, bottom: 4 })
  }

  build() {
    Scroll() {
      Column() {
        Column() {
          Text('青简以 GPL-3.0-or-later 发布，源码见仓库。构建鸿蒙版用到了以下开源项目与数据资源，感谢各位作者。')
            .fontSize(13)
            .fontColor($r('app.color.set_sub'))
        }
        .alignItems(HorizontalAlign.Start)
        .width('100%')
        .padding({ left: 4, top: 12, bottom: 4 })

        SetGroupTitle({ label: '开源库（随程序打包）' })
        this.itemRows(LIBS)

        SetGroupTitle({ label: '数据资源（随包数据）' })
        this.itemRows(RESOURCES)

        SetGroupTitle({ label: '字体' })
        SetGroup() {
          Column() {
            Text('系统字体')
              .fontSize(16)
              .fontColor($r('app.color.set_text'))
            Text('界面与候选条使用系统自带的 HarmonyOS Sans / Noto Sans / Roboto，随系统提供，不随包再分发。')
              .fontSize(13)
              .fontColor($r('app.color.set_sub'))
              .margin({ top: 4 })
          }
          .alignItems(HorizontalAlign.Start)
          .width('100%')
          .padding(14)
        }

        // 底部留白，最后几行能滚进可视区
        Column().height(24)
      }
      .width('100%')
      .padding({ left: 16, right: 16 })
    }
    .width('100%')
    .height('100%')
    .scrollBar(BarState.Off)
    .align(Alignment.Top)
  }
}
