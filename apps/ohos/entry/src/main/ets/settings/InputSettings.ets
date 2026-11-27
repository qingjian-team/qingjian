/**
 * A3 输入页（harmony-ui.md）：中文输入方案 5 个键帽 chip（当前项品牌描边 + 浅底）；
 * 拼音组：模糊音九条、拼音纠错 / 分次选词先不上屏 / 上屏后联想三个带说明的开关；
 * 双拼组：九套方案 chip 与 preedit 写法开关；五笔混输；繁体字形。
 * 改动即写盘（ImePrefs）并同步进引擎（ImeSession.applyOptions / applyScheme）。
 */
import { LengthMetrics } from '@kit.ArkUI';
import { ImePrefs } from '../inputmethod/model/ImePrefs';
import { ImeSession } from '../inputmethod/model/ImeSession';
import { SetChip, SetFoot, SetGroup, SetGroupTitle, SetSwitchRow } from './SettingsUI';

/** 方案 chip（与 KeyboardPicker 同一套 id） */
const SCHEME_CHIPS: string[][] = [
  ['pinyin26', '拼音 26'],
  ['pinyin9', '拼音 9'],
  ['shuangpin', '双拼'],
  ['wubi86', '五笔 86'],
  ['zhuyin', '注音']
];

/** 模糊音九条 + eng_ong（FuzzyRules::NAMES） */
const FUZZY_NAMES: string[] = ['z_zh', 'c_ch', 's_sh', 'n_l', 'f_h', 'l_r',
  'an_ang', 'en_eng', 'in_ing', 'eng_ong'];

/** 双拼方案（Core ShuangpinScheme 的名字） */
const SHUANGPIN_SCHEMES: string[][] = [
  ['xiaohe', '小鹤'],
  ['zrm', '自然码'],
  ['ms', '微软'],
  ['pinyinjiajia', '拼音加加'],
  ['zg', '智能ABC'],
  ['zhinengabc', '智能ABC 双拼'],
  ['kaisa', '凯撒'],
  ['dawubei', '大牛'],
  ['wanwu', '万物']
];

const TRAD_VARIANTS: string[][] = [['taiwan', '台湾'], ['hongkong', '香港'], ['standard', '通用']];

@Component
export struct InputSettingsPage {
  @State scheme: string = 'pinyin26';
  @State fuzzy: string[] = [];
  @State correction: boolean = true;
  @State holdSelections: boolean = true;
  @State followUps: boolean = true;
  @State fullWidth: boolean = true;
  @State englishInChinese: boolean = true;
  @State learning: boolean = true;
  @State spScheme: string = 'xiaohe';
  @State spRaw: boolean = false;
  @State wubiMixed: boolean = true;
  @State tradVariant: string = 'taiwan';

  aboutToAppear(): void {
    this.scheme = ImePrefs.scheme();
    this.fuzzy = ImePrefs.fuzzyRules();
    this.correction = ImePrefs.optionFlag('spellingCorrection', true);
    this.holdSelections = ImePrefs.optionFlag('holdSelections', true);
    this.followUps = ImePrefs.optionFlag('followUps', true);
    this.fullWidth = ImePrefs.fullWidthPunctuation();
    this.englishInChinese = ImePrefs.optionFlag('englishInChinese', true);
    this.learning = ImePrefs.optionFlag('learning', true);
    this.spScheme = ImePrefs.shuangpinScheme();
    this.spRaw = ImePrefs.shuangpinRaw();
    this.wubiMixed = ImePrefs.wubiMixed();
    this.tradVariant = ImePrefs.getStored('tradVariant', 'taiwan');
  }

  /** 单个布尔选项：写盘 + 重交 InputOptions */
  private setOption(storedKey: string, on: boolean): void {
    ImePrefs.setOptionFlag(storedKey, on);
    ImeSession.applyOptions();
  }

  private fuzzyLabel(name: string): string {
    return name.replace('_', ' = ');
  }

  build() {
    Scroll() {
      Column() {
        SetGroupTitle({ label: '中文输入方案' })
        SetGroup() {
          Flex({ wrap: FlexWrap.Wrap, space: { main: LengthMetrics.vp(8),
            cross: LengthMetrics.vp(8) } }) {
            ForEach(SCHEME_CHIPS, (chip: string[]) => {
              SetChip({
                label: chip[1],
                selected: this.scheme === chip[0],
                onPick: (): void => {
                  this.scheme = chip[0];
                  ImeSession.selectScheme(chip[0]);
                }
              })
            }, (chip: string[]) => chip[0])
          }
          .width('100%')
          .padding(14)
        }
        SetFoot({ label: '英文都用全键盘；日语罗马音在输入方式面板里切（测试版）。' })

        SetGroupTitle({ label: '双拼' })
        SetGroup() {
          Flex({ wrap: FlexWrap.Wrap, space: { main: LengthMetrics.vp(8),
            cross: LengthMetrics.vp(8) } }) {
            ForEach(SHUANGPIN_SCHEMES, (chip: string[]) => {
              SetChip({
                label: chip[1],
                selected: this.scheme === 'shuangpin' && this.spScheme === chip[0],
                onPick: (): void => {
                  this.spScheme = chip[0];
                  ImePrefs.setShuangpinScheme(chip[0]);
                  if (this.scheme === 'shuangpin') {
                    ImeSession.applyScheme('shuangpin');
                  }
                }
              })
            }, (chip: string[]) => `sp_${chip[0]}`)
          }
          .width('100%')
          .padding({ left: 14, right: 14, top: 14, bottom: 6 })

          SetSwitchRow({
            title: '组句里显示敲的键',
            desc: '关着时双拼组句展开成全拼',
            on: this.spRaw,
            index: 0,
            total: 1,
            onChange: (on: boolean): void => {
              this.spRaw = on;
              ImePrefs.setShuangpinRaw(on);
              if (this.scheme === 'shuangpin') {
                ImeSession.applyScheme('shuangpin');
              }
            }
          })
        }
        SetFoot({ label: '选了方案后要在上面切到「双拼」才生效。' })

        SetGroupTitle({ label: '五笔' })
        SetGroup() {
          SetSwitchRow({
            title: '与拼音混输',
            desc: '编码打全的五笔候选排前面，拼音也能打',
            on: this.wubiMixed,
            index: 0,
            total: 1,
            onChange: (on: boolean): void => {
              this.wubiMixed = on;
              ImePrefs.setWubiMixed(on);
              if (this.scheme === 'wubi86') {
                ImeSession.applyScheme('wubi86');
              }
            }
          })
        }

        SetGroupTitle({ label: '拼音' })
        SetGroup() {
          Flex({ wrap: FlexWrap.Wrap, space: { main: LengthMetrics.vp(8),
            cross: LengthMetrics.vp(8) } }) {
            ForEach(FUZZY_NAMES, (name: string) => {
              SetChip({
                label: this.fuzzyLabel(name),
                selected: this.fuzzy.indexOf(name) >= 0,
                onPick: (): void => {
                  const idx = this.fuzzy.indexOf(name);
                  if (idx >= 0) {
                    this.fuzzy.splice(idx, 1);
                  } else {
                    this.fuzzy.push(name);
                  }
                  ImePrefs.setFuzzyRules(this.fuzzy);
                  ImeSession.applyOptions();
                }
              })
            }, (name: string) => `fz_${name}`)
          }
          .width('100%')
          .padding({ left: 14, right: 14, top: 14, bottom: 6 })

          SetSwitchRow({
            title: '拼写纠错',
            desc: '敲错一两个键也出你想要的词',
            on: this.correction,
            index: 0,
            total: 3,
            onChange: (on: boolean): void => {
              this.correction = on;
              this.setOption('spellingCorrection', on);
            }
          })
          SetSwitchRow({
            title: '分次选词先不上屏',
            desc: '长句分几次选，选完一起上屏',
            on: this.holdSelections,
            index: 1,
            total: 3,
            onChange: (on: boolean): void => {
              this.holdSelections = on;
              this.setOption('holdSelections', on);
            }
          })
          SetSwitchRow({
            title: '上屏后联想',
            desc: '词上屏后接着给可能跟在后面的词',
            on: this.followUps,
            index: 2,
            total: 3,
            onChange: (on: boolean): void => {
              this.followUps = on;
              this.setOption('followUps', on);
            }
          })
        }

        SetGroupTitle({ label: '输出' })
        SetGroup() {
          SetSwitchRow({
            title: '中文标点全角',
            desc: '中文键盘的标点出，。',
            on: this.fullWidth,
            index: 0,
            total: 3,
            onChange: (on: boolean): void => {
              this.fullWidth = on;
              ImePrefs.setFullWidthPunctuation(on);
              ImeSession.applyOptions();
            }
          })
          SetSwitchRow({
            title: '打拼音时给英文词',
            on: this.englishInChinese,
            index: 1,
            total: 3,
            onChange: (on: boolean): void => {
              this.englishInChinese = on;
              this.setOption('englishInChinese', on);
            }
          })
          Row() {
            Text('繁体字形')
              .fontSize(16)
              .fontColor($r('app.color.set_text'))
            Blank()
            Row({ space: 6 }) {
              ForEach(TRAD_VARIANTS, (variant: string[]) => {
                Text(variant[1])
                  .fontSize(14)
                  .fontColor(this.tradVariant === variant[0]
                    ? $r('app.color.set_brand') : $r('app.color.set_sub'))
                  .padding({ left: 10, right: 10, top: 5, bottom: 5 })
                  .borderRadius(8)
                  .backgroundColor(this.tradVariant === variant[0]
                    ? $r('app.color.set_brand_soft') : Color.Transparent)
                  .onClick((): void => {
                    this.tradVariant = variant[0];
                    ImePrefs.setStored('tradVariant', variant[0]);
                    ImeSession.applyOptions();
                  })
              }, (variant: string[]) => variant[0])
            }
          }
          .width('100%')
          .height(48)
          .padding({ left: 14, right: 14 })
        }

        SetGroupTitle({ label: '学习' })
        SetGroup() {
          SetSwitchRow({
            title: '学习输入习惯',
            desc: '关了不再记新的，已学的照常参与排序',
            on: this.learning,
            index: 0,
            total: 1,
            onChange: (on: boolean): void => {
              this.learning = on;
              this.setOption('learning', on);
            }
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
