/**
 * A7 生词本（harmony-ui.md）：搜索框 → 分段（全部 / 生词 / 近 7 天新见 / 认识了）→
 * 等级 chips → 「N 个词」→ 词卡（词 + 中文 + 次数·日期 + 等级 chip + 生词 chip）。
 * 数据走内核 `vocabulary` 出口（{language, filter, level, change}），与 PC / 安卓同源。
 * 标认识 / 删除经 `change` 请求。应用设置页与键盘面板共用。
 */
import { ImeEngine } from '../inputmethod/model/ImeEngine';
import { ImePrefs } from '../inputmethod/model/ImePrefs';
import { VocabularyRequestJson } from '../inputmethod/model/SettingsJson';
import { SetChip, SetSegment } from './SettingsUI';

const FILTERS: string[] = ['全部', '生词', '近 7 天新见', '认识了'];
/** 生词本里显示的等级（与 PC 一致的等级表名） */
const LEVELS: string[] = ['全部等级', 'A1', 'A2', 'B1', 'B2', 'C1'];

interface VocabWord {
  text: string;
  gloss: string;
  count: number;
  last: string;
  level: string;
  fresh: boolean;
}

interface VocabPage {
  words: VocabWord[];
  total: number;
  language: string;
}

@Component
export struct VocabView {
  @State search: string = '';
  @State filter: number = 0;
  @State level: number = 0;
  @State page: VocabPage | null = null;

  aboutToAppear(): void {
    this.reload();
  }

  /** 拉一页生词（VocabularyRequest：{language, search, filter, level}） */
  public reload(): void {
    const request: VocabularyRequestJson = {
      language: ImePrefs.learningLanguage(),
      search: this.search,
      filter: this.filter,
      level: this.level === 0 ? '' : LEVELS[this.level]
    };
    const raw = ImeEngine.vocabulary(request);
    this.page = raw === null ? null : raw as VocabPage;
  }

  /** 标认识 / 删除（VocabularyChange：{language, text, change}），改完重拉 */
  private change(word: string, change: string): void {
    const request: VocabularyRequestJson = {
      language: ImePrefs.learningLanguage(),
      text: word,
      change: change,
      search: this.search,
      filter: this.filter,
      level: this.level === 0 ? '' : LEVELS[this.level]
    };
    const raw = ImeEngine.vocabulary(request);
    this.page = raw === null ? null : raw as VocabPage;
  }

  private words(): VocabWord[] {
    return this.page === null ? [] : (this.page.words ?? []);
  }

  build() {
    Column() {
      // 搜索框
      Row() {
        TextInput({ placeholder: '搜索生词', text: this.search })
          .fontSize(15)
          .backgroundColor($r('app.color.set_fill'))
          .borderRadius(10)
          .height(38)
          .layoutWeight(1)
          .onChange((value: string): void => {
            this.search = value;
            this.reload();
          })
      }
      .width('100%')

      Column({ space: 10 }) {
        SetSegment({
          options: FILTERS,
          selected: this.filter,
          onPick: (index: number): void => {
            this.filter = index;
            this.reload();
          }
        })

        Row({ space: 8 }) {
          ForEach(LEVELS, (label: string, index: number) => {
            SetChip({
              label: label,
              selected: this.level === index,
              onPick: (): void => {
                this.level = index;
                this.reload();
              }
            })
          }, (label: string) => `lv_${label}`)
        }
        .width('100%')

        Text(`${this.page !== null ? this.page.total : 0} 个词`)
          .fontSize(13)
          .fontColor($r('app.color.set_sub'))
          .width('100%')
      }
      .width('100%')
      .margin({ top: 12 })

      Scroll() {
        Column() {
          if (this.words().length === 0) {
            Text('还没有生词。打字时看到的词会记进来。')
              .fontSize(13)
              .fontColor($r('app.color.set_sub'))
              .width('100%')
              .textAlign(TextAlign.Center)
              .padding({ top: 42 })
          }
          ForEach(this.words(), (w: VocabWord) => {
            Column() {
              Row() {
                Column() {
                  Row({ space: 6 }) {
                    Text(w.text)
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
                    .maxLines(2)
                    .margin({ top: 4 })
                }
                .alignItems(HorizontalAlign.Start)
                .layoutWeight(1)

                Column({ space: 4 }) {
                  if (w.fresh) {
                    Text('生词')
                      .fontSize(11)
                      .fontColor($r('app.color.set_fresh'))
                      .backgroundColor($r('app.color.set_fresh_soft'))
                      .padding({ left: 7, right: 7, top: 2, bottom: 2 })
                      .borderRadius(5)
                  }
                  Text(`看到 ${w.count} 次 · ${w.last}`)
                    .fontSize(11)
                    .fontColor($r('app.color.set_faint'))
                  Row({ space: 8 }) {
                    Text('认识了')
                      .fontSize(12)
                      .fontColor($r('app.color.set_brand'))
                      .onClick((): void => {
                        this.change(w.text, 'learned');
                      })
                    Text('删除')
                      .fontSize(12)
                      .fontColor($r('app.color.set_fresh'))
                      .onClick((): void => {
                        this.change(w.text, 'delete');
                      })
                  }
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
          }, (w: VocabWord) => `v_${w.text}`)
        }
        .width('100%')
        .padding({ top: 12 })
      }
      .layoutWeight(1)
      .scrollBar(BarState.Off)
      .align(Alignment.Top)
    }
    .width('100%')
    .height('100%')
    .padding({ left: 16, right: 16, top: 12 })
  }
}
