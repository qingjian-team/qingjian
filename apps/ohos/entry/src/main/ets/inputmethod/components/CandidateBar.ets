/**
 * 候选条（原型 K2）：组字时整条替换工具栏。M2 起内容是 Rust 渲染器画好的位图
 * （renderStrip + copyStrip → PixelMap，命中区与拼音行位置来自 StripMeta），
 * 引擎没装好或画不出来时退回 ArkTS 自画（快照里带的帧数据）。
 * 右端 › 进候选展开；点候选上屏、点译文上译文、点拼音行挪光标。
 *
 * 布局对标安卓 CandidateStrip：条高 = 62 × max(1, 候选字号档)，工具栏同高；
 * 位图按 1:1（px ↔ vp×density）原尺寸贴，拼音行钉在视口顶端不随候选滚动，
 * 候选 + 译文那截在 Scroll 里横滑。长按候选弹译词气泡（盖在键盘第一行上）。
 *
 * 只订阅 ImeState.STRIP 一个键，位图与命中区来自同一份快照，一次按键一次重建。
 */
import { ImeSession } from '../model/ImeSession';
import { ImeState } from '../model/ImeState';
import { NativeCandidate, NativeStripHit, NativeStripMeta } from '../model/Native';
import { BubbleItem, CandidateBubble } from '../model/CandidateBubble';
import { EXPAND_SLOT_VP, StripRenderer, StripSnapshot } from '../model/StripRenderer';
import { PanelController } from '../model/PanelController';
import { Glyph } from './Glyph';

/** 面板密度：位图像素 ↔ vp 的换算（PanelController 算好的 DPI） */
function density(): number {
  return PanelController.densityDPI > 0 ? PanelController.densityDPI / 160 : 3;
}

@Component
export struct CandidateBar {
  /** 位图 + 命中区 + 兜底帧数据的一帧快照 */
  @StorageLink(ImeState.STRIP) strip: StripSnapshot | null = null;
  @StorageProp(ImeState.PAL_KEY) palKey: string = '#FFFFFF';
  @StorageProp(ImeState.PAL_TEXT) palText: string = '#272727';
  @StorageProp(ImeState.PAL_GLOSS) palGloss: string = '#595959';
  @StorageProp(ImeState.PAL_BRAND) palBrand: string = '#6E9237';
  @StorageProp(ImeState.PAL_PRESSED) palPressed: string = '#D3D7CC';
  @StorageProp(ImeState.PAL_ON_BRAND) palOnBrand: string = '#1F221A';
  @StorageProp(ImeState.PAL_SHADOW) palShadow: string = '#BDC1BA';
  @StorageProp(ImeState.PAL_FRESH) palFresh: string = '#C2410C';
  @StorageProp(ImeState.CANDIDATE_SCALE) candScale: number = 1;
  /** 候选条只在长按气泡里用到完整候选：不订阅（数组每键都换新实例，订阅了每键多一轮重建），
   *  按需读 AppStorage */
  /** 候选行横向滚动的控制器：点击换算时取真实偏移。
   *  别用 onScroll 回调记偏移——它的第一个参数是本帧增量，当绝对偏移存的话，
   *  滚过第一屏后再点候选，命中就落回第一屏同位置的词（显示与上屏不一致）。 */
  private scroller: Scroller = new Scroller();
  /** 长按译词气泡：画在候选条下方（盖住键盘第一行），不溢出面板 */
  @State bubble: CandidateBubble | null = null;
  /** 长按中的候选下标与按下位置（vp） */
  private pressedIndex: number = -1;
  private downX: number = 0;
  private downY: number = 0;
  private holdTimer: number = -1;
  /** 按压序号：每次按下 / 抬手递增，长按计时器到期时核对，快速连点不会串到下一次 */
  private tapSeq: number = 0;
  /** 气泡选完这一下不再走普通点击 */
  private bubbleConsumed: boolean = false;

  /** 最新一帧的位图说明；没有位图时为 null */
  private meta(): NativeStripMeta | null {
    return this.strip === null ? null : this.strip.meta;
  }

  /** 完整候选（含译文 / 可删标记）：长按气泡用时现读 */
  private fullCandidates(): NativeCandidate[] {
    return AppStorage.get<NativeCandidate[]>(ImeState.CANDIDATE_FULL) ?? [];
  }

  /** 条内容高度（vp）：同安卓 62 × max(1, 字号档)，工具栏、候选条共用 */
  private contentH(): number {
    return 59 * Math.max(1, this.candScale);
  }

  /** 位图是不是「拼音行 + 候选行」两截：只有这时才钉拼音、滚候选。
   *  切不出候选（位图只有拼音行）这类退化形状走整张贴，不做两份叠加。 */
  private hasTwoRows(): boolean {
    const h = this.pinyinH();
    return h > 0 && h < this.bmpH();
  }

  /** 拼音行高（vp）：钉在视口顶端，位图里候选行以上那截 */
  private pinyinH(): number {
    const meta = this.meta();
    return meta === null ? 0 : meta.candidates_top / density();
  }

  /** 位图显示宽（vp）：1:1 原尺寸，不缩放（缩放会把字变小、命中区错位） */
  private bmpW(): number {
    const meta = this.meta();
    return meta === null ? 0 : meta.width / density();
  }

  /** 位图显示高（vp） */
  private bmpH(): number {
    const meta = this.meta();
    return meta === null ? 0 : meta.height / density();
  }

  /** 条底色：用渲染器按主题算出的 surface，位图没铺满的地方也不露白/发蓝 */
  private stripBg(): string {
    return this.strip === null ? this.palKey : this.strip.background;
  }

  /** 点在哪个候选的词上：只看 x 的词格命中（同安卓 indexAt，sense == null）。
   *  译文格不参与点击——点候选哪怕碰到下面那条译文区也上屏词本身，英文只能从长按气泡选。 */
  private wordHitAt(xPx: number): NativeStripHit | null {
    const meta = this.meta();
    if (meta === null) {
      return null;
    }
    for (const hit of meta.hits) {
      if ((hit.sense === undefined || hit.sense === null)
        && xPx >= hit.x && xPx < hit.x + hit.width) {
        return hit;
      }
    }
    return null;
  }

  /** 点在拼音行上：光标该落在第几个字之后（离哪道缝最近）；不在拼音行上为 -1 */
  private caretAt(xPx: number, yPx: number): number {
    const meta = this.meta();
    if (meta === null || meta.preedit_edges.length === 0 || yPx >= meta.candidates_top) {
      return -1;
    }
    let best = 0;
    let bestDist = Math.abs(meta.preedit_edges[0] - xPx);
    for (let i = 1; i < meta.preedit_edges.length; i++) {
      const dist = Math.abs(meta.preedit_edges[i] - xPx);
      if (dist < bestDist) {
        best = i;
        bestDist = dist;
      }
    }
    return best;
  }

  /** 候选行当前滚过的 vp（Scroller 实时取，点击坐标换算用） */
  private scrollVp(): number {
    try {
      return this.scroller.currentOffset().xOffset;
    } catch (err) {
      return 0;
    }
  }

  /** 点在钉住的拼音行上（视口坐标，拼音行不滚动）：只挪光标 */
  private onTapPinyin(vpX: number, vpY: number): void {
    const d = density();
    const caret = this.caretAt(vpX * d, vpY * d);
    if (caret >= 0) {
      ImeSession.moveCaret(caret);
    }
  }

  /** 点在候选区（Scroll 视口坐标）：只上屏候选词本身（词格按 x 命中，同安卓） */
  private onTapCandidates(vpX: number, vpY: number): void {
    const meta = this.meta();
    if (meta === null) {
      return;
    }
    const d = density();
    const xPx = (vpX + this.scrollVp()) * d;
    const hit = this.wordHitAt(xPx);
    if (hit === null) {
      return;
    }
    ImeSession.selectCandidate(hit.candidate);
  }

  /** 按下位置落在哪个候选（词格按 x 命中，同安卓 indexAt；长按弹气泡的目标） */
  private candidateAt(vpX: number, vpY: number): number {
    const meta = this.meta();
    if (meta === null) {
      return -1;
    }
    const d = density();
    const xPx = (vpX + this.scrollVp()) * d;
    const hit = this.wordHitAt(xPx);
    return hit === null ? -1 : hit.candidate;
  }

  /** 气泡内容：候选的译词（大字 + 词性/读音小字）+ 末尾「删除」 */
  private bubbleItems(index: number): BubbleItem[] {
    const out: BubbleItem[] = [];
    const cand = this.fullCandidates()[index];
    if (cand !== undefined) {
      for (const sense of cand.senses) {
        const note = [sense.pos ?? '', sense.reading ?? '']
          .filter((s: string): boolean => s.length > 0).join(' ');
        out.push(new BubbleItem(sense.text, note, sense.fresh));
      }
      if (cand.forgettable) {
        out.push(new BubbleItem('删除', '不再优先', false, true));
      }
    }
    return out;
  }

  /** 长按到点：候选有译文或可删才弹 */
  private openBubble(index: number): void {
    if (index < 0) {
      return;
    }
    const items = this.bubbleItems(index);
    if (items.length === 0) {
      return;
    }
    // 位图重画：浅底落到按住的候选上（同安卓 popupIndex）
    StripRenderer.setHighlight(index);
    this.pressedIndex = index;
    const panelW = AppStorage.get<number>(ImeState.PANEL_W) ?? 360;
    const bubble = new CandidateBubble();
    // 命中锚点仍按手指位置（滑动映射同安卓）；显示位置固定在面板中间
    bubble.open(items, this.downX, panelW - 6);
    this.bubble = bubble;
  }

  private cancelHold(): void {
    if (this.holdTimer !== -1) {
      clearTimeout(this.holdTimer);
      this.holdTimer = -1;
    }
  }

  private closeBubble(): void {
    this.cancelHold();
    if (this.bubble !== null) {
      this.bubble.close();
      this.bubble = null;
    }
    // 高亮回到首选（只在气泡期间挪过才重画位图）
    if (StripRenderer.highlightIndex() !== 0) {
      StripRenderer.resetHighlight();
      StripRenderer.update();
    }
    this.pressedIndex = -1;
  }

  /** 候选区触摸：长按弹译词气泡，横滑选，抬手分流上屏 / 删词 */
  private onCandidatesTouch(event: TouchEvent): void {
    const t = event.touches.length > 0 ? event.touches[0] : undefined;
    const x = t === undefined ? 0 : t.x;
    const y = t === undefined ? 0 : t.y;
    if (event.type === TouchType.Down) {
      // 快速连点不能把上一次的计时带进来：先清掉旧计时器，再给这一下按压发序号。
      // 计时器到期时核对序号，只有这一下还按着（没抬手、没开始下一次）才算长按——
      // 之前直接覆盖 holdTimer 且回调里读最新 pressedIndex，旧计时会在下一击期间到期，
      // 快速点击候选就被误判成长按。
      this.cancelHold();
      this.tapSeq++;
      const seq = this.tapSeq;
      this.bubbleConsumed = false;
      this.downX = x;
      this.downY = y;
      this.pressedIndex = this.candidateAt(x, y);
      const idx = this.pressedIndex;
      if (idx >= 0 && this.bubbleItems(idx).length > 0) {
        this.holdTimer = setTimeout((): void => {
          this.holdTimer = -1;
          if (this.tapSeq === seq) {
            this.openBubble(idx);
          }
        }, 500);
      }
    } else if (event.type === TouchType.Move) {
      if (this.bubble !== null && this.bubble.showing) {
        this.cancelHold();
        this.bubble = this.bubble.withTrack(x);
      } else if (Math.abs(x - this.downX) > 10 || Math.abs(y - this.downY) > 10) {
        this.cancelHold();
      }
    } else if (event.type === TouchType.Up || event.type === TouchType.Cancel) {
      // 抬手作废计时：序号递增让还没到期的回调自己退出，清定时器只是兜底
      this.tapSeq++;
      this.cancelHold();
      if (this.bubble !== null && this.bubble.showing) {
        const index = this.bubble.finish();
        const candidate = this.pressedIndex;
        this.bubble = null;
        this.pressedIndex = -1;
        this.bubbleConsumed = true;
        if (index >= 0 && candidate >= 0) {
          if (index === this.bubbleItems(candidate).length - 1 && this.isForgettable(candidate)) {
            ImeSession.forgetCandidate(candidate);
          } else {
            ImeSession.selectTranslation(candidate, index);
          }
        }
      }
    }
  }

  private isForgettable(index: number): boolean {
    const cand = this.fullCandidates()[index];
    return cand !== undefined && cand.forgettable;
  }

  /** 气泡的纵向位置：键盘区的正中间，离按著候选的手指远一点，不会被手挡住 */
  private bubbleY(): number {
    const panelH = AppStorage.get<number>(ImeState.PANEL_H) ?? 272;
    const top = this.contentH() + 11;
    return Math.max(this.contentH() + 4, top + (panelH - top - 56) / 2);
  }

  /** 气泡画在候选条下方，压住键盘第一行；整块都在面板内 */
  @Builder
  BubbleView() {
    if (this.bubble !== null) {
      Row() {
        ForEach(this.bubble.items, (item: BubbleItem, index: number) => {
          Column({ space: 2 }) {
            Text(item.title)
              .fontSize(15)
              .fontColor(item.forget ? $r('app.color.ime_danger')
                : (item.fresh ? this.palFresh : this.palText))
              .maxLines(1)
            if (item.note.length > 0) {
              Text(item.note)
                .fontSize(10)
                .fontColor(this.palGloss)
                .maxLines(1)
            }
          }
          .width(this.bubble!.slotW)
          .height(56)
          .justifyContent(FlexAlign.Center)
          .alignItems(HorizontalAlign.Center)
          .backgroundColor(index === this.bubble!.highlight ? this.palPressed : Color.Transparent)
          .borderRadius(8)
        }, (item: BubbleItem, index: number): string => `bubble_${index}_${item.title}`)
      }
      .width(this.bubble!.totalW)
      .height(56)
      .backgroundColor(this.palKey)
      .borderRadius(10)
      .shadow({ radius: 4, offsetX: 0, offsetY: 2, color: this.palShadow })
      .position({ x: this.bubble!.drawLeft, y: this.bubbleY() })
      .zIndex(30)
    }
  }

  aboutToDisappear(): void {
    this.closeBubble();
  }

  build() {
    Column() {
      // 气泡画在条外下方（盖键盘第一行）：Stack 高度钉死为条高，
      // 不然 position 的气泡会把 Stack 撑高、把键盘往下压
      Stack({ alignContent: Alignment.TopStart }) {
        Row() {
          if (this.strip !== null && this.strip.pm !== null) {
            // 位图候选条：上截拼音钉住，下截候选 + 译文横滑（同安卓 CandidateStrip）
            Column() {
              if (this.hasTwoRows()) {
                // 拼音行：整张位图裁出顶端那截，不进 Scroll，所以不随候选滚
                Stack({ alignContent: Alignment.TopStart }) {
                  Image(this.strip.pm)
                    .width(this.bmpW())
                    .height(this.bmpH())
                    .objectFit(ImageFit.None)
                    .draggable(false)
                }
                .width('100%')
                .height(this.pinyinH())
                .clip(true)
                .onClick((event: ClickEvent): void => {
                  this.onTapPinyin(event.x, event.y);
                })

                // 候选 + 译文：同一张位图往上挪拼音行的高度，只露出下面那截
                // Scroller 从构造参数绑进 Scroll（这个 SDK 没有 .scroller() 属性）
                Scroll(this.scroller) {
                  Stack({ alignContent: Alignment.TopStart }) {
                    Image(this.strip.pm)
                      .width(this.bmpW())
                      .height(this.bmpH())
                      .objectFit(ImageFit.None)
                      .draggable(false)
                      .position({ x: 0, y: -this.pinyinH() })
                    // 渲染器画不出彩色 emoji 的候选，壳在词的位置上自己画（同安卓 #902）
                    ForEach(this.meta()?.emoji ?? [], (index: number) => {
                      if (this.wordRect(index) !== null) {
                        Text(this.strip !== null ? (this.strip.candidates[index] ?? '') : '')
                          .fontSize(19 * this.candScale)
                          .fontColor(this.palText)
                          .textAlign(TextAlign.Center)
                          .position(this.wordRect(index))
                      }
                    }, (index: number) => `${index}`)
                  }
                  .width(this.bmpW())
                  .height(this.bmpH() - this.pinyinH())
                }
                // 气泡开着时交给气泡横滑，别让底下的候选一起滚
                .scrollable(this.bubble === null ? ScrollDirection.Horizontal : ScrollDirection.None)
                .scrollBar(BarState.Off)
                .align(Alignment.Start)
                .width('100%')
                .layoutWeight(1)
                .onTouch((event: TouchEvent): void => {
                  this.onCandidatesTouch(event);
                })
                .onClick((event: ClickEvent): void => {
                  if (this.bubbleConsumed) {
                    this.bubbleConsumed = false;
                    return;
                  }
                  this.onTapCandidates(event.x, event.y);
                })
              } else {
                // 退化形状整张贴：位图只有拼音行（切不出候选）时不钉、不滚、不叠第二份，
                // 那套「钉 + 滚」在这种位图上会把拼音行画两道、字底下多出一条位图边
                Stack({ alignContent: Alignment.TopStart }) {
                  Image(this.strip.pm)
                    .width(this.bmpW())
                    .height(this.bmpH())
                    .objectFit(ImageFit.None)
                    .draggable(false)
                }
                .width('100%')
                .height('100%')
              }
            }
            .layoutWeight(1)
            .height('100%')
          } else {
            // 兜底：引擎没装好或画笔没起来，ArkTS 按快照里的帧 JSON 自画
            this.FallbackBar()
          }

          // 更多：右箭头，占满整条高度、垂直居中
          Button({ type: ButtonType.Normal, stateEffect: true }) {
            Glyph({ icon: $r('sys.symbol.chevron_right'), iconSize: 16, tint: this.palGloss })
          }
          .backgroundColor(Color.Transparent)
          .width(EXPAND_SLOT_VP)
          .height('100%')
          .padding(0)
          .borderRadius(8)
          .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
          .onClick((): void => {
            ImeSession.setMode(ImeState.MODE_EXPAND);
          })
        }
        .width('100%')
        .height(this.contentH())
        .alignItems(VerticalAlign.Center)
        .borderRadius(13)
        .backgroundColor(this.stripBg())
        .shadow({ radius: 1, offsetX: 0, offsetY: 1.5, color: this.palShadow })
        .clip(true)

        // 长按译词气泡：盖在键盘第一行上，仍在面板内
        this.BubbleView()
      }
      // 钉死 Stack 高度：气泡是 position 定位，别把它算进布局把键盘压下去
      .height(this.contentH())
      .width('100%')
    }
    .width('100%')
    .padding({ left: 3, right: 3, top: 6, bottom: 5 })
    // 键盘根层 zIndex=1，气泡要盖在键上方就要比它高
    .zIndex(2)
  }

  /** 第 index 个候选的词占的那块（位图像素 → vp 的 position，在候选区 Stack 内） */
  private wordRect(index: number): Position | null {
    const meta = this.meta();
    if (meta === null) {
      return null;
    }
    let cell: NativeStripHit | null = null;
    for (const hit of meta.hits) {
      if (hit.candidate !== index) {
        continue;
      }
      if (hit.sense === undefined || hit.sense === null) {
        cell = hit;
        break;
      }
    }
    if (cell === null) {
      return null;
    }
    const d = density();
    return {
      x: cell.x / d,
      y: cell.y / d - this.pinyinH(),
    } as Position;
  }

  /** 引擎没起来时的兜底候选条（Frame JSON 自画） */
  @Builder
  FallbackBar() {
    Row() {
      Column() {
        // 拼音行
        Row({ space: 1 }) {
          Text(this.strip === null ? '' : this.strip.preedit)
            .fontSize(12)
            .fontColor(this.palText)
            .maxLines(1)
          Column()
            .width(1)
            .height(11)
            .backgroundColor(this.palBrand)
          if (this.strip !== null && this.strip.notice.length > 0) {
            Text(this.strip.notice)
              .fontSize(11)
              .fontColor(this.palGloss)
              .maxLines(1)
              .margin({ left: 6 })
          }
        }
        .width('100%')
        .height(16)
        .padding({ left: 8 })
        .alignItems(VerticalAlign.Center)

        // 候选行
        Scroll() {
          Row({ space: 6 }) {
            ForEach(this.strip === null ? new Array<string>() : this.strip.candidates,
              (word: string, index: number) => {
              Button({ type: ButtonType.Normal, stateEffect: true }) {
                Text(word)
                  .fontSize(19)
                  .fontWeight(index === 0 ? FontWeight.Medium : FontWeight.Normal)
                  .fontColor(index === 0 ? this.palOnBrand : this.palText)
                  .maxLines(1)
              }
              .backgroundColor(index === 0 ? this.palPressed : Color.Transparent)
              .padding({ left: 10, right: 10, top: 1, bottom: 1 })
              .borderRadius(7)
              .clickEffect({ level: ClickEffectLevel.LIGHT, scale: 0.9 })
              .onClick((): void => {
                ImeSession.selectCandidate(index);
              })
            }, (word: string, index: number) => `${index}_${word}`)
          }
          .alignItems(VerticalAlign.Center)
          .padding({ left: 6, right: 6 })
        }
        .scrollable(ScrollDirection.Horizontal)
        .scrollBar(BarState.Off)
        .align(Alignment.Start)
        .width('100%')
        .height(30)
      }
      .layoutWeight(1)
      .height('100%')
      .justifyContent(FlexAlign.Center)
    }
    // 占满除右端展开格以外的宽度（builder 内联进外层 Row，width('100%') 会把 › 挤出屏幕）
    .layoutWeight(1)
    .height('100%')
  }
}
