/**
 * 设置应用入口（原型 A1 首页 / A2 设置主页 / A7 生词本）：三 tab + 二级页。
 * 三个 tab 共用一份 AppStorage 状态，键盘相关的开关与输入法面板同一份数据，
 * 改动即时反映到软键盘上。试打框可直接验证输入法。
 */
import { ImeSession } from '../inputmethod/model/ImeSession';
import { ImeState } from '../inputmethod/model/ImeState';

/** 今日统计（接 Rust 的 UsageStats 之前先用演示值） */
class DayBar {
  public h: number = 0.2;

  constructor(h: number) {
    this.h = h;
  }
}

const BARS: DayBar[] = [
  new DayBar(0.30), new DayBar(0.45), new DayBar(0.62), new DayBar(0.38), new DayBar(0.72),
  new DayBar(0.55), new DayBar(0.80), new DayBar(0.42), new DayBar(0.66), new DayBar(0.90),
  new DayBar(0.50), new DayBar(0.35), new DayBar(0.75), new DayBar(0.60), new DayBar(0.48),
  new DayBar(0.85), new DayBar(0.58), new DayBar(0.40), new DayBar(0.70), new DayBar(0.52),
  new DayBar(0.64), new DayBar(0.46), new DayBar(0.78), new DayBar(0.56), new DayBar(0.88),
  new DayBar(0.44), new DayBar(0.68), new DayBar(0.54), new DayBar(0.74), new DayBar(0.96)
];

class VocabWord {
  public word: string = '';
  public gloss: string = '';
  public count: number = 1;
  public level: string = 'A1';

  constructor(word: string, gloss: string, count: number, level: string) {
    this.word = word;
    this.gloss = gloss;
    this.count = count;
    this.level = level;
  }
}

const VOCAB: VocabWord[] = [
  new VocabWord('cola', '可乐', 1, 'A1'),
  new VocabWord('Creuse', '克勒兹（法国省名）', 2, 'B1'),
  new VocabWord('serendipity', '意外发现珍奇事物的运气', 1, 'C1'),
  new VocabWord('rêver', '做梦', 3, 'A2'),
  new VocabWord('meticulous', '一丝不苟的', 1, 'B2')
];

class SettingsRow {
  public title: string = '';
  public value: string = '';

  constructor(title: string, value: string) {
    this.title = title;
    this.value = value;
  }
}

@Entry
@Component
struct SettingsHome {
  @StorageLink(ImeState.LEFT_HAND) leftHand: boolean = false;
  @StorageLink(ImeState.KEY_POPUP) keyPopup: boolean = true;
  @StorageLink(ImeState.KEY_SOUND) keySound: boolean = true;
  @State tab: number = 0;
  @State typed: string = '';

  aboutToAppear(): void {
    // 设置页与输入法面板共用一份键位状态
    if (AppStorage.get<string>(ImeState.MODE) === undefined) {
      ImeSession.init();
    }
  }

  // ---------- 首页 ----------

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
      }
      .width('100%')

      Row({ space: 6 }) {
        Text('1286')
          .fontSize(40)
          .fontWeight(FontWeight.Bold)
          .fontColor($r('app.color.set_text'))
        Text('字 · 英文 42 词')
          .fontSize(13)
          .fontColor($r('app.color.set_sub'))
          .margin({ bottom: 7 })
      }
      .width('100%')
      .alignItems(VerticalAlign.Bottom)
      .margin({ top: 2 })

      // 30 天柱状图
      Row({ space: 2 }) {
        ForEach(BARS, (b: DayBar, index: number) => {
          Column()
            .width(6)
            .height(46 * b.h + 2)
            .borderRadius(2)
            .backgroundColor(index === BARS.length - 1
              ? $r('app.color.set_brand') : $r('app.color.set_bar'))
        }, (b: DayBar, index: number) => `bar_${index}`)
      }
      .width('100%')
      .height(48)
      .alignItems(VerticalAlign.Bottom)
      .margin({ top: 10 })

      Row() {
        Column() {
          Text('近 7 天')
            .fontSize(12)
            .fontColor($r('app.color.set_sub'))
          Text('8423 字')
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
          Text('92%')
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
          Text('2.4')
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
        ForEach(VOCAB.slice(0, 3), (w: VocabWord, index: number) => {
          Row() {
            Column() {
              Row({ space: 6 }) {
                Text(w.word)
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

            Text('生词')
              .fontSize(12)
              .fontColor($r('app.color.set_fresh'))
              .backgroundColor($r('app.color.set_fresh_soft'))
              .padding({ left: 8, right: 8, top: 3, bottom: 3 })
              .borderRadius(6)
          }
          .width('100%')
          .padding({ top: 10, bottom: 10 })
          .border({
            width: { top: index === 0 ? 0 : 0.5 },
            color: $r('app.color.set_line')
          })
          .alignItems(VerticalAlign.Top)
        }, (w: VocabWord) => `peek_${w.word}`)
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

  // ---------- 生词本 ----------

  @Builder
  vocabPage() {
    Column() {
      Row() {
        Text('搜索生词')
          .fontSize(15)
          .fontColor($r('app.color.set_faint'))
          .layoutWeight(1)
      }
      .width('100%')
      .height(38)
      .padding({ left: 14, right: 14 })
      .backgroundColor($r('app.color.set_fill'))
      .borderRadius(10)

      Row({ space: 8 }) {
        Text('全部')
          .fontSize(13)
          .fontColor($r('app.color.set_card'))
          .backgroundColor($r('app.color.set_text'))
          .padding({ left: 12, right: 12, top: 5, bottom: 5 })
          .borderRadius(8)
        Text('生词')
          .fontSize(13)
          .fontColor($r('app.color.set_text'))
          .padding({ left: 12, right: 12, top: 5, bottom: 5 })
        Text('近 7 天新见')
          .fontSize(13)
          .fontColor($r('app.color.set_text'))
          .padding({ left: 12, right: 12, top: 5, bottom: 5 })
        Text('认识了')
          .fontSize(13)
          .fontColor($r('app.color.set_text'))
          .padding({ left: 12, right: 12, top: 5, bottom: 5 })
      }
      .width('100%')
      .margin({ top: 12 })

      Text(`${VOCAB.length} 个词`)
        .fontSize(13)
        .fontColor($r('app.color.set_sub'))
        .width('100%')
        .margin({ top: 12, bottom: 8 })

      Scroll() {
        Column() {
          ForEach(VOCAB, (w: VocabWord) => {
            Column() {
              Row() {
                Column() {
                  Row({ space: 6 }) {
                    Text(w.word)
                      .fontSize(17)
                      .fontWeight(FontWeight.Bold)
                      .fontColor($r('app.color.set_text'))
                    Text(w.level)
                      .fontSize(11)
                      .fontColor($r('app.color.set_sub'))
                      .backgroundColor($r('app.color.set_fill'))
                      .padding({ left: 6, right: 6, top: 2, bottom: 2 })
                      .borderRadius(5)
                  }
                  Text(w.gloss)
                    .fontSize(13)
                    .fontColor($r('app.color.set_sub'))
                    .margin({ top: 4 })
                }
                .alignItems(HorizontalAlign.Start)
                .layoutWeight(1)

                Column() {
                  Text('生词')
                    .fontSize(11)
                    .fontColor($r('app.color.set_fresh'))
                    .backgroundColor($r('app.color.set_fresh_soft'))
                    .padding({ left: 7, right: 7, top: 2, bottom: 2 })
                    .borderRadius(5)
                  Text(`看到 ${w.count} 次`)
                    .fontSize(11)
                    .fontColor($r('app.color.set_faint'))
                    .margin({ top: 4 })
                }
                .alignItems(HorizontalAlign.End)
              }
              .width('100%')
            }
            .width('100%')
            .padding(14)
            .backgroundColor($r('app.color.set_card'))
            .borderRadius(12)
            .margin({ bottom: 10 })
          }, (w: VocabWord) => `v_${w.word}`)
        }
        .width('100%')
      }
      .layoutWeight(1)
      .scrollBar(BarState.Off)
      .align(Alignment.Top)
    }
    .width('100%')
    .layoutWeight(1)
    .padding({ left: 16, right: 16, top: 12 })
  }

  // ---------- 设置 ----------

  @Builder
  groupTitle(text: string) {
    Text(text)
      .fontSize(13)
      .fontColor($r('app.color.set_sub'))
      .width('100%')
      .padding({ left: 4, top: 18, bottom: 8 })
  }

  @Builder
  rowItem(row: SettingsRow, index: number, total: number) {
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
      this.getUIContext().getPromptAction().showToast({ message: `${row.title}页还没做` });
    })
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
            Text('拼音 26 键 · 青简绿')
              .fontSize(13)
              .fontColor($r('app.color.set_sub'))
              .margin({ top: 3 })
          }
          .alignItems(HorizontalAlign.Start)
          .layoutWeight(1)

          Text('切换')
            .fontSize(13)
            .fontColor($r('app.color.set_brand'))
            .backgroundColor($r('app.color.set_brand_soft'))
            .padding({ left: 12, right: 12, top: 6, bottom: 6 })
            .borderRadius(15)
        }
        .width('100%')
        .padding(14)
        .backgroundColor($r('app.color.set_card'))
        .borderRadius(14)
        .alignItems(VerticalAlign.Center)

        this.groupTitle('打字')
        Column() {
          this.rowItem(new SettingsRow('输入', '拼音 26 键'), 0, 4)
          this.rowItem(new SettingsRow('键盘', '100%'), 1, 4)
          this.rowItem(new SettingsRow('外观', '青简绿'), 2, 4)
          this.rowItem(new SettingsRow('词库', '2 个'), 3, 4)
        }
        .width('100%')
        .backgroundColor($r('app.color.set_card'))
        .borderRadius(12)

        this.groupTitle('键盘（与输入法面板同一份开关）')
        Column() {
          this.switchRow('左手布局', '符号面板的分类挪到左列', this.leftHand, ImeState.LEFT_HAND, 0, 3)
          this.switchRow('按键气泡', '按下字母时在上面放大显示', this.keyPopup, ImeState.KEY_POPUP, 1, 3)
          this.switchRow('按键震动', '', this.keySound, ImeState.KEY_SOUND, 2, 3)
        }
        .width('100%')
        .backgroundColor($r('app.color.set_card'))
        .borderRadius(12)

        this.groupTitle('学语言')
        Column() {
          this.rowItem(new SettingsRow('学习语言', '英语'), 0, 1)
        }
        .width('100%')
        .backgroundColor($r('app.color.set_card'))
        .borderRadius(12)

        this.groupTitle('联网服务')
        Column() {
          this.rowItem(new SettingsRow('云端大模型', '未配置'), 0, 2)
          this.rowItem(new SettingsRow('语音识别', '未配置'), 1, 2)
        }
        .width('100%')
        .backgroundColor($r('app.color.set_card'))
        .borderRadius(12)

        Text('都用你自己填的服务；不填时青简完全离线。')
          .fontSize(12)
          .fontColor($r('app.color.set_sub'))
          .width('100%')
          .padding({ left: 4, top: 8 })

        this.groupTitle('其他')
        Column() {
          this.rowItem(new SettingsRow('数据', ''), 0, 2)
          this.rowItem(new SettingsRow('关于', '1.0.0'), 1, 2)
        }
        .width('100%')
        .backgroundColor($r('app.color.set_card'))
        .borderRadius(12)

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
    })
  }

  build() {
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
        this.vocabPage()
      } else {
        this.settingsPage()
      }

      this.tabBar()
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
