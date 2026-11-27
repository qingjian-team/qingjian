/**
 * 内核 JSON 的取值工具：ArkTS 不允许 object 直接 as 成 string / number（编译器 E10505001），
 * 内核出口回的都是 JSON.parse 出来的 object，所以统一走 typeof 判断取值。
 */

/** 取字符串；不是字符串给缺省 */
export function jStr(value: object | string | number | boolean | undefined,
  fallback: string): string {
  return typeof value === 'string' ? value : fallback;
}

/** 取数字；不是数字给缺省 */
export function jNum(value: object | string | number | boolean | undefined,
  fallback: number): number {
  return typeof value === 'number' ? value : fallback;
}

/** 取布尔；不是布尔给缺省 */
export function jBool(value: object | string | number | boolean | undefined,
  fallback: boolean): boolean {
  return typeof value === 'boolean' ? value : fallback;
}
