/**
 * 组字引擎（前端兜底实现）。
 * 按 docs/design/harmony-ui.md「与 Rust 帧的对接」，正式实现是 Rust NAPI 的 push/select 等
 * 出口返回 Frame JSON；接上后用 ImeEngine 的接口位置换成 NAPI 调用即可，UI 层不用动。
 * 这里先用一份内置小词表撑起组词、候选与分词显示，保证前端全链路可跑。
 */

/** T9 数字 → 字母组 */
const T9_LETTERS: Map<string, string> = new Map([
  ['2', 'abc'], ['3', 'def'], ['4', 'ghi'], ['5', 'jkl'],
  ['6', 'mno'], ['7', 'pqrs'], ['8', 'tuv'], ['9', 'wxyz']
]);

/** 演示词表：拼音 → 候选（逗号分隔，首选在前） */
const PINYIN_MAP: Map<string, string> = new Map([
  ['a', '啊,阿'], ['ai', '爱,哎'], ['an', '安,按'], ['ba', '把,八'], ['bai', '白,百'],
  ['bao', '包,报'], ['bei', '被,北'], ['ben', '本'], ['bi', '比,笔'], ['bian', '边,变'],
  ['biao', '表'], ['bu', '不,步'], ['cai', '才,菜'], ['chang', '长,常'], ['che', '车'],
  ['chi', '吃,尺'], ['chu', '出,处'], ['da', '大,打'], ['dai', '带,代'], ['dao', '到,道'],
  ['de', '的,得'], ['dian', '点,电'], ['dong', '东,动'], ['du', '都,读'], ['dui', '对,队'],
  ['er', '二,而'], ['fa', '发,法'], ['fan', '饭,反'], ['fang', '方,放'], ['fei', '飞,非'],
  ['fen', '分,份'], ['fu', '福,服'], ['gao', '高,告'], ['ge', '个,歌'], ['gei', '给'],
  ['gong', '工,公'], ['guan', '关,管'], ['guo', '国,果'], ['hai', '还,海'], ['hao', '好,号'],
  ['he', '和,河'], ['hou', '后,候'], ['hua', '花,话'], ['huan', '换,欢'], ['hui', '会,回'],
  ['huo', '火,活'], ['ji', '机,几'], ['jia', '家,加'], ['jian', '见,间'], ['jiao', '教,叫'],
  ['jie', '接,节'], ['jin', '金,今'], ['jing', '京,经'], ['jiu', '就,九'], ['ju', '句,局'],
  ['kai', '开'], ['kan', '看'], ['ke', '可,课'], ['kuai', '快,块'], ['lai', '来'],
  ['lao', '老,劳'], ['le', '了,乐'], ['li', '里,力'], ['liang', '两,亮'], ['ling', '零,灵'],
  ['liu', '六,流'], ['lu', '路,露'], ['ma', '妈,马'], ['mai', '买,卖'], ['man', '满,慢'],
  ['mao', '猫,毛'], ['mei', '没,美'], ['men', '们,门'], ['mi', '米,蜜'], ['mian', '面,免'],
  ['ming', '明,名'], ['na', '那,拿'], ['nan', '南,难'], ['nao', '脑,闹'], ['ne', '呢'],
  ['ni', '你,泥'], ['nian', '年,念'], ['niu', '牛'], ['nong', '农'], ['pa', '怕'],
  ['pai', '拍,牌'], ['pan', '盘'], ['pao', '跑,泡'], ['pei', '陪,配'], ['peng', '朋,碰'],
  ['pi', '皮,批'], ['pian', '片'], ['piao', '票'], ['pin', '拼,品'], ['ping', '平,瓶'],
  ['po', '破'], ['pu', '普,铺'], ['qi', '七,期'], ['qian', '前,钱'], ['qiang', '墙,强'],
  ['qiao', '桥,巧'], ['qie', '切'], ['qin', '亲,琴'], ['qing', '清,请'], ['qiu', '球,秋'],
  ['qu', '去,趣'], ['quan', '全,权'], ['que', '确'], ['ran', '然'], ['rang', '让'],
  ['re', '热'], ['ren', '人,认'], ['ri', '日'], ['rong', '容'], ['rou', '肉'],
  ['ru', '如,入'], ['san', '三'], ['se', '色'], ['sha', '沙'], ['shan', '山,善'],
  ['shang', '上,商'], ['shao', '少,烧'], ['she', '蛇,社'], ['shei', '谁'], ['shen', '深,神'],
  ['sheng', '生,声'], ['shi', '是,时'], ['shou', '手,首'], ['shu', '书,树'], ['shuang', '双'],
  ['shui', '水,睡'], ['shuo', '说'], ['si', '四,思'], ['song', '送'], ['su', '素,速'],
  ['suan', '算'], ['sui', '随,岁'], ['sun', '孙'], ['suo', '所,锁'], ['ta', '他,她'],
  ['tai', '太,台'], ['tan', '谈'], ['tang', '糖,堂'], ['tao', '套,桃'], ['te', '特'],
  ['ti', '题,体'], ['tian', '天,田'], ['tiao', '条,跳'], ['tie', '铁'], ['ting', '听,停'],
  ['tong', '同,通'], ['tou', '头,投'], ['tu', '图,土'], ['tui', '推,腿'], ['tuo', '脱'],
  ['wa', '娃'], ['wai', '外'], ['wan', '万,晚'], ['wang', '王,网'], ['wei', '为,位'],
  ['wen', '问,文'], ['wo', '我,窝'], ['wu', '五,无'], ['xi', '西,希'], ['xia', '下,夏'],
  ['xian', '先,现'], ['xiang', '想,香'], ['xiao', '小,笑'], ['xie', '写,些'], ['xin', '心,新'],
  ['xing', '行,星'], ['xiu', '修'], ['xu', '需'], ['xuan', '选'], ['xue', '学,雪'],
  ['ya', '呀'], ['yan', '烟,眼'], ['yang', '样,阳'], ['yao', '要,药'], ['ye', '也,夜'],
  ['yi', '一,以'], ['yin', '音,因'], ['ying', '英,应'], ['yong', '用,永'], ['you', '有,又'],
  ['yu', '鱼,于'], ['yuan', '元,园'], ['yue', '月,越'], ['yun', '云,运'], ['zai', '在,再'],
  ['zao', '早,造'], ['ze', '则'], ['zen', '怎'], ['zha', '扎'], ['zhan', '站,战'],
  ['zhang', '张,章'], ['zhao', '找,照'], ['zhe', '这,着'], ['zhen', '真,针'], ['zheng', '正,整'],
  ['zhi', '知,只'], ['zhong', '中,种'], ['zhou', '周'], ['zhu', '住,主'], ['zhuan', '转'],
  ['zhui', '追'], ['zhun', '准'], ['zi', '子,字'], ['zong', '总'], ['zou', '走'],
  ['zu', '组,足'], ['zui', '最,嘴'], ['zuo', '作,左'],
  // 多字词
  ['nihao', '你好,你号,拟好,倪浩'], ['zhongguo', '中国,种过'], ['women', '我们,我校'],
  ['tamen', '他们,她们,它们'], ['jintian', '今天,金田'], ['mingtian', '明天,名田'],
  ['meitian', '每天,美田'], ['gongzuo', '工作,工坐'], ['xuexi', '学习,学戏'],
  ['dianhua', '电话,电话号'], ['shijian', '时间,事件,实践'], ['xihuan', '喜欢,西环'],
  ['pengyou', '朋友,朋有'], ['dianshi', '电视,点事'], ['shurufa', '输入法'],
  ['jianpan', '键盘,简版'], ['buju', '布局,不顾'], ['hongmeng', '鸿蒙'], ['qingjian', '青简']
]);

const MAX_CANDIDATES = 9;

/** 拼音音节按长度倒序，供贪心分词用 */
const SORTED_KEYS: string[] = Array.from(PINYIN_MAP.keys()).sort((a: string, b: string): number => b.length - a.length);

/** 只留单音节（词表里值是一两个字的），分词显示用它们，避免把整词当音节 */
const SYLLABLES: string[] = SORTED_KEYS.filter((key: string): boolean => {
  const v = PINYIN_MAP.get(key);
  if (v === undefined || key.length > 6) {
    return false;
  }
  // 首选是一个字的才算音节；「你好」「中国」这类整词不参与分词
  return v.split(',')[0].length === 1;
});

export class ImeEngine {
  /** 当前组字串：26 键存字母、九宫格存数字 */
  public static code: string = '';

  public static reset(): void {
    ImeEngine.code = '';
  }

  /** 字母 → T9 数字；不是字母返回原字符 */
  public static digitOf(ch: string): string {
    const lower = ch.toLowerCase();
    const entries = Array.from(T9_LETTERS.entries());
    for (let i = 0; i < entries.length; i++) {
      if (entries[i][1].indexOf(lower) >= 0) {
        return entries[i][0];
      }
    }
    return ch;
  }

  /** 拼音串 → T9 数字串 */
  public static toDigits(code: string): string {
    let out = '';
    for (let i = 0; i < code.length; i++) {
      out += ImeEngine.digitOf(code.charAt(i));
    }
    return out;
  }

  /** 按当前码生成候选；isT9 为真时 code 是数字串 */
  public static suggest(code: string, isT9: boolean): string[] {
    const cands: string[] = [];
    if (isT9) {
      // 数字精确命中优先，其次前缀扩展
      const exact: string[] = [];
      const extend: string[] = [];
      SORTED_KEYS.forEach((key: string): void => {
        const d = ImeEngine.toDigits(key);
        if (d === code) {
          exact.push(key);
        } else if (d.startsWith(code)) {
          extend.push(key);
        }
      });
      exact.sort((a: string, b: string): number => a.length - b.length);
      extend.sort((a: string, b: string): number => a.length - b.length);
      exact.concat(extend).forEach((key: string): void => {
        ImeEngine.pushFirst(cands, key);
      });
    } else {
      const first = PINYIN_MAP.get(code);
      if (first !== undefined) {
        first.split(',').forEach((w: string): void => {
          cands.push(w);
        });
      }
      // 前缀扩展词
      SORTED_KEYS.forEach((key: string): void => {
        if (key !== code && key.startsWith(code)) {
          ImeEngine.pushFirst(cands, key);
        }
      });
    }
    if (cands.length === 0) {
      cands.push(code);
    }
    return cands.slice(0, MAX_CANDIDATES);
  }

  /** 组字串的显示形式：按词表贪心分词，音节间用 ' 连接（原型 m't'hao 的样式） */
  public static preedit(code: string, isT9: boolean): string {
    if (code.length === 0) {
      return '';
    }
    const parts: string[] = [];
    let i = 0;
    while (i < code.length) {
      let matched = '';
      for (let len = Math.min(6, code.length - i); len >= 1; len--) {
        const seg = code.substring(i, i + len);
        const hit = isT9
          ? SYLLABLES.some((key: string): boolean => ImeEngine.toDigits(key) === seg)
          : SYLLABLES.indexOf(seg) >= 0;
        if (hit) {
          matched = seg;
          break;
        }
      }
      parts.push(matched.length > 0 ? matched : code.charAt(i));
      i += Math.max(1, matched.length);
    }
    return parts.join("'");
  }

  private static pushFirst(cands: string[], key: string): void {
    const v = PINYIN_MAP.get(key);
    if (v === undefined) {
      return;
    }
    const w = v.split(',')[0];
    if (w !== undefined && cands.indexOf(w) < 0 && cands.length < MAX_CANDIDATES) {
      cands.push(w);
    }
  }
}
