/**
 * 输入法面板唯一入口页：挂在 SOFT_KEYBOARD Panel 上。
 * 单入口 + 子组件组合：组字时候选条替换工具栏（K1↔K2），其余形态整块换成覆盖面板
 * （符号 / 候选展开 / 表情 / 剪贴板 / 输入方式 / 功能 / 定制工具栏 / 键盘高度）。
 * 状态全部在 AppStorage，这里只按取到的模式决定挂哪个子组件。
 */
import { TopBar } from '../components/TopBar';
import { CandidateBar } from '../components/CandidateBar';
import { QwertyKeyboard } from '../components/QwertyKeyboard';
import { ZhuyinKeyboard } from '../components/ZhuyinKeyboard';
import { NineKeyKeyboard } from '../components/NineKeyKeyboard';
import { SymbolPadKeyboard } from '../components/SymbolPadKeyboard';
import { SymbolPanel } from '../components/SymbolPanel';
import { CandidateExpand } from '../components/CandidateExpand';
import { EmojiPanel } from '../components/EmojiPanel';
import { ClipboardPanel } from '../components/ClipboardPanel';
import { PhraseEditor } from '../components/PhraseEditor';
import { PiecesPanel } from '../components/PiecesPanel';
import { KeyboardPicker } from '../components/KeyboardPicker';
import { FunctionsPanel } from '../components/FunctionsPanel';
import { ToolbarTune } from '../components/ToolbarTune';
import { ResizeOverlay } from '../components/ResizeOverlay';
import { NoticeBar } from '../components/NoticeBar';
import { SettingsPanel } from '../components/SettingsPanel';
import { TranslateBar } from '../components/TranslateBar';
import { VoicePanel } from '../components/VoicePanel';
import { OhosBottomBar } from '../components/OhosBottomBar';
import { HandwritePanel } from '../components/HandwritePanel';
import { ImeState } from '../model/ImeState';
import { ImeSession } from '../model/ImeSession';

@Entry
@Component
struct ImePanel {
  @StorageLink(ImeState.MODE) mode: string = ImeState.MODE_QWERTY;
  @StorageLink(ImeState.HAS_COMPOSITION) hasComposition: boolean = false;
  /** 有没有候选（组字候选或上屏后的联想词）：只订阅布尔不订阅候选数组——
   *  数组每键换新实例，订阅它会把整页（含键盘）每键重建一遍 */
  @StorageProp(ImeState.HAS_CANDIDATES) hasCandidates: boolean = false;
  /** 开源鸿蒙适配：开着时键盘区下方挂自画底栏（左切输入法、右手写） */
  @StorageProp(ImeState.FULL_FIT) ohosFit: boolean = false;
  @StorageProp(ImeState.PAL_BOARD) palBoard: string = '#E7EBE3';
  /** 注音方案（中文态）画注音大千键盘，英文态仍回 26 键 */
  @StorageProp(ImeState.SCHEME) scheme: string = 'pinyin26';
  @StorageProp(ImeState.CHINESE) chinese: boolean = true;

  /** 基础 26 键位形态该画哪块键盘 */
  private useZhuyin(): boolean {
    return this.scheme === 'zhuyin' && this.chinese;
  }

  onPageShow(): void {
    // 首次挂载兜底初始化（PanelController.onCreate 里也会调）
    ImeSession.init();
  }

  /** 键盘形态（含提示条、翻译条与高度调节）才画工具栏区与字母键 */
  private isKeyboardMode(): boolean {
    return this.mode === ImeState.MODE_QWERTY
      || this.mode === ImeState.MODE_NINE || this.mode === ImeState.MODE_NUMBER
      || this.mode === ImeState.MODE_SYMBOL_PAD
      || this.mode === ImeState.MODE_RESIZE
      || this.mode === ImeState.MODE_VOICE_NOTICE
      || this.mode === ImeState.MODE_TRANSLATE_NOTICE
      || this.mode === ImeState.MODE_TRANSLATE;
  }

  /** 底栏是全局的：只要开了开源鸿蒙适配，所有形态（含各覆盖面板）都挂在最下面 */
  private wantsBottomBar(): boolean {
    return this.ohosFit;
  }

  build() {
    Column() {
      // 内容层：覆盖面板都是 height('100%')，底栏要全局挂在它们下面，
      // 必须给它们一个 layoutWeight(1) 的容器按剩余高度撑，不然底栏被挤出面板看不见
      Column() {
        if (this.mode === ImeState.MODE_VOICE) {
          VoicePanel()
        } else if (this.mode === ImeState.MODE_HANDWRITE) {
          // 手写态保留顶栏：无候选时是工具栏（含「键盘」项回键盘），有识别候选时换成候选条。
          // 手写面板本身只画书写区，不再自带状态行/底部功能行。
          if (this.hasCandidates) {
            CandidateBar()
          } else {
            TopBar()
          }
          HandwritePanel()
        } else if (this.isKeyboardMode()) {
          // 顶区：提示条 > 翻译条 > 候选条 > 工具栏
          if (this.mode === ImeState.MODE_VOICE_NOTICE || this.mode === ImeState.MODE_TRANSLATE_NOTICE) {
            NoticeBar()
          } else if (this.mode === ImeState.MODE_TRANSLATE) {
            TranslateBar()
          } else if (this.hasComposition || this.hasCandidates) {
            // 候选条也罩住上屏后的联想词：词刚上屏时组句已结束（HAS_COMPOSITION false），
            // 但引擎在帧候选里接着给了联想词——之前只看 HAS_COMPOSITION，
            // 候选条一上屏就被工具栏顶掉，联想永远看不见
            CandidateBar()
          } else {
            TopBar()
          }

          if (this.mode === ImeState.MODE_RESIZE) {
            ResizeOverlay()
            if (this.useZhuyin()) {
              ZhuyinKeyboard()
            } else {
              QwertyKeyboard()
            }
          } else if (this.mode === ImeState.MODE_NINE || this.mode === ImeState.MODE_NUMBER) {
            NineKeyKeyboard()
          } else if (this.mode === ImeState.MODE_SYMBOL_PAD) {
            SymbolPadKeyboard()
          } else if (this.useZhuyin()) {
            ZhuyinKeyboard()
          } else {
            QwertyKeyboard()
          }
        } else if (this.mode === ImeState.MODE_SYMBOL) {
          SymbolPanel()
        } else if (this.mode === ImeState.MODE_EXPAND) {
          CandidateExpand()
        } else if (this.mode === ImeState.MODE_EMOJI) {
          EmojiPanel()
        } else if (this.mode === ImeState.MODE_CLIPBOARD) {
          ClipboardPanel()
        } else if (this.mode === ImeState.MODE_PHRASE_EDIT) {
          PhraseEditor()
        } else if (this.mode === ImeState.MODE_PIECES) {
          PiecesPanel()
        } else if (this.mode === ImeState.MODE_PICKER) {
          KeyboardPicker()
        } else if (this.mode === ImeState.MODE_FUNCTIONS) {
          FunctionsPanel()
        } else if (this.mode === ImeState.MODE_TOOLBAR_TUNE) {
          ToolbarTune()
        } else if (this.mode === ImeState.MODE_SETTINGS) {
          SettingsPanel()
        } else {
          QwertyKeyboard()
        }
      }
      .width('100%')
      .layoutWeight(1)

      // 开源鸿蒙适配底栏：商业版鸿蒙的系统底栏在这里不存在，自画补上
      if (this.wantsBottomBar()) {
        OhosBottomBar()
      }
    }
    .width('100%')
    .height('100%')
    .backgroundColor(this.palBoard)
  }
}
