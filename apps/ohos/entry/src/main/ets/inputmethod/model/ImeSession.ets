/**
 * 按键动作统一入口：所有子组件的按键都调到这里，再由它写 AppStorage、
 * 调 ImeEngine 出候选、经 PanelController 上屏。UI 组件不直接碰框架接口。
 */
import { inputMethod } from '@kit.IMEKit';
import { pasteboard } from '@kit.BasicServicesKit';
import { ImeEngine } from './ImeEngine';
import { ClipItem, ImeState, PhraseItem } from './ImeState';
import { PanelController } from './PanelController';

export class ImeSession {
  /** 九宫格数字组字标记：与 26 键字母组字共用 ImeEngine.code，显示走 toDigits */
  private static isT9Mode(): boolean {
    return AppStorage.get<string>(ImeState.MODE) === ImeState.MODE_NINE
      || AppStorage.get<string>(ImeState.PREV_MODE) === ImeState.MODE_NINE;
  }

  /** 注册会话复位；在 InputMethodService.onCreate 里调用 */
  public static init(): void {
    ImeState.init();
    PanelController.resetHook = (): void => {
      ImeState.resetSession();
      ImeEngine.reset();
    };
  }

  /** 清空组字与候选（重输键） */
  public static reinput(): void {
    ImeEngine.reset();
    ImeState.setCode('');
  }

  /** 提示条（语音/翻译未配置）只是提示，一旦真的开始敲键盘就退回原键盘形态 */
  private static exitNotice(): void {
    const cur = ImeState.mode();
    if (cur === ImeState.MODE_VOICE_NOTICE || cur === ImeState.MODE_TRANSLATE_NOTICE) {
      ImeSession.backToPrevMode();
    }
  }

  /** 26 键字母 */
  public static inputChar(ch: string): void {
    ImeSession.exitNotice();
    const chinese = AppStorage.get<boolean>(ImeState.CHINESE) ?? true;
    if (!chinese) {
      const shift = AppStorage.get<boolean>(ImeState.SHIFT) ?? false;
      const c = shift ? ch.toUpperCase() : ch.toLowerCase();
      if (shift) {
        // 一次性大写：上屏一个字母后自动回落
        AppStorage.setOrCreate(ImeState.SHIFT, false);
      }
      ImeSession.commit(c);
      return;
    }
    ImeEngine.code += ch.toLowerCase();
    ImeSession.refresh();
  }

  /** 九宫格数字键 */
  public static inputT9(digit: string): void {
    ImeSession.exitNotice();
    const chinese = AppStorage.get<boolean>(ImeState.CHINESE) ?? true;
    if (!chinese) {
      // 前端兜底：英文态九宫格直接上屏数字
      ImeSession.commit(digit);
      return;
    }
    ImeEngine.code += digit;
    ImeSession.refresh();
  }

  /** 分词键：组字中插入分词点，未组字无操作 */
  public static split(): void {
    ImeSession.exitNotice();
    if (ImeEngine.code.length === 0) {
      return;
    }
    ImeEngine.code += "'";
    ImeSession.refresh();
  }

  /** 标点键：组字中先上屏首选再上标点 */
  public static inputPunct(raw: string): void {
    ImeSession.exitNotice();
    if (ImeEngine.code.length > 0) {
      ImeSession.selectCandidate(0);
    }
    ImeSession.commit(ImeSession.mapPunct(raw));
  }

  /** 中英文标点映射：中文态输出全角 */
  public static mapPunct(raw: string): string {
    const chinese = AppStorage.get<boolean>(ImeState.CHINESE) ?? true;
    if (!chinese) {
      return raw === '。' ? '.' : raw;
    }
    if (raw === ',') {
      return '，';
    }
    if (raw === '?') {
      return '？';
    }
    if (raw === '!') {
      return '！';
    }
    return raw;
  }

  /** 退格：组字中缩码，否则删输入框字符 */
  public static backspace(): void {
    ImeSession.exitNotice();
    if (ImeEngine.code.length > 0) {
      ImeEngine.code = ImeEngine.code.substring(0, ImeEngine.code.length - 1);
      ImeState.setCode(ImeEngine.code);
      if (ImeEngine.code.length > 0) {
        ImeSession.refresh();
      }
      return;
    }
    PanelController.deleteForward(1);
  }

  /** 空格：组字中上首选，否则上空格 */
  public static space(): void {
    ImeSession.exitNotice();
    if (ImeEngine.code.length > 0) {
      ImeSession.selectCandidate(0);
      return;
    }
    ImeSession.commit(' ');
  }

  /** 回车：组字中上首选，否则按输入框的回车类型发送 */
  public static enter(): void {
    ImeSession.exitNotice();
    if (ImeEngine.code.length > 0) {
      const cands = ImeState.candidates();
      if (cands.length > 0) {
        ImeSession.commit(cands[0]);
      } else {
        ImeSession.commit(ImeEngine.code);
      }
      return;
    }
    PanelController.sendEnter();
  }

  /** 点选候选（index 从 0 起，0 是首选） */
  public static selectCandidate(index: number): void {
    const word = ImeState.candidates()[index];
    if (word === undefined) {
      return;
    }
    ImeSession.commit(word);
  }

  /** 直接上屏（符号 / 表情 / 剪贴板 / 常用语）；未锁定时上屏一个就回键盘 */
  public static commitRaw(text: string): void {
    ImeSession.commit(text);
    const mode = ImeState.mode();
    const panelMode = mode === ImeState.MODE_SYMBOL || mode === ImeState.MODE_EMOJI;
    if (ImeEngine.code.length === 0 && panelMode
      && !(AppStorage.get<boolean>(ImeState.SYMBOL_LOCK) ?? false)) {
      ImeSession.backToPrevMode();
    }
  }

  /** 上屏并留在面板里（表情面板按原型：上屏后留在面板） */
  public static commitKeep(text: string): void {
    ImeSession.commit(text);
  }

  /** 大写键：英文态切换大小写 */
  public static toggleShift(): void {
    ImeSession.exitNotice();
    const cur = AppStorage.get<boolean>(ImeState.SHIFT) ?? false;
    AppStorage.setOrCreate(ImeState.SHIFT, !cur);
  }

  /** 中 / 英切换：英文统一 26 键，切回中文时回到原来的中文形态（九宫格方案回九宫格） */
  public static toggleChinese(): void {
    const cur = AppStorage.get<boolean>(ImeState.CHINESE) ?? true;
    const next = !cur;
    const mode = ImeState.mode();
    AppStorage.setOrCreate(ImeState.CHINESE, next);
    ImeEngine.reset();
    ImeState.setCode('');
    if (!next) {
      // 记下当前中文键盘形态；数字键盘、面板等临时形态不当成中文形态
      if (mode === ImeState.MODE_NINE || mode === ImeState.MODE_QWERTY) {
        AppStorage.setOrCreate(ImeState.ZH_MODE, mode);
      }
      AppStorage.setOrCreate(ImeState.MODE, ImeState.MODE_QWERTY);
      AppStorage.setOrCreate(ImeState.PREV_MODE, ImeState.MODE_QWERTY);
      AppStorage.setOrCreate(ImeState.SHIFT, false);
    } else {
      let back = AppStorage.get<string>(ImeState.ZH_MODE) ?? ImeState.MODE_QWERTY;
      if (back !== ImeState.MODE_NINE && back !== ImeState.MODE_QWERTY) {
        back = ImeState.MODE_QWERTY;
      }
      AppStorage.setOrCreate(ImeState.MODE, back);
      AppStorage.setOrCreate(ImeState.PREV_MODE, back);
    }
    inputMethod.switchCurrentInputMethodSubtype({
      id: next ? 'chinesePinyin' : 'english',
      name: $r('app.media.foreground').bundleName,
      locale: next ? 'zh-CN' : 'en-US',
      language: next ? 'chinese' : 'english',
    }).catch((): void => {
    });
  }

  /** 切换键盘形态（26 键 ↔ 九宫格 ↔ 面板）；面板类形态记下来源便于返回 */
  public static setMode(mode: string): void {
    const cur = ImeState.mode();
    if (cur === mode) {
      return;
    }
    const curIsBase = cur === ImeState.MODE_QWERTY || cur === ImeState.MODE_NINE;
    // 面板的返回目标：基础键盘，或数字九宫格（从它进的列表返回不跳过它）；
    // 26 键符号键盘不作为返回目标——从它进列表时保持 PREV 为其基础键盘
    if (curIsBase || cur === ImeState.MODE_NUMBER) {
      AppStorage.setOrCreate(ImeState.PREV_MODE, cur);
    }
    // 进数字九宫格记住依托的基础键盘；只有基础键盘切换才覆盖 PREV，
    // 否则数字键盘自己的「返回」退不回进它之前的九宫格 / 26 键
    if (mode === ImeState.MODE_NUMBER && curIsBase) {
      AppStorage.setOrCreate(ImeState.PAD_BASE, cur);
    }
    if (mode === ImeState.MODE_QWERTY || mode === ImeState.MODE_NINE) {
      AppStorage.setOrCreate(ImeState.PREV_MODE, mode);
    }
    AppStorage.setOrCreate(ImeState.MODE, mode);
    AppStorage.setOrCreate(ImeState.CLIP_OPEN, -1);
    PanelController.applyKeyboardScale();
  }

  /** 面板返回键：回进入前的键盘形态 */
  public static backToPrevMode(): void {
    let prev = AppStorage.get<string>(ImeState.PREV_MODE) ?? ImeState.MODE_QWERTY;
    // 26 键符号键盘不作为面板的返回目标（跳过回 26 键）；数字九宫格要保留
    if (prev !== ImeState.MODE_QWERTY && prev !== ImeState.MODE_NINE
      && prev !== ImeState.MODE_NUMBER) {
      prev = ImeState.MODE_QWERTY;
    }
    AppStorage.setOrCreate(ImeState.MODE, prev);
    // 退回数字九宫格后，它下一次「返回」回它依托的基础键盘，
    // 避免 PREV 还停在自己身上、再按返回出不去
    if (prev === ImeState.MODE_NUMBER) {
      AppStorage.setOrCreate(ImeState.PREV_MODE,
        AppStorage.get<string>(ImeState.PAD_BASE) ?? ImeState.MODE_QWERTY);
    }
    AppStorage.setOrCreate(ImeState.CLIP_OPEN, -1);
    PanelController.applyKeyboardScale();
  }

  /** 切换键盘（26 键 ↔ 九宫格） */
  public static switchKeyboard(): void {
    const cur = ImeState.mode();
    const next = cur === ImeState.MODE_NINE ? ImeState.MODE_QWERTY : ImeState.MODE_NINE;
    AppStorage.setOrCreate(ImeState.MODE, next);
    AppStorage.setOrCreate(ImeState.PREV_MODE, next);
    // 中文态下的形态切换要记住，切回中文时回这里
    if (AppStorage.get<boolean>(ImeState.CHINESE) ?? true) {
      AppStorage.setOrCreate(ImeState.ZH_MODE, next);
    }
    PanelController.applyKeyboardScale();
  }

  /** 收起键盘：回 26 键形态并通知框架 */
  public static collapse(): void {
    AppStorage.setOrCreate(ImeState.MODE, ImeState.MODE_QWERTY);
    AppStorage.setOrCreate(ImeState.PREV_MODE, ImeState.MODE_QWERTY);
    ImeState.setCode('');
    PanelController.hidePanel();
  }

  /** 打开符号面板并定位分类 */
  public static openSymbol(cat: number): void {
    AppStorage.setOrCreate(ImeState.SYMBOL_CAT, cat);
    ImeSession.setMode(ImeState.MODE_SYMBOL);
  }

  /** 进 26 键符号键盘（「符」键）；里面的「更多」再进完整符号面板 */
  public static openSymbolPad(): void {
    ImeSession.setMode(ImeState.MODE_SYMBOL_PAD);
  }

  /** 进数字九宫格（「123」键）；返回键回进入前的键盘形态 */
  public static openNumberPad(): void {
    ImeSession.setMode(ImeState.MODE_NUMBER);
  }

  /** 打开表情面板（可指定 Emoji / 颜文字） */
  public static openEmoji(tab: number): void {
    AppStorage.setOrCreate(ImeState.EMOJI_TAB, tab);
    ImeSession.setMode(ImeState.MODE_EMOJI);
  }

  /** 打开剪贴板并读一次系统剪贴板 */
  public static openClipboard(tab: number): void {
    AppStorage.setOrCreate(ImeState.CLIP_TAB, tab);
    ImeSession.setMode(ImeState.MODE_CLIPBOARD);
    ImeSession.syncPasteboard();
  }

  /** 打开功能面板 */
  public static openFunctions(tab: number): void {
    AppStorage.setOrCreate(ImeState.FN_TAB, tab);
    ImeSession.setMode(ImeState.MODE_FUNCTIONS);
  }

  /** 打开输入方式 */
  public static openPicker(): void {
    ImeSession.setMode(ImeState.MODE_PICKER);
  }

  /** 打开定制工具栏 */
  public static openToolbarTune(): void {
    ImeSession.setMode(ImeState.MODE_TOOLBAR_TUNE);
  }

  /** 打开键盘高度调节 */
  public static openResize(): void {
    ImeSession.setMode(ImeState.MODE_RESIZE);
  }

  /** 打开滑动选词（对剪贴板里的一段文字） */
  public static openPieces(text: string): void {
    AppStorage.setOrCreate(ImeState.PIECE_TEXT, text);
    ImeSession.setMode(ImeState.MODE_PIECES);
  }

  /** 打开添加常用语 */
  public static openPhraseEditor(): void {
    AppStorage.setOrCreate(ImeState.PHRASE_DRAFT, '');
    AppStorage.setOrCreate(ImeState.PHRASE_CODE, '');
    ImeSession.setMode(ImeState.MODE_PHRASE_EDIT);
  }

  /** 切换输入方案 */
  public static selectScheme(id: string): void {
    AppStorage.setOrCreate(ImeState.SCHEME, id);
    // 26 键 / 九宫格两种形态跟着方案走，其余方案先按 26 键画
    const mode = id === 'pinyin9' ? ImeState.MODE_NINE : ImeState.MODE_QWERTY;
    AppStorage.setOrCreate(ImeState.MODE, mode);
    AppStorage.setOrCreate(ImeState.PREV_MODE, mode);
    if (AppStorage.get<boolean>(ImeState.CHINESE) ?? true) {
      AppStorage.setOrCreate(ImeState.ZH_MODE, mode);
    }
  }

  /** 键盘高度缩放（0.8–1.3），并让面板跟着改高 */
  public static setKeyboardScale(scale: number): void {
    const v = Math.min(1.3, Math.max(0.8, scale));
    AppStorage.setOrCreate(ImeState.KB_SCALE, v);
    PanelController.applyKeyboardScale();
  }

  /** 工具开关（繁体 / 左手 / 震动 / 气泡 / 全面屏 / 保留中文） */
  public static toggleBool(key: string): void {
    const cur = AppStorage.get<boolean>(key) ?? false;
    AppStorage.setOrCreate(key, !cur);
  }

  // ---------- 剪贴板 ----------

  /** 读系统剪贴板并并入列表（去重，最多 1000 条） */
  public static syncPasteboard(): void {
    try {
      pasteboard.getSystemPasteboard().getData().then((data: pasteboard.PasteData): void => {
        try {
          const text = data.getPrimaryText();
          if (text !== undefined && text.length > 0) {
            ImeSession.addClip(text);
          }
        } catch (err) {
          // 取不到文本就当剪贴板为空
        }
      }).catch((): void => {
      });
    } catch (err) {
      // 没有权限或设备不支持时保留本地列表
    }
  }

  /** 加入一条剪贴板记录（同文置顶） */
  public static addClip(text: string): void {
    const list = ImeState.clips().slice();
    const idx = list.findIndex((c: ClipItem): boolean => c.text === text);
    if (idx >= 0) {
      list.splice(idx, 1);
    }
    list.unshift(new ClipItem(text, Date.now()));
    AppStorage.setOrCreate<ClipItem[]>(ImeState.CLIPS, list.slice(0, 1000));
  }

  public static removeClip(index: number): void {
    const list = ImeState.clips().slice();
    if (index < 0 || index >= list.length) {
      return;
    }
    list.splice(index, 1);
    AppStorage.setOrCreate<ClipItem[]>(ImeState.CLIPS, list);
    AppStorage.setOrCreate(ImeState.CLIP_OPEN, -1);
  }

  public static clearClips(): void {
    AppStorage.setOrCreate<ClipItem[]>(ImeState.CLIPS, []);
    AppStorage.setOrCreate(ImeState.CLIP_OPEN, -1);
  }

  /** 整条写回系统剪贴板（复制按钮） */
  public static copyToPasteboard(text: string): void {
    try {
      const data = pasteboard.createData(pasteboard.MIMETYPE_TEXT_PLAIN, text);
      pasteboard.getSystemPasteboard().setData(data).catch((): void => {
      });
    } catch (err) {
    }
  }

  // ---------- 常用语 ----------

  public static addPhrase(text: string, code: string): void {
    const body = text.trim();
    if (body.length === 0) {
      return;
    }
    const list = ImeState.phrases().slice();
    list.unshift(new PhraseItem(body, code.trim().toLowerCase(), '默认'));
    AppStorage.setOrCreate<PhraseItem[]>(ImeState.PHRASES, list);
  }

  public static removePhrase(index: number): void {
    const list = ImeState.phrases().slice();
    if (index < 0 || index >= list.length) {
      return;
    }
    list.splice(index, 1);
    AppStorage.setOrCreate<PhraseItem[]>(ImeState.PHRASES, list);
  }

  // ---------- 工具栏 ----------

  public static addTool(id: string): void {
    const list = (AppStorage.get<string[]>(ImeState.TOOLS) ?? []).slice();
    if (list.indexOf(id) >= 0) {
      return;
    }
    list.push(id);
    AppStorage.setOrCreate<string[]>(ImeState.TOOLS, list);
  }

  public static removeTool(id: string): void {
    const list = (AppStorage.get<string[]>(ImeState.TOOLS) ?? []).filter((t: string): boolean => t !== id);
    AppStorage.setOrCreate<string[]>(ImeState.TOOLS, list);
  }

  public static resetTools(): void {
    AppStorage.setOrCreate<string[]>(ImeState.TOOLS, ImeState.DEFAULT_TOOLS.slice());
  }

  /** 组字刷新：出候选、写显示串 */
  public static refresh(): void {
    const isT9 = ImeSession.isT9Mode();
    const code = ImeEngine.code;
    ImeState.setCode(code);
    AppStorage.setOrCreate(ImeState.PREEDIT, ImeEngine.preedit(code, isT9));
    AppStorage.setOrCreate<string[]>(ImeState.CANDIDATE_KEY, ImeEngine.suggest(code, isT9));
  }

  /** 上屏并收尾：组字串、候选清空 */
  private static commit(text: string): void {
    PanelController.insertText(text);
    ImeEngine.reset();
    ImeState.setCode('');
  }
}
