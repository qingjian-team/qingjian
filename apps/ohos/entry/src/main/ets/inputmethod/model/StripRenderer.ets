/**
 * 候选条位图：Rust 渲染器按主题画好（renderStrip 出宽高与命中区，copyStrip 拷预乘 RGBA 像素），
 * 这里建 PixelMap 交给 CandidateBar 贴图。引擎没装好或字体没起来时清掉位图，CandidateBar 退回自画。
 * 线程约束同安卓：渲染器是 thread_local，只在主线程调（ImeSession 的动作都在主线程）。
 *
 * 位图、命中区、条底色和兜底帧数据打成一份快照一次写进 AppStorage：候选条只订阅这一个键，
 * 一次按键只重建一次，也不会出现「新位图配旧命中区」的中间帧（打字闪烁的根因）。
 */
import { image } from '@kit.ImageKit';
import { ImeState } from './ImeState';
import { Native, NativeStripMeta } from './Native';
import { ImeEngine } from './ImeEngine';
import { Palette } from './Palette';
import { PanelController } from './PanelController';

/** 候选右端展开格的宽（vp）：候选只画到它为止，同安卓的 expandSlot */
export const EXPAND_SLOT_VP: number = 38;

/** 候选条外框左右的内边距（vp），与 CandidateBar 的 padding 一致 */
export const STRIP_PAD_VP: number = 3;

/** 一帧候选条的全部内容；AppStorage 里只有一个实例引用，换帧整体替换 */
export class StripSnapshot {
  /** 渲染器画好的位图；null 退回 ArkTS 自画 */
  public pm: image.PixelMap | null = null;
  public meta: NativeStripMeta | null = null;
  /** 位图没铺满时露出的底色，取渲染器按主题算出的 surface */
  public background: string = '#FFFFFF';
  public preedit: string = '';
  public candidates: string[] = [];
  public notice: string = '';
}

export class StripRenderer {
  /** 当前高亮的候选下标：平时 0（首选套品牌浅底，同安卓 popupIndex.coerceAtLeast(0)）；
   *  长按气泡开着时指到按住的候选。之前一直传 -1（不高亮），首选就没有主色调。 */
  private static highlight: number = 0;

  /** 画最新一帧并写进 AppStorage；画不出来清掉位图，壳退回自画 */
  public static update(): void {
    const handle = ImeEngine.handle;
    if (handle === 0) {
      StripRenderer.clear();
      return;
    }
    const density = PanelController.densityDPI / 160;
    const panelW = AppStorage.get<number>(ImeState.PANEL_W) ?? 360;
    const visibleWidth = Math.floor(
      (panelW - STRIP_PAD_VP * 2 - EXPAND_SLOT_VP) * density);
    const strip = Native.renderStrip(handle, StripRenderer.highlight, density,
      Palette.dark, visibleWidth);
    if (strip === null || strip.width <= 0 || strip.height <= 0) {
      StripRenderer.clear();
      return;
    }
    const buffer = new ArrayBuffer(strip.width * strip.height * 4);
    if (!Native.copyStrip(handle, buffer)) {
      StripRenderer.clear();
      return;
    }
    let pixelMap: image.PixelMap | null = null;
    try {
      pixelMap = image.createPixelMapSync(buffer, {
        size: { width: strip.width, height: strip.height },
        // 渲染器出的是预乘 RGBA；目标同格式同 alpha 语义，不转换
        srcPixelFormat: image.PixelMapFormat.RGBA_8888,
        pixelFormat: image.PixelMapFormat.RGBA_8888,
        alphaType: image.AlphaType.PREMUL,
        editable: false
      });
    } catch (err) {
      pixelMap = null;
    }
    if (pixelMap === null) {
      StripRenderer.clear();
      return;
    }
    const snap = new StripSnapshot();
    snap.pm = pixelMap;
    snap.meta = strip;
    snap.background = strip.background === 0
      ? (AppStorage.get<string>(ImeState.PAL_KEY) ?? '#FFFFFF')
      : Palette.hex(strip.background);
    snap.preedit = AppStorage.get<string>(ImeState.PREEDIT) ?? '';
    snap.candidates = ImeState.candidates();
    snap.notice = AppStorage.get<string>(ImeState.NOTICE) ?? '';
    AppStorage.setOrCreate<object>(ImeState.STRIP, snap);
  }

  /** 长按气泡打开：位图按目标词重画（浅底落在按住的候选上） */
  public static setHighlight(index: number): void {
    if (StripRenderer.highlight === index) {
      return;
    }
    StripRenderer.highlight = Math.max(0, index);
    StripRenderer.update();
  }

  /** 回到首选高亮（新帧 / 气泡关闭） */
  public static resetHighlight(): void {
    StripRenderer.highlight = 0;
  }

  /** 当前高亮下标（气泡关闭时判断要不要重画位图用） */
  public static highlightIndex(): number {
    return StripRenderer.highlight;
  }

  /** 主题或字号档变了：画笔换外观，下一帧起生效 */
  public static setAppearance(theme: string, textScale: number): void {
    ImeEngine.setAppearance(theme, textScale);
  }

  public static clear(): void {
    AppStorage.setOrCreate<object | null>(ImeState.STRIP, null);
  }
}
