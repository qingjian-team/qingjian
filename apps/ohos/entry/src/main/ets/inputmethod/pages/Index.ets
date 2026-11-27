/**
 * 输入法面板唯一入口页：挂在 SOFT_KEYBOARD Panel 上。
 * 单入口 + 子组件组合：组字时候选条替换工具栏（K1↔K2），其余形态整块换成覆盖面板
 * （符号 / 候选展开 / 表情 / 剪贴板 / 输入方式 / 功能 / 定制工具栏 / 键盘高度）。
 * 状态全部在 AppStorage，这里只按取到的模式决定挂哪个子组件。
 */
import { TopBar } from '../components/TopBar';
import { CandidateBar } from '../components/CandidateBar';
import { QwertyKeyboard } from '../components/QwertyKeyboard';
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
import { ImeState } from '../model/ImeState';
import { ImeSession } from '../model/ImeSession';

@Entry
@Component
struct ImePanel {
  @StorageLink(ImeState.MODE) mode: string = ImeState.MODE_QWERTY;
  @StorageLink(ImeState.HAS_COMPOSITION) hasComposition: boolean = false;
  @StorageProp(ImeState.PAL_BOARD) palBoard: string = '#E7EBE3';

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

  build() {
    Column() {
      if (this.mode === ImeState.MODE_VOICE) {
        VoicePanel()
      } else if (this.isKeyboardMode()) {
        // 顶区：提示条 > 翻译条 > 候选条 > 工具栏
        if (this.mode === ImeState.MODE_VOICE_NOTICE || this.mode === ImeState.MODE_TRANSLATE_NOTICE) {
          NoticeBar()
        } else if (this.mode === ImeState.MODE_TRANSLATE) {
          TranslateBar()
        } else if (this.hasComposition) {
          CandidateBar()
        } else {
          TopBar()
        }

        if (this.mode === ImeState.MODE_RESIZE) {
          ResizeOverlay()
          QwertyKeyboard()
        } else if (this.mode === ImeState.MODE_NINE || this.mode === ImeState.MODE_NUMBER) {
          NineKeyKeyboard()
        } else if (this.mode === ImeState.MODE_SYMBOL_PAD) {
          SymbolPadKeyboard()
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
    .height('100%')
    .backgroundColor(this.palBoard)
  }
}
