/**
 * 图标：用 SymbolSpan 套在 Text 里画系统符号，好处是可以 textAlign 居中、
 * 也能直接吃 Text 的 fontColor（SymbolGlyph 不支持 textAlign）。
 */
@Component
export struct Glyph {
  icon: Resource = $r('sys.symbol.circle');
  @Prop iconSize: number = 19;
  @Prop tint: ResourceColor = $r('app.color.ime_key_text');

  build() {
    Text() {
      SymbolSpan(this.icon)
        .fontSize(this.iconSize)
    }
    .fontColor(this.tint)
    .textAlign(TextAlign.Center)
    .width('100%')
  }
}
