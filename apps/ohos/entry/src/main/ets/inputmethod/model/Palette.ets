/**
 * 键盘配色：Rust 侧按主题推（qingjian-render 的 KeyboardColors，keyboardPalette 出口），
 * 与候选条同一个主题、同一份规则，这里不写颜色。深浅色按系统外观，主题锁定了外观时以主题为准。
 * 各组件用 @StorageProp(ImeState.PAL_*) 订阅，切主题 / 深浅色即时生效。
 */
import { ConfigurationConstant } from '@kit.AbilityKit';
import { resourceManager } from '@kit.LocalizationKit';
import { ImeState } from './ImeState';
import { ImePrefs } from './ImePrefs';
import { Native, NativePalette } from './Native';

export class Palette {
  /** 实际是深色（锁定浅色的主题在深色模式下也是 false） */
  public static dark: boolean = false;

  /** 推过的配色，按（主题, 深浅）记着，不必每次过 NAPI */
  private static cache: Map<string, NativePalette> = new Map();
  /** 深浅色判定用的资源管理器（PanelController / EntryAbility 交进来） */
  private static resource: resourceManager.ResourceManager | undefined = undefined;

  /** 记住资源管理器并按当前系统外观刷一遍（PanelController.onCreate 等处调） */
  public static bind(resource: resourceManager.ResourceManager): void {
    Palette.resource = resource;
    Palette.refresh();
  }

  /** 系统深浅色变了（onConfigurationUpdate）刷一遍；读不到按系统配置自动判 */
  public static onConfigChange(colorMode: ConfigurationConstant.ColorMode | undefined): void {
    if (colorMode === undefined || colorMode === ConfigurationConstant.ColorMode.COLOR_MODE_NOT_SET) {
      Palette.refresh();
      return;
    }
    Palette.refresh(colorMode === ConfigurationConstant.ColorMode.COLOR_MODE_DARK);
  }

  /** 按（系统外观, 主题）推出配色写进 AppStorage；内核没起来时保留兜底色 */
  public static refresh(dark?: boolean): void {
    const isDark = dark ?? Palette.systemDark();
    Palette.dark = isDark;
    // 与候选条渲染器用同一个主题，避免键盘青简绿、候选条别的颜色（淡蓝）拼在一起
    const theme = ImePrefs.theme();
    const key = `${theme}:${isDark}`;
    let palette = Palette.cache.get(key);
    if (palette === undefined) {
      const json = Native.keyboardPalette(theme, isDark);
      if (json === null) {
        return;
      }
      palette = json;
      Palette.cache.set(key, json);
    }
    AppStorage.setOrCreate(ImeState.PAL_DARK, palette.dark);
    AppStorage.setOrCreate(ImeState.PAL_BOARD, Palette.hex(palette.board));
    AppStorage.setOrCreate(ImeState.PAL_KEY, Palette.hex(palette.key));
    AppStorage.setOrCreate(ImeState.PAL_KEY_FN, Palette.hex(palette.function_key));
    AppStorage.setOrCreate(ImeState.PAL_PRESSED, Palette.hex(palette.pressed));
    AppStorage.setOrCreate(ImeState.PAL_BRAND, Palette.hex(palette.brand));
    AppStorage.setOrCreate(ImeState.PAL_ON_BRAND, Palette.hex(palette.on_brand));
    AppStorage.setOrCreate(ImeState.PAL_SHADOW, Palette.hex(palette.shadow));
    AppStorage.setOrCreate(ImeState.PAL_TEXT, Palette.hex(palette.text));
    AppStorage.setOrCreate(ImeState.PAL_GLOSS, Palette.hex(palette.gloss));
    AppStorage.setOrCreate(ImeState.PAL_FAINT, Palette.hex(palette.faint));
    AppStorage.setOrCreate(ImeState.PAL_FRESH, Palette.hex(palette.fresh));
    AppStorage.setOrCreate(ImeState.PAL_CLOUD, Palette.hex(palette.cloud));
    AppStorage.setOrCreate(ImeState.PAL_KEY_RADIUS, palette.key_radius ?? 0);
    AppStorage.setOrCreate(ImeState.PAL_RADIUS, palette.radius ?? 0);
  }

  /** 系统外观：读配置的 colorMode；读不到按浅色 */
  private static systemDark(): boolean {
    try {
      const config = Palette.resource?.getConfigurationSync();
      return config?.colorMode === resourceManager.ColorMode.DARK;
    } catch (err) {
      return false;
    }
  }

  /** ARGB 整数 → ArkUI 的颜色串（#AARRGGBB） */
  public static hex(argb: number): string {
    const v = argb >>> 0;
    return `#${(v >>> 24).toString(16).padStart(2, '0')}` +
      `${((v >>> 16) & 0xFF).toString(16).padStart(2, '0')}` +
      `${((v >>> 8) & 0xFF).toString(16).padStart(2, '0')}` +
      `${(v & 0xFF).toString(16).padStart(2, '0')}`;
  }
}
