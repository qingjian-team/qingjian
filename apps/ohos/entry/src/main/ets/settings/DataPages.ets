/**
 * A8 输入统计 / A9 数据 / A10 关于（harmony-ui.md）：数据都从内核 store 出口读
 * （`statsDetail` 与 PC / 安卓同源 `qingjian_learning::figures`）。
 * 数据页：导出（把清单里的文件拷到用户选的目录）、清空学习数据（危险色，先落盘再删）、
 * 打包日志（文件清单）。关于页：版本号与两张说明卡。
 */
import { fileIo, picker } from '@kit.CoreFileKit';
import { bundleManager } from '@kit.AbilityKit';
import { Context } from '@kit.AbilityKit';
import { ImeEngine } from '../inputmethod/model/ImeEngine';
import { ImePrefs } from '../inputmethod/model/ImePrefs';
import { SetFoot, SetGroup, SetGroupTitle, SetSegment, SetSwitchRow } from './SettingsUI';

/** statsDetail 的 JSON（字段与 PC / 安卓同源，qingjian-shell store::stats::detail） */
interface StatsCountJson {
  hanzi: number;
  english: number;
}

interface StatsDayJson {
  date: string;
  hanzi: number;
}

interface StatsDetailJson {
  today: StatsCountJson;
  recent: StatsCountJson;
  month: StatsCountJson;
  total: StatsCountJson;
  /** 过去 24 小时每小时的汉字数 */
  hours: number[];
  hour: number;
  /** 最近 30 天（含今天），早的在前 */
  days: StatsDayJson[];
  best_day: StatsDayJson | null;
  active_days: number;
  average: number;
  today_speed: number | null;
  average_speed: number | null;
  first_choice_rate: number | null;
  clean_rate: number | null;
  keys_per_hanzi: number | null;
}

const PERIODS: string[] = ['今天', '近 7 天', '本月', '累计'];

interface LearnFile {
  name: string;
  path: string;
}

@Component
export struct StatsSettingsPage {
  @State period: number = 0;
  @State total: number = 0;
  @State words: number = 0;
  @State bars: number[] = [];
  @State speed: string = '—';
  @State firstRate: string = '—';
  @State onceRate: string = '—';
  @State codeLen: string = '—';
  @State best: string = '';
  private detail: StatsDetailJson | null = null;

  aboutToAppear(): void {
    this.load(0);
  }

  private load(period: number): void {
    this.period = period;
    // 语言随学习语言设置；出 0 时按英语（与 PC 一致的口径）
    const language = ImePrefs.learningLanguage();
    const raw = ImeEngine.statsDetail(language === '' ? 'en' : language);
    if (raw === null) {
      return;
    }
    const detail = raw as StatsDetailJson;
    this.detail = detail;
    const count = period === 0 ? detail.today
      : period === 1 ? detail.recent
        : period === 2 ? detail.month : detail.total;
    this.total = count.hanzi;
    this.words = count.english;
    // 柱状：今天 / 近 7 天用 24 小时逐时，本月 / 累计用最近 30 天，归一化到 0–1
    const source: number[] = period <= 1 ? detail.hours
      : detail.days.map((d: StatsDayJson): number => d.hanzi);
    let peak = 0;
    for (const h of source) {
      peak = Math.max(peak, h);
    }
    this.bars = source.map((h: number): number => peak > 0 ? h / peak : 0);
    const speed = period === 0 ? detail.today_speed : detail.average_speed;
    this.speed = speed === null ? '—' : `${speed.toFixed(1)} 字/分`;
    this.firstRate = this.pct(detail.first_choice_rate);
    this.onceRate = this.pct(detail.clean_rate);
    this.codeLen = detail.keys_per_hanzi === null ? '—' : detail.keys_per_hanzi.toFixed(2);
    const best = detail.best_day;
    this.best = best === null ? '' : `${best.date} · ${best.hanzi} 字`;
  }

  /** 0–1 比例 → 百分数；没有记录是 — */
  private pct(value: number | null): string {
    return value === null ? '—' : `${Math.round(value * 100)}%`;
  }

  @Builder
  bigStat(value: string, label: string, sub: string) {
    Column() {
      Text(value)
        .fontSize(40)
        .fontWeight(FontWeight.Bold)
        .fontColor($r('app.color.set_text'))
      Row({ space: 6 }) {
        Text(label)
          .fontSize(15)
          .fontColor($r('app.color.set_sub'))
        Text(sub)
          .fontSize(13)
          .fontColor($r('app.color.set_sub'))
      }
      .margin({ top: 2 })
    }
    .width('100%')
    .alignItems(HorizontalAlign.Center)
    .padding({ top: 6, bottom: 6 })
  }

  build() {
    Scroll() {
      Column() {
        SetSegment({
          options: PERIODS,
          selected: this.period,
          onPick: (index: number): void => {
            this.load(index);
          }
        })

        Column() {
          SetGroup() {
            Column({ space: 8 }) {
              this.bigStat(`${this.total}`, '字', `· 英文 ${this.words} 词`)
              // 柱状图
              Row({ space: 2 }) {
                ForEach(this.bars, (h: number, index: number) => {
                  Column()
                    .layoutWeight(1)
                    .height(Math.max(2, 64 * Math.min(1, h)))
                    .borderRadius(2)
                    .backgroundColor(index === this.bars.length - 1
                      ? $r('app.color.set_brand') : $r('app.color.set_chart'))
                }, (h: number, index: number) => `bar_${index}`)
              }
              .width('100%')
              .height(66)
              .alignItems(VerticalAlign.Bottom)
              Row() {
                Text('6:00').fontSize(11).fontColor($r('app.color.set_faint'))
                Blank()
                Text('12:00').fontSize(11).fontColor($r('app.color.set_faint'))
                Blank()
                Text('18:00').fontSize(11).fontColor($r('app.color.set_faint'))
                Blank()
                Text('0:00').fontSize(11).fontColor($r('app.color.set_faint'))
              }
              .width('100%')
            }
            .width('100%')
            .padding(16)
          }
        }
        .margin({ top: 12 })

        SetGroupTitle({ label: '打字质量' })
        SetGroup() {
          Column() {
            Row() {
              this.qualityCell('今天速度', this.speed)
              this.qualityCell('首选率', this.firstRate)
            }
            .width('100%')
            Row() {
              this.qualityCell('一次打对', this.onceRate)
              this.qualityCell('平均码长', this.codeLen)
            }
            .width('100%')
          }
          .width('100%')
          .padding({ top: 8, bottom: 8 })
        }
        SetFoot({ label: '首选率是第一就选中意的比例；一次打对是没有用退格修正的比例。' })
        if (this.best.length > 0) {
          SetFoot({ label: `最多的一天：${this.best}` })
        }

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

  @Builder
  qualityCell(label: string, value: string) {
    Column() {
      Text(label)
        .fontSize(12)
        .fontColor($r('app.color.set_sub'))
      Text(value)
        .fontSize(17)
        .fontColor($r('app.color.set_text'))
        .margin({ top: 3 })
    }
    .layoutWeight(1)
    .alignItems(HorizontalAlign.Center)
    .padding({ top: 6, bottom: 6 })
  }
}

@Component
export struct DataSettingsPage {
  @State files: LearnFile[] = [];
  @State verboseLog: boolean = false;
  @State toast: string = '';
  private context: Context | undefined = undefined;

  aboutToAppear(): void {
    this.context = this.getUIContext().getHostContext() as Context;
    this.reload();
    this.verboseLog = ImePrefs.optionFlag('verboseLog', false);
  }

  private reload(): void {
    // export_files 是 [[名字, 路径], ...] 的 JSON
    const raw = ImeEngine.learningFiles();
    if (raw !== null && Array.isArray(raw)) {
      const list: LearnFile[] = [];
      for (const item of raw as string[][]) {
        if (item.length >= 2) {
          list.push({ name: item[0], path: item[1] });
        }
      }
      this.files = list;
    }
  }

  /** 导出：选个目录，把清单里的文件拷进去（内容与安卓导出一致） */
  private async exportData(): Promise<void> {
    if (this.context === undefined) {
      return;
    }
    try {
      const view = new picker.DocumentViewPicker(this.context);
      const uris = await view.select({
        maxSelectNumber: 1
      });
      if (uris.length === 0) {
        return;
      }
      const dirUri = uris[0];
      let copied = 0;
      for (const file of this.files) {
        try {
          const src = await fileIo.open(file.path, fileIo.OpenMode.READ_ONLY);
          const stat = await fileIo.stat(src.fd);
          const buf = new ArrayBuffer(stat.size);
          await fileIo.read(src.fd, buf);
          await fileIo.close(src);
          const dst = await fileIo.open(`${dirUri}/${file.name}`,
            fileIo.OpenMode.READ_WRITE | fileIo.OpenMode.CREATE | fileIo.OpenMode.TRUNC);
          await fileIo.write(dst.fd, buf);
          await fileIo.close(dst);
          copied++;
        } catch (err) {
          // 单个文件失败继续
        }
      }
      this.toast = `已导出 ${copied} 个文件`;
    } catch (err) {
      this.toast = `导出失败：${String(err)}`;
    }
  }

  /** 清空学习数据：先落盘卸引擎再删再重装（generation 作废由内核处理） */
  private clearLearning(): void {
    const removed = ImeEngine.rebuildAfterClear();
    this.toast = removed >= 0 ? `已清空（删了 ${removed} 个文件），继续打字即可` : '清空失败';
    this.reload();
  }

  build() {
    Scroll() {
      Column() {
        SetGroupTitle({ label: '导出' })
        SetGroup() {
          SetRowProxy({
            title: '导出数据',
            value: `${this.files.length} 个文件`,
            onPick: (): void => {
              this.exportData();
            }
          })
        }
        SetFoot({ label: '词频、用户词、敲错表、统计、生词本都在里面，与桌面版同一个格式。' })

        SetGroupTitle({ label: '清空' })
        SetGroup() {
          SetRowProxy({
            title: '清空学习数据',
            danger: true,
            onPick: (): void => {
              this.clearLearning();
            }
          })
        }
        SetFoot({ label: '删除全部学习记录；词库与设置保留，不可恢复。' })

        SetGroupTitle({ label: '日志' })
        SetGroup() {
          SetSwitchRow({
            title: '详细日志',
            desc: '逐键日志，排查问题用，平时不用开',
            on: this.verboseLog,
            index: 0,
            total: 1,
            onChange: (on: boolean): void => {
              this.verboseLog = on;
              ImePrefs.setOptionFlag('verboseLog', on);
            }
          })
          SetRowProxy({
            title: '打包日志',
            value: `${this.files.length} 个`,
            onPick: (): void => {
              this.exportData();
            }
          })
        }
        SetFoot({ label: '打包日志把最近的学习数据文件与日志拷到选的目录里，发问题报告时附上。' })
        if (this.toast.length > 0) {
          SetFoot({ label: this.toast })
        }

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

/** 行（只这里用的转发，避免多一层 prop） */
@Component
struct SetRowProxy {
  title: string = '';
  value: string = '';
  danger: boolean = false;
  onPick: () => void = (): void => {
  };

  build() {
    Row() {
      Text(this.title)
        .fontSize(16)
        .fontColor(this.danger ? $r('app.color.set_fresh') : $r('app.color.set_text'))
      Blank()
      if (this.value.length > 0) {
        Text(this.value)
          .fontSize(15)
          .fontColor($r('app.color.set_sub'))
      }
      Text('›')
        .fontSize(18)
        .fontColor($r('app.color.set_faint'))
        .margin({ left: 6 })
    }
    .width('100%')
    .height(48)
    .padding({ left: 14, right: 14 })
    .onClick((): void => {
      this.onPick();
    })
  }
}

@Component
export struct AboutSettingsPage {
  @State version: string = '';
  /** 进开源许可页（SettingsNav 把栈操作传进来） */
  onOpenLicenses: () => void = (): void => {
  };

  aboutToAppear(): void {
    try {
      const info = bundleManager.getBundleInfoForSelfSync(bundleManager.BundleFlag.GET_BUNDLE_INFO_DEFAULT);
      this.version = info.versionName;
    } catch (err) {
      this.version = '';
    }
  }

  build() {
    Scroll() {
      Column() {
        Column({ space: 8 }) {
          // 品牌图标（两根竹简）
          Row({ space: 2 }) {
            Column().width(8).height(30).borderRadius(2).backgroundColor(Color.White)
            Column().width(8).height(30).borderRadius(2).backgroundColor(Color.White)
          }
          .width(88)
          .height(88)
          .borderRadius(22)
          .backgroundColor($r('app.color.set_brand'))
          .justifyContent(FlexAlign.Center)
          .alignItems(VerticalAlign.Center)

          Text('青简')
            .fontSize(24)
            .fontWeight(FontWeight.Bold)
            .fontColor($r('app.color.set_text'))
          Text(this.version.length > 0 ? `版本 ${this.version}` : '输入法')
            .fontSize(13)
            .fontColor($r('app.color.set_sub'))
        }
        .width('100%')
        .alignItems(HorizontalAlign.Center)
        .padding({ top: 24, bottom: 24 })

        SetGroup() {
          Column() {
            Text('全部在本机')
              .fontSize(16)
              .fontColor($r('app.color.set_text'))
            Text('打字、学习、统计都在设备上完成，不上传任何数据；联网功能只在你自己填了服务后才可用。')
              .fontSize(13)
              .fontColor($r('app.color.set_sub'))
              .margin({ top: 4 })
          }
          .alignItems(HorizontalAlign.Start)
          .width('100%')
          .padding(14)
          Divider().color($r('app.color.set_line')).strokeWidth(0.5).margin({ left: 14, right: 14 })
          Row({ space: 10 }) {
            Column() {
              Text('开源许可')
                .fontSize(16)
                .fontColor($r('app.color.set_text'))
              Text('开源库与数据资源的来源和许可。')
                .fontSize(13)
                .fontColor($r('app.color.set_sub'))
                .margin({ top: 4 })
            }
            .alignItems(HorizontalAlign.Start)
            .layoutWeight(1)
            Text('›')
              .fontSize(18)
              .fontColor($r('app.color.set_faint'))
          }
          .width('100%')
          .padding(14)
          .alignItems(VerticalAlign.Center)
          .onClick((): void => {
            this.onOpenLicenses();
          })
        }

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
