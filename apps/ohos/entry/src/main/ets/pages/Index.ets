/**
 * 设置应用入口（原型 A1 首页 / A2 设置主页 / A7 生词本）：三 tab + 二级页。
 * 三个 tab 共用一份 AppStorage 状态，键盘相关的开关与输入法面板同一份数据，
 * 改动即时反映到软键盘上。数据全从内核 store 出口读（统计 / 生词本 / 词库），
 * 二级页（A3–A10 与联网服务）经 SettingsNav 承载，与键盘面板里的设置同一套组件。
 * 试打框可直接验证输入法。
 */
import { Context } from '@kit.AbilityKit';
import { bundleManager } from '@kit.AbilityKit';
import { ImeSession } from '../inputmethod/model/ImeSession';
import { ImeEngine } from '../inputmethod/model/ImeEngine';
import { ImePrefs } from '../inputmethod/model/ImePrefs';
import { ImeShare } from '../inputmethod/model/ImeShare';
import { ImeState } from '../inputmethod/model/ImeState';
import { jNum } from '../inputmethod/model/Json';
import { VocabularyRequestJson } from '../inputmethod/model/SettingsJson';
import { SettingsNav } from '../settings/SettingsNav';
import { VocabView } from '../settings/VocabView';
import { SetGroup, SetGroupTitle } from '../settings/SettingsUI';

/** StatsSummary（today/recent/total 各 {hanzi, english}） */
interface StatsCount {
  hanzi: number;
  english: number;
}

interface StatsSummary {
  today: StatsCount;
  recent: StatsCount;
  total: StatsCount;
  days: number;
}

interface VocabWord {
  text: string;
  gloss: string;
  count: number;
  level: string;
  fresh: boolean;
}

class SettingsRow {
  public page: string;
  public title: string;
  public value: string;

  constructor(page: string, title: string, value: string) {
    this.page = page;
    this.title = title;
    this.value = value;
  }
}

@Entry
@Component
struct SettingsHome {
  @State tab: number = 0;
  @State typed: string = '';
  /** 二级页（空串是主页）；同一时刻最多一层，二级页里的导航由 SettingsNav 自己管 */
  @State subPage: string = '';
  /** 二级页导航栈（SettingsNav 的 @Link，系统返回键也弹它） */
  @State navStack: string[] = [];
  /** 首页数字 */
  @State todayHanzi: number = 0;
  @State todayEnglish: number = 0;
  @State recentHanzi: number = 0;
  @State firstRate: string = '—';
  @State perKey: string = '—';
  /** 首页「最近见过的生词」 */
  @State vocab: VocabWord[] = [];
  /** 设置主页各行的当前值 */
  @State schemeName: string = '拼音 26 键';
  @State kbHeight: string = '100%';
  @State themeName: string = '青简绿';
  @State dictCount: string = '';
  @State langName: string = '英语';
  @State cloudState: string = '未配置';
  @State voiceState: string = '未配置';
  @State version: string = '1.0.0';

  aboutToAppear(): void {
    // 设置页与输入法面板共用一份键位状态
    if (AppStorage.get<string>(ImeState.MODE) === undefined) {
      ImeSession.init();
    }
    const ctx = this.getUIContext().getHostContext() as Context;
    ImePrefs.init(ctx);
    // store 出口按目录读：共享沙箱批下来时，学习数据与输入法扩展共用同一份
    const group = ImeShare.groupDir(ctx);
    const userDir = group !== '' ? `${group}/user` : `${ctx.filesDir}/user`;
    ImeEngine.setDirs(userDir, userDir);
    this.refresh();
  }

  /** 首页与主页各行的数字（进页面时读一次） */
  private refresh(): void {
    const stats = ImeEngine.usageStats();
    if (stats !== null) {
      const s = stats as StatsSummary;
      // 字段缺失按 0（内核没装好或数据目录读不到时不该炸首页）
      this.todayHanzi = s.today?.hanzi ?? 0;
      this.todayEnglish = s.today?.english ?? 0;
      this.recentHanzi = s.recent?.hanzi ?? 0;
    }
    const language = ImePrefs.learningLanguage();
    const detail = ImeEngine.statsDetail(language);
    if (detail !== null) {
      const d = detail as Record<string, object>;
      const periods = d['periods'];
      if (Array.isArray(periods) && periods.length > 0) {
        const seg = periods[0] as Record<string, object>;
        const rate = jNum(seg['first_rate'], 0);
        this.firstRate = `${Math.round(rate * 100)}%`;
        const len = jNum(seg['avg_code_len'], 0);
        this.perKey = len > 0 ? len.toFixed(1) : '—';
      }
    }
    // 最近见过的生词（最多 3 个）
    const vocabReq: VocabularyRequestJson = { language: language, search: '', filter: 2 };
    const raw = ImeEngine.vocabulary(vocabReq);
    if (raw !== null) {
      const page = raw as Record<string, object>;
      const words = page['words'];
      if (Array.isArray(words)) {
        this.vocab = (words as VocabWord[]).slice(0, 3);
      }
    }
    // 各行的值
    const scheme = ImePrefs.scheme();
    this.schemeName = scheme === 'pinyin9' ? '拼音 9 键' : scheme === 'shuangpin' ? '双拼'
      : scheme === 'wubi86' ? '五笔 86' : scheme === 'zhuyin' ? '注音大千'
        : scheme === 'japanese' ? '日语罗马音' : '拼音 26 键';
    this.kbHeight = `${Math.round(ImePrefs.keyboardScale() * 100)}%`;
    this.themeName = ImePrefs.theme() === 'qingjian' ? '青简绿' : ImePrefs.theme();
    this.langName = ImePrefs.learningLanguage() === 'off' ? '关闭'
      : ImePrefs.learningLanguage() === 'ja' ? '日语' : ImePrefs.learningLanguage() === 'en' ? '英语'
        : ImePrefs.learningLanguage();
    this.cloudState = ImePrefs.cloudBaseUrl().length > 0
      ? (ImePrefs.cloudPredict() ? '云联想开' : '只翻译') : '未配置';
    this.voiceState = ImePrefs.voiceProvider() === 'volcengine' ? '火山引擎' : '未配置';
    try {
      const info = bundleManager.getBundleInfoForSelfSync(
        bundleManager.BundleFlag.GET_BUNDLE_INFO_DEFAULT);
      this.version = info.versionName;
    } catch (err) {
      // 保持缺省
    }
  }

  // ---------- 首页 ----------

  private barH(h: number): number {
    return h;
  }

  @Builder
  statCard() {
    Column() {
      Row() {
        Text('今天')
          .fontSize(13)
          .fontColor($r('app.color.set_sub'))
        Blank()
        Text('输入统计')
          .fontSize(13)
          .fontColor($r('app.color.set_brand'))
          .onClick((): void => {
            this.openSub('stats');
          })
      }
      .width('100%')

      Row({ space: 6 }) {
        Text(`${this.todayHanzi}`)
          .fontSize(40)
          .fontWeight(FontWeight.Bold)
          .fontColor($r('app.color.set_text'))
        Text(`字 · 英文 ${this.todayEnglish} 词`)
          .fontSize(13)
          .fontColor($r('app.color.set_sub'))
          .margin({ bottom: 7 })
      }
      .width('100%')
      .alignItems(VerticalAlign.Bottom)
      .margin({ top: 2 })

      Row() {
        Column() {
          Text('近 7 天')
            .fontSize(12)
            .fontColor($r('app.color.set_sub'))
          Text(`${this.recentHanzi} 字`)
            .fontSize(15)
            .fontColor($r('app.color.set_text'))
            .margin({ top: 2 })
        }
        .alignItems(HorizontalAlign.Start)
        .layoutWeight(1)

        Column() {
          Text('首选率')
            .fontSize(12)
            .fontColor($r('app.color.set_sub'))
          Text(this.firstRate)
            .fontSize(15)
            .fontColor($r('app.color.set_text'))
            .margin({ top: 2 })
        }
        .alignItems(HorizontalAlign.Center)
        .layoutWeight(1)

        Column() {
          Text('每字键数')
            .fontSize(12)
            .fontColor($r('app.color.set_sub'))
          Text(this.perKey)
            .fontSize(15)
            .fontColor($r('app.color.set_text'))
            .margin({ top: 2 })
        }
        .alignItems(HorizontalAlign.End)
        .layoutWeight(1)
      }
      .width('100%')
      .margin({ top: 10 })
    }
    .width('100%')
    .padding(16)
    .backgroundColor($r('app.color.set_card'))
    .borderRadius(14)
  }

  @Builder
  vocabPeek() {
    Column() {
      Row() {
        Text('最近见过的生词')
          .fontSize(14)
          .fontColor($r('app.color.set_sub'))
        Blank()
        Text('生词本')
          .fontSize(15)
          .fontColor($r('app.color.set_brand'))
          .onClick((): void => {
            this.tab = 1;
          })
      }
      .width('100%')
      .padding({ bottom: 8 })

      Column() {
        if (this.vocab.length === 0) {
          Text('还没有生词')
            .fontSize(13)
            .fontColor($r('app.color.set_faint'))
            .width('100%')
            .textAlign(TextAlign.Center)
            .padding(14)
        }
        ForEach(this.vocab, (w: VocabWord, index: number) => {
          Row() {
            Column() {
              Row({ space: 6 }) {
                Text(w.text)
                  .fontSize(17)
                  .fontWeight(FontWeight.Bold)
                  .fontColor($r('app.color.set_text'))
                Text(w.gloss)
                  .fontSize(14)
                  .fontColor($r('app.color.set_sub'))
                  .maxLines(1)
                  .layoutWeight(1)
              }
              Text(`看到 ${w.count} 次`)
                .fontSize(12)
                .fontColor($r('app.color.set_faint'))
                .margin({ top: 3 })
            }
            .alignItems(HorizontalAlign.Start)
            .layoutWeight(1)

            if (w.fresh) {
              Text('生词')
                .fontSize(12)
                .fontColor($r('app.color.set_fresh'))
                .backgroundColor($r('app.color.set_fresh_soft'))
                .padding({ left: 8, right: 8, top: 3, bottom: 3 })
                .borderRadius(6)
            }
          }
          .width('100%')
          .padding({ top: 10, bottom: 10 })
          .border({
            width: { top: index === 0 ? 0 : 0.5 },
            color: $r('app.color.set_line')
          })
          .alignItems(VerticalAlign.Top)
        }, (w: VocabWord) => `peek_${w.text}`)
      }
      .width('100%')
      .padding({ left: 14, right: 14 })
      .backgroundColor($r('app.color.set_card'))
      .borderRadius(12)
    }
    .width('100%')
  }

  @Builder
  tryBox() {
    Column() {
      Text('试一试')
        .fontSize(14)
        .fontColor($r('app.color.set_sub'))
        .width('100%')
        .padding({ bottom: 8 })
      TextArea({ text: this.typed, placeholder: '在这里试打' })
        .placeholderColor($r('app.color.set_faint'))
        .fontSize(17)
        .fontColor($r('app.color.set_text'))
        .backgroundColor($r('app.color.set_card'))
        .borderRadius(12)
        .height(96)
        .width('100%')
        .onChange((value: string): void => {
          this.typed = value;
        })
    }
    .width('100%')
    .margin({ top: 18 })
  }

  // ---------- 设置主页 ----------

  @Builder
  groupTitle(text: string) {
    SetGroupTitle({ label: text })
  }

  @Builder
  navRow(row: SettingsRow, index: number, total: number) {
    Row() {
      Text(row.title)
        .fontSize(16)
        .fontColor($r('app.color.set_text'))
      Blank()
      Text(row.value)
        .fontSize(15)
        .fontColor($r('app.color.set_sub'))
      Text('›')
        .fontSize(18)
        .fontColor($r('app.color.set_faint'))
        .margin({ left: 6 })
    }
    .width('100%')
    .height(48)
    .padding({ left: 14, right: 14 })
    .border({
      width: { bottom: index === total - 1 ? 0 : 0.5 },
      color: $r('app.color.set_line')
    })
    .onClick((): void => {
      this.openSub(row.page);
    })
  }

  /** 推开一个二级页（「学习语言」并进输入页）；栈随二级页重置，系统返回键弹同一份 */
  private openSub(page: string): void {
    this.subPage = page === 'lang' ? 'input' : page;
    this.navStack = [this.subPage];
  }

  /** 系统返回（手势 / 导航栏）：二级页先弹栈，弹完才让系统退出应用 */
  onBackPress(): boolean {
    if (this.navStack.length > 1) {
      this.navStack.pop();
      return true;
    }
    if (this.subPage.length > 0) {
      this.navStack = [];
      this.subPage = '';
      this.refresh();
      return true;
    }
    return false;
  }

  @Builder
  switchRow(title: string, desc: string, on: boolean, key: string, index: number, total: number) {
    Row({ space: 10 }) {
      Column() {
        Text(title)
          .fontSize(16)
          .fontColor($r('app.color.set_text'))
        if (desc.length > 0) {
          Text(desc)
            .fontSize(12)
            .fontColor($r('app.color.set_sub'))
            .margin({ top: 3 })
        }
      }
      .alignItems(HorizontalAlign.Start)
      .layoutWeight(1)

      Toggle({ type: ToggleType.Switch, isOn: on })
        .selectedColor($r('app.color.set_brand'))
        .switchPointColor(Color.White)
        .onChange((isOn: boolean): void => {
          if (isOn !== on) {
            ImeSession.toggleBool(key);
          }
        })
    }
    .width('100%')
    .padding({ left: 14, right: 14, top: 10, bottom: 10 })
    .border({
      width: { bottom: index === total - 1 ? 0 : 0.5 },
      color: $r('app.color.set_line')
    })
    .alignItems(VerticalAlign.Center)
  }

  @Builder
  settingsPage() {
    Scroll() {
      Column() {
        // 状态卡
        Row({ space: 14 }) {
          Row({ space: 2 }) {
            Column().width(4).height(15).borderRadius(1).backgroundColor('#F2FFFFFF')
            Column().width(4).height(15).borderRadius(1).backgroundColor('#F2FFFFFF')
          }
          .width(44)
          .height(44)
          .borderRadius(11)
          .backgroundColor($r('app.color.set_brand'))
          .justifyContent(FlexAlign.Center)
          .alignItems(VerticalAlign.Center)

          Column() {
            Text('青简是当前输入法')
              .fontSize(16)
              .fontWeight(FontWeight.Medium)
              .fontColor($r('app.color.set_text'))
            Text(`${this.schemeName} · ${this.themeName}`)
              .fontSize(13)
              .fontColor($r('app.color.set_sub'))
              .margin({ top: 3 })
          }
          .alignItems(HorizontalAlign.Start)
          .layoutWeight(1)
        }
        .width('100%')
        .padding(14)
        .backgroundColor($r('app.color.set_card'))
        .borderRadius(14)
        .alignItems(VerticalAlign.Center)

        SetGroupTitle({ label: '打字' })
        SetGroup() {
          this.navRow(new SettingsRow('input', '输入', this.schemeName), 0, 4)
          this.navRow(new SettingsRow('keyboard', '键盘', this.kbHeight), 1, 4)
          this.navRow(new SettingsRow('appearance', '外观', this.themeName), 2, 4)
          this.navRow(new SettingsRow('dict', '词库', this.dictCount), 3, 4)
        }

        SetGroupTitle({ label: '学语言' })
        SetGroup() {
          this.navRow(new SettingsRow('lang', '学习语言', this.langName), 0, 1)
        }
        SetGroupTitle({ label: ' ' })

        SetGroupTitle({ label: '联网服务' })
        SetGroup() {
          this.navRow(new SettingsRow('cloud', '云端大模型', this.cloudState), 0, 2)
          this.navRow(new SettingsRow('voice', '语音识别', this.voiceState), 1, 2)
        }
        Text('都用你自己填的服务；不填时青简完全离线。')
          .fontSize(12)
          .fontColor($r('app.color.set_sub'))
          .width('100%')
          .padding({ left: 4, top: 8 })

        SetGroupTitle({ label: '其他' })
        SetGroup() {
          this.navRow(new SettingsRow('data', '数据', ''), 0, 2)
          this.navRow(new SettingsRow('about', '关于', this.version), 1, 2)
        }

        Column().height(20)
      }
      .width('100%')
      .padding({ left: 16, right: 16, top: 8 })
    }
    .width('100%')
    .layoutWeight(1)
    .scrollBar(BarState.Off)
    .align(Alignment.Top)
  }

  // ---------- 外壳 ----------

  @Builder
  tabBar() {
    Row() {
      this.tabItem('首页', 0)
      this.tabItem('生词本', 1)
      this.tabItem('设置', 2)
    }
    .width('100%')
    .height(52)
    .backgroundColor($r('app.color.set_bar'))
    .border({ width: { top: 0.5 }, color: $r('app.color.set_line') })
  }

  @Builder
  tabItem(label: string, index: number) {
    Column({ space: 2 }) {
      if (index === 0) {
        GlyphTab({ icon: $r('sys.symbol.house'), on: this.tab === index })
      } else if (index === 1) {
        GlyphTab({ icon: $r('sys.symbol.book'), on: this.tab === index })
      } else {
        GlyphTab({ icon: $r('sys.symbol.gearshape'), on: this.tab === index })
      }
      Text(label)
        .fontSize(11)
        .fontColor(this.tab === index
          ? $r('app.color.set_brand') : $r('app.color.set_sub'))
    }
    .layoutWeight(1)
    .justifyContent(FlexAlign.Center)
    .onClick((): void => {
      this.tab = index;
      // 换 tab 收掉开着的二级页
      this.navStack = [];
      this.subPage = '';
      this.refresh();
    })
  }

  build() {
    Stack() {
      Column() {
        Row() {
          Column().width(40)
          Text(this.tab === 0 ? '青简' : (this.tab === 1 ? '生词本' : '设置'))
            .fontSize(20)
            .fontWeight(FontWeight.Bold)
            .fontColor($r('app.color.set_text'))
            .textAlign(TextAlign.Center)
            .layoutWeight(1)
          Column().width(40)
        }
        .width('100%')
        .height(52)
        .padding({ left: 16, right: 16 })
        .alignItems(VerticalAlign.Center)

        if (this.tab === 0) {
          Scroll() {
            Column() {
              this.statCard()
              this.vocabPeek()
              this.tryBox()
              Column().height(20)
            }
            .width('100%')
            .padding({ left: 16, right: 16 })
          }
          .layoutWeight(1)
          .scrollBar(BarState.Off)
          .align(Alignment.Top)
        } else if (this.tab === 1) {
          // 生词本：占 header 与底栏之间的剩余高度（根节点是 height('100%')，
          // 不用 layoutWeight 包住会把底栏顶出屏幕）
          Column() {
            VocabView()
          }
          .width('100%')
          .layoutWeight(1)
        } else {
          this.settingsPage()
        }

        this.tabBar()
      }
      .width('100%')
      .height('100%')
      .backgroundColor($r('app.color.set_bg'))

      // 二级页盖在 tab 页上（顶栏 + 内容），返回到主页；栈由宿主持有，系统返回键同源
      if (this.subPage.length > 0) {
        Column() {
          SettingsNav({
            stack: this.navStack,
            allowImport: true,
            onExit: (): void => {
              this.navStack = [];
              this.subPage = '';
              this.refresh();
            }
          })
        }
        .width('100%')
        .height('100%')
        .backgroundColor($r('app.color.set_bg'))
      }
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.set_bg'))
  }
}

@Component
struct GlyphTab {
  icon: Resource = $r('sys.symbol.circle');
  @Prop on: boolean = false;

  build() {
    Text() {
      SymbolSpan(this.icon)
        .fontSize(21)
    }
    .fontColor(this.on ? $r('app.color.set_brand') : $r('app.color.set_sub'))
    .textAlign(TextAlign.Center)
    .width('100%')
  }
}
