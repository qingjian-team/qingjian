# 各 crate 的实现要点

CLAUDE.md 只保留目录地图与规则，这里按 crate / app / tool 记读代码看不出来的东西：跨模块的约定、配置键、数据文件与生成命令、平台怪癖与踩过的坑。
函数做什么、常数为什么取这个值写在代码的 `///` 里，不在这里重复；评测数字记在仓库外。改了实现要同步改这里，与代码冲突时以代码为准。

## crates/qingjian-dictionary

- 词库（TSV 或 `.qj` mmap）键按字节序排好，逐音节位置二分收窄；键以 `v` 表示 ü，`lue` / `nue` 一律写成 `lve` / `nve`（TSV 解析、查询与生成工具都这么做），旧 `.qj` 含旧写法时加载成规范化的内存词库。
- 声调：TSV 音节可带数字调（`ni3`），键一律去调，声调只给显示与注音排序（`Match::tones`）。存储格式见 `dictionary/mod.rs`（五音节以内压进 `Slot` 填充位，更长的进 `TSPL` / `TONE` 两节）。
  `[general] show_tones` 时拼音行按高亮候选标调（`Engine::toned_syllables`，帧里另给 `Frame::window_preedit`，应用里的 marked text 不变）；注音、九宫格不标，Linux 还没接。
- 多音字读音占比：加载时扫单音节键算出（不落盘），`Match::reading_share` 供排序扣 `reading_cost`。
- 补充词库：装配方用 `Dictionary::set_secondary` 标（随包 `dicts/general.qj`，文件名主干 `GENERAL_DICTIONARY`），命中带 `Match::secondary`。
- 英文词表 `WordList`（`english.tsv`）与英文音标（随包 `english-ipa.qj`，词库仓库 `official/lexicon/en/ipa/` 发版）同一结构。音标表要用 `parse_pronunciations` 读，**不能用 `parse`**（会把音标当编码存成键）。
  音标由 `dict-convert ipa` 从 CMUdict 生成，ARPAbet → IPA 的两处规则见 `tools/dict-convert/src/ipa.rs`；CMUdict 只覆盖一部分产品词表，查不到就不显示、不做后缀反推。
- 音标显示：英文候选的音标填进 `Candidate::reading`；中文候选的英文译文走 `Sense::pronunciation`，只认单个词的译文。
  英文候选有三条生成路径（`insert_english`、`query_english`、`query_raw`），都经 `Engine::english_candidate`，新加路径漏了它就没有音标。
  `[general] show_english_pronunciation`（缺省关）与 `Frame.english_reading_ipa` 经协议下发：DLL 读不到配置；纯加 `#[serde(default)]` 字段不 bump 协议版本。
- 辅码码表（`aux_code_table/`，`Kind::AuxCodeTable`）另一套存储，只有 `AuxCodeLookup::code_with_prefix` 一个查询；`import_aux_code_table` 导入 Rime `.dict.yaml`（含 `import_tables`），有词无码与非法码进统计返回、不静默跳过。
  `WordRules` 按 Rime `encoder` 写法从单字码推多字词的码（不落盘，由方案的 `scheme.toml` 给），所以 `code_with_prefix` 返回 `Cow`。
- 形码码表 `CodeTable`（随包 `wubi86.qj`，`dict-convert pack codetable` 打）：键是编码本身，`.qj` 只是把 TSV 原文装进容器，打开时仍逐行解析、不映射。
  编码打全的词排在同前缀更长编码前；单字母精确码按码表行序（生成器保留上游行序），引擎上下文排序后恢复这组单字的顺序。

## crates/qingjian-core

各模块的规则与常数依据写在代码的 `///` 里，这里只记跨模块的约定、配置键、数据文件与代码里看不出的坑。

**模块地图**

- 查询主线：`composition`（缓冲区与光标；中文模式下 Shift+字母按小写参与匹配、大写记在 `shifted`，原样上屏时还原）→ `parser`（切分）→
  `engine/query/`（按方案分派：拼音 `phonetic/`、形码 `code`、混输 `query_mixed`、九宫格 `nine_key/`、纯简拼 DAG `abbreviating.rs`、中英混输 `english_mix/`）→
  `ranking`（词级排序与按类别分段）→ `sentence`（整句词图与 Viterbi）→ `engine/choice`、`engine/rescoring`（模型重排，见 qingjian-neural 一节）。
- 上屏：`engine/commit/`（`align.rs` 键串与候选音节对齐、`consumed.rs` 吃掉哪段键、`record.rs` 记词与自动造词、`retraction.rs` 退格撤回）；分几次选完时先选的词留在 `engine/held/`，拼音删空前一律撤回最后一次选择，不能剩下没有拼音的已选词（没有候选，用户看不见它）；译文在 `engine/annotation/`，键串小工具在 `engine/keys.rs`。
- 其余：`correction`（拼写纠错与 `typo` 敲错变体表）、`fuzzy`、`shuangpin`、`zhuyin`、`traditional`、`english`、`emoji`、`panel/`（符号面板）、`shortcut`（v 模式、日期时间等快捷写法）、
  `contacts/`、`voice/`、`swipe/`、`vietnamese/`、`japanese/`（只给 Android 测试用，汉字只查约 130 条手写词，正式词典做好后删）、`otp`、`email`、`calculation`、`code`（转出自 qingjian-code）。
- 词库是「主词库 + 附加词库（`set_extra_dictionaries`）+ 用户词」的列表。补充词库（通用大词库，`Match::secondary`）整体低主词库一档：
  词级只查音节数正好对上的、不进排序第一档、兜底再扣 `SECONDARY_PENALTY`；「整段就是一个词」的判断只认主词库（`in_primary_dictionary`）。

**排序与分段**（`ranking/`）

- 多音节输入按「句子 > 词 > 单字」分段、不穿插，各段名额与依据见 `ranking/mod.rs` 的常数（单字之前的第 7 个位置只给完整同音词）；整句前台展示数按音节长度由 `sentence_display_limit` 递减（1–2 音节 1 条、3–4 音节 3 条、5 音节及以上 2 条），
  截断后再由 `keep_single_char_on_first_page` 保证单字进第一页（单字前的词多于 `WORDS_BEFORE_SINGLE_CHARS` 时先挪同一个词的第 2 个及以后的 emoji，再挪词）。静态整句备选按纯静态分差裁剪；未配对的个人单字 n-gram 拼句不压过静态明显占优的主词库整词，退至次位后在选词重排中按与词库词相同尺度比较。全拼音节都打完整而没有原样整词时，拆开音节读出的部分前缀（`yanpai` → 议案）与有整词时一样排到首音节的头一批单字之后，也不继承短键下的选词记录；没有可靠的原样多字前缀时，与整串只差一次编辑的主词库词留至多 `UNWORDED_SPLIT_PREFIX_FALLBACK` 条在单字前兜底。用户报过的例子都在 eval-dev 的 `sets/regression.tsv`，改排序先跑它。
- 候选条数上限 `MAX_CANDIDATES` 不砍盖住整段输入、读音正好的单字（`Scored::is_whole_char`，经 `ranking::rank_keeping`）：同音字最多的音节超过上限，要能翻到底。没打完的音节、模糊音与敲错变体照常截断；
  九宫格只在拼音列把字母都定下来之后才这样，没定时几个音节的同音字加起来太多。
- 手机键盘（`qingjian-mobile`）留着整份候选，一次只画、只标译文一批（`MAX_CANDIDATES` 60 条，每批都要量字宽），展开网格里按批翻；界面下标到整份候选的换算只在 `session/input/batches.rs`。
- 单字模式（#848）是组句级状态 `Composition::single_chars`：`clear`、退格删空、上屏吃完缓冲区都复位。Windows 键 `[shortcut] single_chars`（缺省 `ctrl+d`）只在组句时由 DLL 吃，没在打字时照常给应用。
- 读音占比进打分：语言模型按字形计数，多音字的分会落到少见读音上（`ou` 首选 区），所以词级与词图都扣 `sentence::reading_cost` = `-ln(读音占比)`。
- 整句按哪种切分转由 `Engine::sentence_segmentation` 定：切分器只按结构排、打平时贪心，结构打平的几种（`TIED_SEGMENTATIONS`）各转一遍取路径分最高的（`shangou` → 山沟）。
- 次选里和首选不同的字（`candidate/diff.rs`，`[general] candidate_diff_highlight` 缺省开）：Windows Server 组帧时算进 `Frame::differs`，mac 与 Android 壳各自调；Linux 用框架面板，不画。

**纠错与原样优先**

- 敲的拼音个个音节完整（`reads_as_typed`）时不做整段纠正；原样读法「读得通」（`Engine::credible`）时只按原样读，敲错边的读法只当第二条整句、不进选词重排
  （重排里的语言模型分与位置先验只看词常不常用，会把 上屏 换成 商品）。读不通时才按噪声信道比。中英混输的中文段走同一道护栏（`convert_sentence_guarded`）。
- 开关 `[general] spelling_correction`（缺省开，CLI `--no-spelling-correction`）：关掉后不找纠正、不加敲错边，个人敲错表留着不用。
- 全拼相邻换位提示由 `Engine::transpose_hint(&Query)`（`engine/transpose.rs`）判定：拼写纠错开、非私密、仅全拼且没有整段纠正时，对输入逐个交换相邻字母，要求换位后的整串拼音完整切分并逐音节精确命中扩展词库（`lookup_exact`，不查主词库、用户词或云词）；跨词典按词面去重，只留唯一一个非屏蔽、非通讯录私密名且尚未出现在候选里的词。Windows 把查询候选移入 `CandidateLayout` 后，首次组句、本地重排、云端词合并与配置刷新都用 `refresh_transpose_hint` 对照完整的本地和云端候选，按输出字形排除同词；其他候选不影响提示。结果交给 `Engine::commit_transpose_hint`：候选音节是纠正后的拼音，普通 `Engine::commit` 按原串对齐只能吃掉前半段，因此专用入口把原输入整段消耗，学习、输入日志与后续状态仍走普通中文候选的上屏主流程。提示状态、专用键、翻页/方向键撤销与 `[general] transpose_hint` / `[shortcut] accept_transpose_hint` 都在 Windows 壳；换位提示与云整句补全并存时提示优先：整句仍记录下来，但 Server 造帧先隐藏整句，提示在屏幕上时专用键可上屏、`Tab` 先翻页并收起提示（不接受看不见的整句），提示收起后本轮整句才随帧显示；有效键由 `ShortcutConfig::accept_transpose_hint_key` 定，让路规则见上。
- 换位折扣 `correction_transpose_discount` 只用在纠正之间比，与原样比不减（否则 `zhongwne` 会误纠成 中文）。
- 全拼完整输入的跨边界换位只出备选。复用原样词图最优路径，跳过单整词及无单字或模型未知词的路径；只检查贴着弱位、能把后一音节首键归回前一音节的相邻换位（`mai'na → mian'a`）。纠正须命中含修复音节的多音节词，扣掉含个人折扣的换位代价后领先原样超过 2 nat。通常放第 2 位，有生成整句时在联合排序后放第 3 位。选词按修复音节的完整长度消费原键，记 `main → mian`。
- 触屏落点提示（`TouchHint`，记在 `Composition` 里、与每个字符对应）：手机键盘按下的点靠近两键交界时给出邻键与代价（`qingjian-mobile` 的 `gesture/spatial.rs`），桌面端没有。
  全拼与双拼用它降低对应那处替换的代价；拼音个个音节完整时也只试最压边的那一键，原样与纠正后各取前 `TIED_SEGMENTATIONS` 种完整切法里得分最高、没有占位音节的一种，后者要高出 `SPATIAL_EDGE_WIN_MARGIN` 才换。同一串拼音落点不同结果可能不同，所以带提示时不用 `correction_cache`。
- 九宫格不展开邻键，只补一条纠正整句（`query/nine_key/typo.rs`）：数字串走不通时试压边键、相邻换位与断点附近的邻键，走得通时只试最压边的那一键。纠正只走每个音节都打完的切法，上屏时吃完整段输入。

**常见错音**

- 错音表是 qingjian-dicts 的 `misreadings`（六列 TSV，`dicts.lock` 装成 `data/generated/misreadings.tsv`），壳在启动时 `Engine::load_misreadings` 读一次，不热加载；有一行读不懂就整张不用，只记日志。
- 只认整段输入恰好是一条误读、每个音节都打完的情形，不进整句。全拼按纠错前的切分查，双拼按解码后的音节查，九宫格与十四键按键码查；注音不用。
- 插在音节数相同的整词之后（最多让 `WORDS_BEFORE_SINGLE_CHARS` 个），没有整词时放第 2 位。目标词已经由拼写纠错或模糊音排在这个位置之前时留在原位，只加标注。已经由整句候选给出的也留在原位，不加标注。
- 错音候选（`Candidate::misreading` 非空）不进选词重排，上屏不记词频、选择与上下文链，也不给首选降权。各端显示用 `Candidate::display_text`，上屏用 `text`。
- 开关 `[general] misreading_correction`（缺省开，CLI `--no-misreading-correction`）。

**模糊音**

- `FuzzyRules::virtual_syllables` 把规则展开出的补充音节（`z=zh` 的 `zuang`、`in=ing` 的 `din`）建成 `fuzzy_trie`，作为完整音节参与切分；同音节数时标准音节先于补充音节。
  云端词学习与「像不像英文」的判定仍走标准音节表。
- 单个音节的模糊音单字排在原样读音的头一页单字之后（`SINGLE_CHARS_BEFORE_FUZZY`）：单靠 `FUZZY_PENALTY` 扣分时 `zi` 首选会是 只。
- 自定义模糊音 `[fuzzy] custom`（`音=音`，声母 / 韵母 / 音节三类，`custom_off` 列关着的）与内置规则一起反复套到不再增长，代价相同。模糊音缺省全关。

**零声母简写**（`Syllable::implied`，`[general] zero_initial_abbreviation` 缺省关，只作用于全拼）

- `a` 代表 a / ai / an / ang / ao，`e`、`o` 同理；`Syllable.text` 仍是敲的字母，`implied` 只在 `pattern()` 里生效。三条边界与对应测试在 `engine/tests/zero_initial.rs`。
- 开关下发用线程本地而不是全局静态，测试并行时互不影响（`Abbreviation` 守卫负责开关回来）。

**双拼与注音**

- 双拼解码带当前模糊音规则；自定义双拼一键多韵、零声母重键展开时每个位置最多留 `MAX_PATHS` 条读法按分数比，主读法管拼音行。学习键一律经 `Engine::choice_input_key` 解码成全拼，
  知意对齐（`choice_alignment_keys`）、评测归因（`diagnose_sentence`）也走解码后的全拼。`[general] shuangpin_full_pinyin` 开时走 `decode_mixed` 补全拼与交替混输读法；学习键、云联想、中英混输的比分与显示都用 `Engine::best_shuangpin_reading` 挑的那条（有完整读法只在完整的里挑，再比整句得分），不用纯双拼主读法，否则 `tongguo` 会按残读 `tuo'neng'gu'o…` 走。多读法与挑选结果按键串缓存在 `mixed_readings`，与 `span_cache` 一起清。
- 双拼简拼与双拼+简拼混输（`engine/query/shuangpin_abbr.rs`）：纯简拼 `decode_initials` 经 `Layout::partial` 支持零声母首键（至少含一个声母键，排除纯元音 `ae`）；纯双拼断尾时默认走独立 `abbr_span_cache` 的字节偏移 DAG（只查非补充词库）补充高质量简拼/混拼兜底读法；`[general] shuangpin_abbreviation`（缺省关，#1324）开时即使纯双拼完整也产出简拼/混拼读法按省略代价竞争（2 键走 O(1) 纯简拼快速路径，首页先留头几个纯双拼单字再接高频简拼词；3 键以上走 DAG，落后最优路径过多的混拼读法直接剪枝）。
- 双拼断尾纠错（`find_shuangpin_correction`）只在非法音节断尾或退化为纯声母时尝试；默认关闭「始终允许简拼」时仅纯简拼整词可与断尾纠错比分，混拼让位给 1 步换位/邻键纠错。
- 双拼词图物理邻键容错（`Layout::typo_variants`、`expand_positions_masked`、`shuangpin_as_typed_and_alternate`）：2 音节以上完整双拼先跑低成本原样路径；原样不可信（如 `njhc → nan'hao`、`womg → wo'meng` 全散单字）时全位置展开物理邻键（含微软/搜狗/紫光 `; ↔ l/p`，替换 `5.0` nat / 换位 `4.5` nat）救回首位，上屏对齐（`align.rs`）优先吃满整音节且不写入全拼个人敲错表；原样就是单个流畅多字词（如 `nihv → 你会`）零开销跳过；原样为含单字/未知词缝隙的多词长句时仅在弱位展开邻键供第 2 位备选，且不挤掉次优精确整句。接了整句生成时纠错备选不进生成与词图的联合排序（生成器按敲的拼音打分，不知道它改过键），截完整句展示上限后放第 3 位。
- 双拼全码反哺简拼（`abbreviation_key`、`mixed_abbr_choices`）：多音节双拼词上屏按各音节声母前缀记 `^<abbr>`（`zh`/`ch`/`sh` 保留两字母，其余取首字母，与全部双拼方案简拼解码串逐位一致，非翘舌词与全拼互通）；简拼排序时处于 `by_full_pinyin` 低层级，低于简拼直接选过的词，2 键码仍保纯双拼单字在前，退格撤回同步清掉。
- 注音声调不进查询、只进排序：`zhuyin::tone` 按 `data/tones.tsv` 算声调代价，整句词图按 `TONE_PENALTY` 打折，格子缓存键带声调。纠错、英文尾段换过切分的不给声调。
  `Ctrl + 标点` 出全 / 半角标点（`punctuation_for`，#397），三端统一。

**中英混输**（`engine/query/english_mix/`、`extras.rs`）

- 英文词位置：`[general] chinese_first`（缺省关，回放定的）关着时拼音不像话的输入英文排第一，开着时排第二；`english_in_chinese = false` 时英文既不进候选也不参与句尾分词（#766）。
  条数与位次：`english_max_in_chinese`（1–4）、`english_min_position`（1–9）。
- 句末英文（`EnglishTail`）与句首英文（`EnglishHead`）全拼、双拼都支持；头段自己能读成拼音的不切，双拼下尾段能完整解成双拼的不切。
  整段命中用户自造词，或在这串键（全拼、简拼都算）下选过中文（词与短整句都算）时（`has_chosen_plain_word`）让位给拼音读法。
- 混输与纯中文路径比较时统一扣残缺音节省略代价（`plain_partial_omission_penalty`）：纯中文路径每省略一个未拼全的音节都按固定代价折算，不设英文长度门槛；两字母缩写白名单与展示大小写解耦，且在纯双声母结尾边界收紧，免得简拼被误当英文尾。
  全拼与 `shift_letter = "compose"` 时按 Shift 打出的大小写会保留到混输候选。
- 全拼的句末英文词若至少四个字母，或为随包词表里的全大写缩写，会与整段纠错按静态分比较（纠错额外扣一次编辑代价）。
  个人英文词与随包词同等对待：只要不是完整拼音（白名单缩写除外）即可获有限个人加分，且个人使用至少 2 次、比分惜败在 `STATIC_ALTERNATE_SCORE_MARGIN` 内且未选过纯中文整词时给一次次选兜底；同段中英组合的手选记录与退格撤回沿用选择记忆通道，不把英文段带入拼音造词。双拼断尾纠错只会阻止少于四个字母的英文尾参与混输（小鹤 `woderust` 仍出「我的rust」）。
- 双拼 / 注音末尾落单一键是「还没敲完」，连前面能拼出整词（非用户词或主词库词）时整串不算拼音不像话（#753）；全拼两字母英文词没选过时让中文先。
- 英文模式纠错（`english/`）：4 字母起支持 1 处编辑；8 字母及以上且精确命中、前缀补全与 1 处编辑均为空时，用带宽 2 的栈上 OSA 距离（`within_two_edits`）兜底 2 处编辑，要求候选词同样至少 8 字母、首字母一致且词频 ≥ `MIN_TWO_EDIT_FREQUENCY`（3000）或用户曾选过。

**形码与混输**（`engine::query::code`、`engine/code_keys.rs`）

- 两个开关：`set_code_scheme`（码表 + 按键规则 + 日志键）与 `set_phonetic`，在 `query_inner` 进切分之前分派。形码候选 `syllables` 为空、上屏吃掉整段作用域。
- 混输是「拼音那条 Query 前面插上形码候选」：编码打全的形码词在前、拼音居中、只命中前缀的形码词垫后（一律形码在前的话 `kai` 首选会变成编码 `kaik` 的词）；码长以内不做拼写纠错。
- 自动上屏与顶字：纯形码用 `auto_commit` / `top`，混输单独用 `mixed_auto_commit` / `mixed_top`（缺省关）；五笔恰好 4 码才判唯一。`composing_code()` 只认纯形码，壳据此让标点先上屏高亮候选、空码时清掉编码。
- 纯形码下拼音那套靠 `ModeKeys::LETTERLESS` 与 `active_correction` 返回 `None` 关掉；译词、生词、输入日志与学习照常。

**辅码**（`engine/aux_code.rs`、`engine/query/direct_aux/`，设计见 `docs/design/aux-code.md`）

- 两种模式 `[general] aux_code_mode`：引导键（缺省）与双拼直接辅码（全拼自动回退引导键）。引导键模式的码段 `Engine.aux_code` 不进 `Composition`，
  `[general] aux_code_keep_empty`（缺省开）决定删空后停在辅码态；直接辅码与聚拢键（`aux_code_gather_key`，缺省 `/`）留在 `Composition` 里，在音节-辅码 DAG 上联合求解（单条 3 键辅码边扣 `DIRECT_AUX_PENALTY`，多字词库词同时命中 ≥2 条未锁定辅码边经 `aux_word_relief` 只收 1 份代价；最优路径未用辅码边时回落普通双拼，若存在覆盖整段的直接辅码词库整词则不挤占首选地补到第 2 位；确定辅码切分后沿该音节 + 逐字辅码约束跑多前驱 N-best，接通选词模型字分布与辅码过滤后的 P2C 生成融合，选词重排仅比较吃满整段作用域的辅码候选）。
- 截断到 `MAX_CANDIDATES` 之前先筛出命中码的候选（#1195）；`[general] aux_code_weighting`（缺省关）关着是过滤、开着是加权（不命中的接在后面，提示候选与补尾只在加权模式下走）。码段非空时跳过整句、英文、快捷、emoji、自定义短语与云联想。

**拼音行**

- 按哪种切分画由 `Query::spelled` 定，缺省对着首选挑；壳换高亮时调 `Query::follow`（`ganga` 的 尴尬 / 刚啊）。mac 存在 `Session::spelling`，Windows / Linux 存在 `Composed::Candidates.spelling`；Android 没有高亮移动，只跟首选。

**繁体输出**（`traditional`，`[general] traditional_variant`：`off` / `taiwan` / `hongkong` / `standard`）

- 只在 `Engine::query` 出口换字形并记「繁体 → 简体」，`commit` / `annotate` / `forget` 按表还原，所以词库、词频、用户词、输入日志一律是简体；云端词走 `convert_remember`。
- 换新键名是为了退回旧版本时旧版只认布尔、不会整个配置解析失败；旧键 `traditional = true` 读成 taiwan。字典由 `ferrous-opencc` 编译期编进产物。

**自定义短语与快捷写法**

- 短语支持权重（`weight` 1–999，缺省 10）、可选候选位置（`position` 1–9，留空排首位按权重降序；指定位置时按组插到对应 1-based 槽位，超出当前候选数顺延末尾不留空槽）与可选中文注释（`comment`），上限 `MAX_PHRASES`（10 万条）；`Engine` 内部按 `code` / `text` 建 O(1) 哈希索引，校验与去重均为 O(N)。
  英文模式下也插（#763），但只插不含汉字的，否则中文短语会在英文模式按空格直接上屏。时间变量（#800、#1171）在插入时展开，`stored_text` 按展开文本反查带变量的原文，时间已经走过的按去掉数字与星期后的样子找。
  0.3 之前只写 `position` 不写 `weight` 的条目读成权重 `11 − position`，不当固定候选位置。
- `ChineseGlossary`：独立于外语学习译文的中文词条释义表（UTF-8 TSV，`词条<Tab>释义`），按简体词条 O(1) 查并填入 `Candidate::comment`（自定义短语自带 `comment` 优先，繁体输出开着时顺手转繁），关闭外语译文时同样展示。
- `custom_phrase::merge_replacements` 把平台给的「输入码 → 短语」表（macOS 系统文本替换）并进来，Core 不管数据从哪来。
- v 模式的剪贴板参数只在 `shortcut/clipboard.rs` 一处改写（`[general] v_mode_clipboard_cb` 缺省关）；Windows 用 `arboard` 读系统剪贴板，不读青简剪贴板的历史库，macOS、Linux 还是 `NoClipboard`。
- v 模式日期的农历（`shortcut/lunar.rs`，换算只走 `lunar-lite`）与年号（`shortcut/reign.rs`）按输入精度给，插在前三条公历写法之后。年号表是 qingjian-dicts 的 `reigns`（八列 TSV，`dicts.lock` 装成 `data/generated/reigns.tsv`），壳在启动时 `Engine::load_reigns` 读一次，不热加载；Android 还没接。
  改元边界与「第几年」都按农历年月判；同一天几个年号时 `主线` 列为 1 的先列。
- 数量上限：`[general] emoji` / `kaomoji` / `symbols`（各 0–3，缺省 3 / 1 / 1，旧配置 emoji 的布尔读成 3 / 0）。emoji 表、颜文字、符号与 `words.tsv` 都在 `crates/qingjian-core/data/`，编进程序。
  一到十的 ①～⑩ 不走符号表：只在整段是一个打完的音节时插在第 `FIRST_SINGLE_CHAR_BY` 位（`ranking::insert_circled_number`），数字的读音太常打，不能紧跟在字后面。
- 中西文自动空格（`[general] auto_space`，缺省关）：上文取最近一条没退格的上屏末字，还没上屏过时用组句首键读到的应用前文，不知道上文就不补；
  上屏译词与连续选英文词的词间空格不看这个开关。
- Windows 英文模式数字选词补空格（`[general] english_digit_space`，缺省关）：数字选中普通英文词时，Server 在同一条提交里附一个半角空格并按空格直通记录；`Space`、`Tab`、符号、直输数字与中文模式不走这条。设置入口在「输入法切换」。

**符号面板**（`panel/`）

- 两端都由 qingjian-render 的 `render_panel` 画（候选窗选「系统绘制」时也一样）；开着时云端词与模型重排不往格子里写。「常用」按 `panel-usage.tsv` 里的用户使用次数提前，Android 直接读写 `PanelUsage`，桌面经 `PanelHistory` 注入。
- 「翻译」组的原文与进度在 `panel/translate/` 的 `TranslateDraft`，请求与选区翻译同一个提供方，结果在 `poll_prediction` 里截下不交给壳；`panel_preedit` 是要放进应用 preedit 的译文。
- Windows：面板状态在 Server 的 `dispatch/panel/`，窗口在 `ui/panel/`；翻译组译文靠轮询送到，DLL 记着写进文档的组句文字，变了就补一次编辑会话。
  没在组句时从菜单打开靠协议 `Frame::symbol_panel` 与 `IndicatorState::symbol_panel`；老 DLL（协议 < 9）收到的颜文字 / 符号候选降级成 `Emoji`。

**成对符号**（#928，`punctuation::Pairs`，`Engine::set_pair_punctuation`，中文开关是总开关）

- 光标后是什么只有壳读得到，Core 给的是有条件的指令：Windows 经 `KeyResult.caret`（`CaretEdit::Back` / `Skip` / `DeletePair`），Android 经 JNI 回 `insert:` / `skip:`，macOS 用合成按键。
- Windows：Chromium 系应用与系统代管的老输入框改选区不生效，这两类改成模拟方向键（`com/key/inject.rs`）；只限这两类，因为方向键在别处不一定挪光标（表格软件里会跳格）。
  退格删一对：系统自带的记事本这类应用没组句时不把退格交给 TIP（`OnTestKeyDown` 收不到），所以刚补完时临时登记一个退格保留键（`GUID_PAIR_BACKSPACE`），按下别的键就撤掉。
- 两个桌面平台挪光标都是异步的：发出的左移 250 ms 内敲右半边直接当跳过，免得读到旧光标又插一个；读不到光标后文时退格只在补完 2 秒内删两边，防光标已被鼠标挪走。
- macOS（`imk/controller/pairing.rs`、`imk/synthetic.rs`）要「辅助功能」权限，缺省关、用户打开时才申请，未授权时不补右半边。
  - 查授权要带上当前应用的 bundle identifier（`imk/accessibility.rs`）：macOS 27.3 起可以只允许几个应用，不带目标的 `AXIsProcessTrusted` 只表示「至少允许了一个」。
  - 合成按键投到 `kCGSessionEventTap`；`kCGHIDEventTap` 要整体授权。
  - 剪贴板的自动粘贴（`system/macos/{accessibility,paste}.rs`）是同样的规则，改一边时看另一边。

**越南语**（`vietnamese/`，Simple Telex）

- `TelexComposer` 只存原始按键，每次编辑后用 `vi` crate 重算写法，音节校验也交给它；桌面壳只维护模式与 marked text，不各写一套转换规则。
- 候选先按整段 `phrase_prefix()` 查短语、不够再按当前词补（`suggest_vietnamese`）；选短语用 `choose_phrase` 替换整段，按当前词追加会重复前缀。
  词表 `vietnamese.qj` 与反向释义 `vietnamese-chinese.qj` 来自词库仓库；模型重生成的译词写进个人表 `user-glossary-input-vi-zh.tsv`（`LayeredTranslator`，个人表优先）。
- 第三输入法共用 `qingjian-platform::candidate_menu::IndependentInputContext`（`vi:` 学习键），将来日语、韩语用各自命名空间，不复制菜单逻辑。
  语言专用分派会提前截获按键，方向键、Tab、数字与鼠标点击要显式路由回共同候选 API；译词快捷键要在第三输入法分派之前识别。
- 切换是三态：单击切换键「中文 ↔ 上次外文」，400 ms 内双击 Shift「英文 ↔ 越南语」；第一下 Shift 不立即改模式。Windows 经 `ModeChanged` / `ModeSync` 的可选 `vietnamese` 字段同步，新旧 Server / DLL 互相兼容。
- macOS 的坑：清空与提交一律用空 `setMarkedText:`，不能向客户端发 `unmarkText`（部分应用抛 Objective-C 异常，越过 FFI 后进程 abort）；首键先更新 marked text 再读光标、显示候选窗，否则 IMK 回调重入。
  右键菜单可能按「deactivate → 查询菜单项 → 点击」回调，要保留最近激活的控制器作后备，否则点击后找不到会话。

**其余入口**

- 按词跳 `hold_next_word`（`[shortcut] next_word`）与按音节首字母跳光标 `move_cursor_to_syllable`（`[shortcut] syllable_jump`）：Windows DLL 只在组句中把当前用得上的 `Ctrl + 字母` 动态登记为保留键、
  退出组句立即撤掉，免得 Electron / QQ 在 `OnTestKeyDown` 层抢走 `Ctrl+Z` / `Ctrl+V`。
- 候选右键改译文：手工修改用平台原生输入框收文字，`set_candidate_translation` 写个人释义表；模型重生成（`request_candidate_translation`）只替换第一条译词，原有读音与后续释义保留。私密输入、没选学习语言或没接 Predictor 时不发。
- 通讯录（`contacts/`，设计见 `docs/design/contacts.md`）：名字收成只够进整句词图的小词库，查询末尾把整段对得上的名字挪到第二位；上屏名字时学习与输入日志静音，云联想请求去掉名字。
- `EngineSession` 是可挂起的输入状态（组句、标点、历史、学习链），`swap_session` 在同一个引擎里交换，共用词库与落盘服务；`discard_input` 用于隐私能力变化时无痕清理，`set_private` 只切写入开关。
- 异步预测按请求序号存待处理状态：组句请求与翻译请求各只留最新一条，旧请求与清空输入后的结果丢弃。
- `raw_preedit()` 只读返回未上屏组合与字节光标，与 `take_raw()` 共用文本生成，不查候选、不学习、不记日志。
- 语音：结果一律经 `Engine::commit_voice` 上屏（转繁体、记历史与输入日志，不记词频）；系统识别器留在各平台壳里。滑行：`SwipeDecoder` 解出的字母由壳像点按一样逐个送进组句。两者设计见 `docs/design/voice-and-swipe.md`。
- 剪贴板与手机端用到的纯文字工具：`sentence::text_pieces`（拆词，拼起来正好是原文）、`otp::detect`（验证码，只有带明确标签的才能用来排除剪贴板历史）、`email::email_completions`、`calculation::calculation_completions`、
  `emoji::skin_tone_variants`、`code::looks_like_code` / `highlight`。

## crates/qingjian-translate

- `Glossary` 是本地 TSV 释义表（词性 + 译文）；`LevelTable` 是词汇等级表（`assets/levels/levels-{en,ja}.tsv`，CEFR / JLPT，`uv run tools/corpus/levels.py` 从 `data/levels/` 生成，来源见 `assets/levels/README.md`），只给「统计」页用，不进候选。
- `downloaded_glossary` 给设置页下载的释义表位置（`downloads/glossaries/glossary-<语言>.qj`）：壳先找它再找随包的，并轮询这个目录（`extra_dictionaries::snapshot`），变了就重装译表。

## crates/qingjian-learning

用户侧落盘。各表的格式、上限与常数依据在各自类型的 `///` 里；与排序相关的常数（`CHOICE_TIERS`、`WORDS_BEFORE_ALL_SINGLE_CHARS`、`USER_WORDS_BEFORE_SINGLES` 等）在 core 的 `ranking/`、`engine/query/phonetic/` 与 `engine/choice/`。

- `FrequencyLearner` 的各张表：`user.tsv`（选择次数）、`user-choices.tsv`（按输入串记的选择）、`user-words.tsv`（用户词，主词库同格式）、`user-english.tsv`（个人英文词）、
  `user-typos.tsv`（个人敲错表）、`user-ngram.tsv`（个人二元 + 三元，整句与词级排序里与静态模型插值）、`user-demoted.tsv`（右键降权，私密与关学习时照记）、`user-cloud-blocked.tsv`（删掉的云联想词句，云联想再给同一词句时滤掉）、`learning/user-code-words.tsv`（形码自造词，按方案分）。
  降权与云联想屏蔽的记录日期在 `user-demoted-days.tsv` / `user-cloud-blocked-days.tsv`，只给设置页显示，不参与排序。
- 输入法与设置程序会同时开着同一组学习表：`sync_from_disk` 在写盘前与各壳轮询配置时按文件戳比对，对方删掉的跟着删、新增的合进来，次数按上次同步时的值比（对方减了就跟着减，加了取大的），没落盘的留着；
  主文件不在了的那张表按清空处理（「全部清空」就是删文件），各表分开判断，读不到文件信息当没变。
- 后台写盘那一批没收完之前不看磁盘，免得把自己刚写的当成对方改的；主表与日期侧车分两个文件，各自写成了才更新各自的基线。
- 输入习惯导出成 `.qjz`（`Kind::LearnedHabits`）：装全部学习表，不含生词本与统计；导入时次数取大、日期取晚，同词保留本机拼音，重复导入结果不变；撤销导入只退回导入带来的次数与条目，之后学到的留着。
- 选择记忆的泛化在**记录侧**做：除字面键外在读音键上另记一份（双拼、简拼选的，全拼再打也认账），单字母简拼不泛化；查询只看字面键，短串不带走长串下的选择。
  全拼选多音节词时另按简拼记一份（键 `^` + 各音节首字母），排序里比真在那串键下选的轻得多，中英文谁在前也不看它。
- 所有盖住整段的候选（词库词、用户词、词图整句、通变生成整句）共用 `user-choices` 这一套选择记忆。默认上屏的首选整句不写 `user-choices`，免得误按空格的错句反过来压住后来的手选。
- 自动造词按来源分层（`user-words.tsv` 可选第四列 `auto`）：手动逐字 / 逐词拼出的整段（最多 20 字）与 Tab 接受的云端整句（#604）记为高意图用户词，立即高权重生效并走长半衰期；
  整句一次上屏顺带合成（全是多字词、最多 6 字）或连选跨段拼出的词（合计最多 4 字）记为低意图自动造词，初始词频低且走短半衰期，复用达标后转正。新造的词退格改选时删掉，已有的只回退选择记录。
- 跳过首位隐式降权（Skip Decay）：用户跳过首位改选其它完整候选时，衰减首位在当前输入串下的选择计数；若首位是用户词且本次输入命中其完整拼音，同步减半全局词频（简拼下跳过只减简拼选择，不误伤全拼）。
  退格撤回时连同原 `last_used` 精确还原，不把旧词刷新成今天；从首位单取一字（`pick_char`）与私密通讯录首位不触发。
- 拆字表与笔顺表由壳用 `Engine::set_char_tables` 给目录，第一次用到才读，同一个目录一个进程只读一次；没装时问字只剩码点输入。
- 拆字（U 模式）支持 `'` 手动切分部件；选字上屏按候选真实读音记入词频与选择记忆，退格可撤回。
- 个人英文词只学「像一个词」的原样上屏：切不成完整拼音、也读不成「拼音头 + 英文尾」，否则打不出来时整串上屏的失败拼音会反过来堵住混输。
- 五笔组词：`[auto_phrase]`（缺省开、4 字）只管五笔连续组词，拼音学习不受它影响；随包 `wubi86.qj` 由加载器登记 `phrase_rule`，用户方案要在 `scheme.toml` 显式声明。
  形码相关的入口（`phrase_code`、`wubi_temp_pinyin` 的 `z` 反查、`shows_candidate_code`、`[code.<id>] show_code` / `clear_on_empty`）见 `engine/code_keys.rs` 与 `code_scheme.rs`。学习组件的注入集中在 `engine/setup/learning.rs`。
- 删除整句（`Engine::forget`）清选择记录与用户词，短整句再用 `forget_pair` 删相邻两词的转移；退格撤回（`apply_retraction`）在新选候选的读音键与刚删那次的键串一致时也触发（手误打成 `zuoshangjao` 纠回再选）。
- 没接选词模型时的单字调序在 `engine/choice/context.rs`：按上文、个人接续、位置先验与最近纠正（`RecentPicks`，只记没要首选、挑了别的单字的那次，只在内存）重排前一页单字。
  章句是词级模型，高频双字词合成了一个词，单字上文时补算 `ln P(prev+c) − ln P(prev)`（`好` 后 `ba` 出 吧）。逐字新用户回放脚本是 `eval-dev/scripts/synth_char_user.py`。
- 紧邻数字后的单位与量词加分（`engine/digit_context.rs`）：`UNITS` 表里的词盖住整段、读音正好时，词级得分加 `DIGIT_UNIT_BONUS`，选择次数按同音里选得最多的算：次数比得分先比，又不分前面有没有数字，不这样算，用过一阵的人平时常打的 好、可 会一直压着 号、克。加分要小到压不过「和、是」这类常跟在数字后面的字，改表或改常数时拿真实文本里「数字 + 词」的样例比。
  前面是不是数字，优先看应用给的光标前文（`rescoring_before`），没有时看 Core 自己记的 `DigitContext`（与标点用的 `digits_before` 分开：那个在打第一个字母时就清了）。数字透传照旧断开上屏链，两侧的中文不记成词对。
- 手机笔画键盘：`Engine::set_stroke_mode`，缓冲区存 `h` / `s` / `p` / `n` / `z` / `?`（任意一笔）/ `'`（分字），查询在 `engine/query/stroke.rs`，单字查笔顺表、多字词用首段常用字的读音扫词库再逐字核笔顺，不另建索引。
  左列部首的笔顺（`stroke/mod.rs` 的 `RADICALS`）必须与笔顺表一致，有测试比对。笔画模式下不走纠错、辅码、问字与联网预测。
- 九宫格 / 十四键的模糊音与中英混输在 `engine/query/nine_key/{fuzzy,english}.rs`：模糊音按键盘增量建表，拼音行与上屏消耗沿 DAG 对齐，保证模糊音节长度与键数不等时（`94` 对 `zhi`）精确消耗输入键。
- 时间衰减（`frequency_learner/decay.rs`）只用在排序权重上，记录本身冷了一年（`COLD_DAYS`）才清；最近使用日记在 `*-days.tsv` 侧车里，主表保持旧格式，旧版本读到新文件不丢数据。`--tune decay-days=` 可覆盖半衰期。
- `InputLog`（`input-log.jsonl`，`[general] input_log` 缺省开，只写本机）：每次上屏一行，给离线回放评测与个人模型用。
- `UsageStats`（`usage-hourly.tsv`）：每次上屏当场追加一行，读时同一时段相加，行数多了才整理重写；0.2.2 以前的 `usage.tsv` 照读不写，降级回老版本两份不冲突。
  壳把输入引到自己的工具框时 `Engine::set_metered(false)`。派生数统一在 `usage_stats::figures`，PC 设置与安卓 App 都只调这里，以后多端同步按同一口径。
- `VocabularyBook`（`user-vocab.tsv`、时间线 `vocab-log.tsv`）：生词本，例句由 Core `ExampleCollector` 攒、整句经 `qingjian-predict` 的整段翻译线程补译。
  设置程序的生词本页也写这个文件，两边写前 `refresh` 合并对方的删除与「认识」；私密输入只读不写；`[general] vocabulary = false` 时也不写、不标生词，候选旁的译词不受影响。「看到」按上屏那一刻屏幕上那一页算（壳画完调 `note_displayed`）。
- `ClipboardHistory`（`clipboard.jsonl` + `clipboard-images/`，图片按内容哈希取名）：安卓用的剪贴板历史，增删整份原子重写；上万条或要全文搜索时再换 SQLite。桌面的剪贴板见「青简剪贴板」一节。
- `PhraseBook`（`phrases.json`）：常用语，`custom_phrases` 把带码的换成 Core `CustomPhrase`。
- 各表落盘走 `storage::write_atomic`，加载按行容错；壳激活期间每 60 秒 `flush_learning`。崩溃时缓冲区字母原样上屏，见 architecture.md「崩溃不丢」。

## crates/qingjian-predict

- `CloudPredictor`：`Predictor` 的网络实现（async-openai，OpenAI 兼容接口），后台线程按种类各留最新一条待发请求，组句联想、整句翻译、候选译文重生成（`CandidateTranslation`）互不覆盖；`submit` / `poll` 非阻塞。`PredictConfig` 是 `[predict]` 分节。
  只在组句中联想：云端词补进第一页末尾 `[predict] slots` 格（缺省 2，排布在 Core `CandidateLayout`），整句补全在 preedit 右侧（Tab）；上屏后不联想，本地历史不进请求。
  云端词逐字对齐汉字拼音，连续 ASCII 字母数字须整段对齐（忽略大小写），不占拼音容错额度；混合词上屏记选择与转移，不把英文段带入拼音造词。
  简拼过半时只求整句补全（`mostly_abbreviated`），九宫格发拼音行而不是数字，所以要先 `query` 再 `request_prediction`。
- 请求控制：防抖 300 ms、最短起始间隔 3000 ms；`request_manual_prediction` 跳过防抖、遵守间隔；401/402/403 暂停 10 分钟；SDK 隐式重试关闭。
  worker 同时等待请求、网络任务与发送时刻：清空或新的组句 / 问字会撤销在途组句 / 问字，过期结果不投递、不缓存，已发出的两类翻译照常完成。
  输入清空时 Windows `Router::recompose` 调 `cancel_prediction` 撤销待发请求，只作废序号的话 worker 仍会发出去、占用请求间隔。翻译请求出错时 worker 回空 `Prediction`，壳当场报失败、不干等超时。
- 参数兼容（测试连接、联想、释义、翻译共用一条路径，能力按 `ChatPolicy` 记住）：400 / 422 明确拒绝可选参数时省略 `temperature` / `reasoning_effort` / `thinking`；`max_tokens` 被拒改用 `max_completion_tokens` 并预留 4096 token 给推理，替代字段也被拒就报错，不去掉生成上限。
  每次重试都要实际改变请求，认证、限流、服务端错误与含糊的校验失败不降级。回复格式按 `json_object` → `json_schema` → 不约束逐级降，`json_schema` 用各调用方的 `ReplySchema`，**改了提示词的输出格式要同步改它**。
  取正文只读 `choices[].message.content` 与 `finish_reason`，不按封闭类型解析整条响应（OpenRouter 的 `service_tier: "asap"`、网关把 `role` 放在 choice 上都不影响）。
- 各端共用一份请求规则：`chat`（`ChatPolicy` 拼请求体、按 `ApiFailure` 改写重发并记住、取正文）、`Pacing`（防抖与最短间隔）、`Suspension`（账户失败暂停），都不联网。
  `network` 特性（`native-tls`、`rustls` 都带上它）只管 reqwest 收发与后台线程；iOS 键盘扩展关掉它，由 `URLSession` 收发，状态码与响应原文交回 qingjian-mobile 按同一份规则处理。
  手机的节奏参数（停键 500 ms、间隔 1 秒、超时 10 秒、云端词 2 个）在 `qingjian_mobile::cloud`，安卓与 iOS 共用；iOS 还没有结果缓存与释义攒批等待。
- 用量：每次 HTTP 尝试都计（含兼容重试），`api-usage.json` 只存计数，文件锁合并跨进程更新；缺 usage 记未知、不估算。另追加 `api-usage-hourly.tsv` 给统计页画图（`ApiUsageHours`）。
- TLS 由 feature 选：缺省 `native-tls`（桌面与 cli）；安卓关缺省开 `rustls`（ring + `webpki-roots`，经 `tls_backend_preconfigured` 交给 reqwest；不用 `rustls-platform-verifier`：它在安卓要 Java 侧组件）。直接用 async-openai 的 `tools/gloss-gen` 自己开 `native-tls`。
- `CloudGlossFiller`：释义兜底，独立线程，随包释义表没有的词上屏后攒批问，结果写进个人释义表 `user-glossary-<语言>.tsv`；另一条整段翻译线程给生词本时间线用。
  释义提示词按学习语言分派（`gloss/prompt.rs`）：德语要求名词带冠词且首字母大写、动词用不定式，译文长度与字符白名单在 `clean_text` 里按语言设限。
- 问字（问字键缺省 `u`，`?` 开头要 `[shortcut] question_mark`）与表达式前缀均可设为 `""`（`ModeKeys::DISABLED`）关闭对应字母入口（#1353），未关闭时共用 `english_word_candidate`：整段命中英文词表时本地出英文词、不发请求，所以 `unchanged` 不被问字吞掉。独立日历快捷缩写（`rq` / `sj` / `xq` / `jq` / `jr`）受 `[general] calendar_shortcuts` 控制（缺省开，双拼 / 注音下默认不按原键触发，#1333），关掉后仍保留 `v` 模式与「日期 / 时间 / 星期」关键词扩展。
  `PredictionKind::Translate` 是「翻译选中文字」，汉字为主译成学习语言、外文译回中文（`translation_target`）。

## crates/qingjian-voice

- 火山引擎豆包流式识别（`volcengine/`）：每段识别一个后台线程，阻塞的 tungstenite WebSocket 跑在 rustls 上（加密实现显式给，不装进程级缺省），握手后读超时 20 ms 轮流看有没有新录音。
- 帧格式在 `protocol.rs`（有单元测试）；`X-Api-Sequence: -1` 是文档要求的固定头。`test_connection` 识别半秒静音给设置页用；`VoiceError::describe` 给用户的中文文案，`#[error]` 英文给日志。

## crates/qingjian-format

- `.qj` 数据容器（mmap 读、零拷贝视图、可落盘哈希索引、元数据）；`dict-convert pack dict|lm` 生成，`bundle.sh` 在 TSV 更新时自动重打。设计见 `docs/design/architecture.md`「数据文件：`.qj` 容器」。
- `qjz` 是分发用的压缩 `.qj`（词库仓库 Release 附件、设置页导入），按魔数认算法。`unpack` 先解到 `.qj.part`、校验种类、放掉映射后再改名（Windows 上映射着的文件改不了名）；解压上限 1 GiB 挡压缩炸弹。
  引擎不直接读 `.qjz`：解到堆上要多占整份常驻内存，也没了 mmap 按需换页。

## crates/qingjian-neural

模型的来龙去脉与取舍见 [neural-rescoring.md](neural-rescoring.md)；常数依据在各自的 `///` 里。

**含章（`hanzhang/`，candle）**

- GPT-2 风格 decoder，导出成 `model.safetensors` + `config.json` + `vocab.json`；features `accelerate` / `metal` 换后端，壳用 `metal`。
  Metal 缺 `MTLResidencySetDescriptor`（如 macOS 14）时改用 CPU/F32，否则 candle 建设备时 panic。
- 通变的 `input_spec` 为 `p2c-context-v1` 时按训练协议拼入光标左文与任务标记，旧版权重沿用原前缀与解码。
- CPU 有 AVX2 + FMA 时线性层量化成 int8（`hanzhang/char_lm/q8_matrix/`）。不用 candle 的 `QMatMul`：它按编译期 `target_feature` 选 SIMD，缺省目标只有 SSE2，
  整个程序开 AVX2 又会让没有 AVX 的赛扬 / 奔腾机器起不来，所以自己写运行时探测的。`QINGJIAN_NEURAL_DTYPE` 可强制 f32。
- `CharLm` 在最多 4 线程的专用 rayon 池里跑（`threads.rs`）：用全局池时线程多的机器 CPU 几乎全耗在空转。

**知意（`zhiyi/`，选词模型 `ChoiceScorer`）**

- candle / safetensors 版（macOS、Linux 与 Windows 新代模型，Linux 仅开 feature `zhiyi`、不引 ONNX）与 int8 ONNX 版（feature `zhiyi-onnx`，Windows 兼容旧包）共用分词、对齐与序列拼法。`ort` 用 `load-dynamic`，运行时加载 `onnxruntime.dll` 1.24.4，由 `apps/windows/installer/fetch-onnxruntime.ps1` 取并核对 SHA-256。
  ORT 两线程；关掉它的空转（`intra_op.allow_spinning`）查询反而变慢，没关。DirectML 不用：序列长度每次都不同，集显比 CPU 慢好几倍。
- 分词是自己的 `zhiyi::bpe`（只编码），不用 `tokenizers`（常驻与加载峰值都大得多）。两组对拍测试要设环境变量才跑：`onnx_agrees_with_candle`、`tokenizes_like_the_reference_tokenizer`。
- 两代模型（L12 与 feather）同一份代码、按模型包认格式；格式差异（`choice_compact`、`prefix_mask`、`next_word_decoder`）见 `zhiyi/` 的注释。
- 字分布头 `char_logits` 每行只在这个音节读得出的字里做 log softmax：Core 的字分数以这一行最好的字为参照，参照得是读得出的字。它不管字与字之间连贯，所以只当整句词图里的字分数，成词交给词图。
- 整句解码器（`cpu_fast/decoder/`，模型包带 `next.start_comp` 与 `next.slot_in` 才加载）：看着整句编码器的输出做束搜索，每步只许写读得出接下来几个音节的词元（字音表来自 `unified_vocab.json`），音节写完才许结尾。
  - 束宽 `COMPOSE_BEAM`、给 Core 的条数 `DECODED_SENTENCES`；落后太多的束按 `DONE_PRUNE_GAP` / `OPEN_PRUNE_GAP` 剪掉。后面还有选词头与语言模型重排，所以不再拿解码器自己当语言模型重打一遍分。
  - 读出矩阵只留简体汉字与结尾那些行（`ComposeVocab`），全词表算一遍白费一半以上。上文不变时编码器前缀、交叉注意力 K/V 与 n-gram 记忆位复用 `CachedComposePrefix`。
  - 同一套权重还能预测下一词，没有加载。
  - 这类模型没有字分布头，`char_logits` 那一路对它不生效。
- 各模型的权重档案在 `zhiyi/profile.rs` 的 `builtin_profile`，每个模型单独扫参（同一个值换了模型不一定还好）。整句候选的语言模型分乘 `sentence_terms_scale`、位置先验乘 `sentence_rank_scale`（未设时沿用 `sentence_terms_scale`）：整句先后本来就是词图按语言模型排的，照算等于数三遍；解码器整句模型的词图首位不含模型意见，单独压低整句位置先验而不影响词级先验与个人学习。三个音节以内的整句改乘 `short_sentence_rank_scale`（未设时与长句相同）：线索少，同音候选的模型分接近，词图的先后带着词频与个人学习，更可靠。

**Core 侧怎么用**（`engine/choice`、`engine/rescoring/`、`engine/query/generating.rs`）

- 带解码器的模型不给词图字分布，整句在胜出的切分上要一次（`engine/choice/compose/`），和词图的整句一条隔一条排进重排池（`converting/decoded.rs`），词图首选留在第一：它带着个人学习与用户词。
  解码器只认敲的读音，末音节没打完、词图按敲错边读通、注音敲了声调时不用它；后面有英文尾巴时只拿它写前面那段中文（`english_mix/tail.rs`），那段用户选过就不换。
- `SentenceScorer` 一个 trait 给两种条件：`context`（光标前文）与 `keys`（这批路径共同解释的那段按键，不是整个作用域，免得英文尾那条背上没覆盖的字母）。
  字级的知微用 `context`，P2C 的通变用 `keys`。字级模型没有下岗：它是移动端「光标联想」那类 `P(下一段 | 前文)` 的基础，P2C 的 `<eos>` 切断上文，结构上做不了。
- **神经分只决定名次，不写回 `Conversion::score`**：P2C 分比静态分高十几二十 nat 且随句长变，写回去会污染拼写纠错（原样 vs 纠正）与中英混输（头段 vs 整段）这些按静态尺度定门槛的比较。
- 异步：查询不等模型，缺分的记下来，壳停键后 `request_rescoring`、`poll_rescoring` 到了再查一次（只有最新那次请求到了才返回 `true`）。
  桌面三端共用 `RESCORE_DEBOUNCE`（30 ms）防抖，两个后台线程交结果都调 `set_rescoring_wake` 即时唤醒事件循环，若下一轮仍缺分当场直发、不再多等一次防抖。
- 前文优先用壳给的应用光标前文，没有就用当前应用最近上屏的字（`InputHistory`，按应用分开记，`[model] context_memory_seconds` 过期）。
  - macOS：Chrome / Electron / Zed / Qt / Firefox 等非 AppKit 应用的 `-length` 会返回 `0` / `-1`，所以 `TextClient::surrounding_text` 只在 `length` 为正且不小于光标位时拿它截断；`length <= 0`、光标在 0 且不读后文时回 `None`，防止终端占位桩覆盖本地历史。
  - Windows：TSF `surrounding` 与 macOS 一样读 192 字符。插入点在文档开头时报空前文（Engine 不退回历史），但只在同一输入框读到过字时才报，从没读到字的宿主退回历史。
  - Linux：进入组句时把 `surrounding.before` 喂给 `set_rescoring_context`。
  - 退回本地历史时，`note_backspace` 同步弹出末字；macOS 与 Linux 在组句外破坏性编辑快捷键（macOS `⌥⌫` / `⌘⌫` / `⌘A/V/X/Z` / `⌃A/B/D/E/F/H/K/N/P/U/W`，Linux `Ctrl+A/V/X/Y/Z` / `Ctrl+Backspace/Delete`）清当前应用历史，Windows TSF 不组句时这些键不经 Server，还没有；macOS 换输入框时也清，Windows 还没有「换了输入框」的信号。
- 知意选词一次请求沿用首个可比候选的输入单元，覆盖整段输入的末音节补全也参与打分。整段纠错生效时按纠正后的拼音对齐（原串对不上任何候选），选过的长词按敲的原串与纠正后的拼音两个键查。首条为完整敲出的词库词且有同读音候选时，先按原分数选组内代表，再以该读音的总概率、代表词的语言模型分和位置先验与补全词比较。补全词要在模型概率和融合分上同时胜出。若首组仅有组句而其他读法的等长词库词获过半概率，组句与该词按相同尺度计算语言模型分和位置先验。首条为未学过的词库词且有真实中文前文（至少 `UNLEARNED_CONTEXT_MIN_HAN` 字）时，同读音候选按 `UNLEARNED_CONTEXT_LM_SCALE` / `UNLEARNED_CONTEXT_PRIOR_SCALE` 放宽静态词频先验让模型按语境挑词，其他读法与补全保持满额语言模型分与完整先验，护住用户敲的读音；用户已学过的词保持完整位置先验。重排窗口内的非首位整句按融合总分降序排（词级候选的先后不动），`trim_sentence_alternates` 截断时留下的才是模型的次优整句。
- **生成器**：拼音干净且至少 `GENERATED_LEAD_MIN_SYLLABLES` 个音节时生成的整句排在词图整句前面；更短、末尾没打完、纠正过的词图第一、生成第二
  （短输入里词图带着个人习惯，生成器没有，会把 版本好 / 不一致 换成 坂本号 / 不移植）。切分读不通整段（中英混输、`v` 起不了音节、纠错生效）时照旧生成的在前。
  生成句与词图整句同文时用词图那条（带读音，上屏能学）；生成的候选没有音节对齐，上屏吃掉整段、不记学习。漏的是英文词本身就是合法拼音的（`api` 读成 `a pi`）。
- 联合排序：拼音干净且接了三元模型时生成整句与词图整句合进一个池子按 `P2C 分 + FUSION_LM_ALPHA × 三元分 + 个人学习增量` 排（`fuse_generated_and_lattice`）。
- 整句备选：前台按 `sentence_display_limit` 随音节数递减展示，接了选词模型时（3 音节及以上）后台仍先要 16 条整句重排再截；Viterbi 在需要多条整句（`k > 1`）时按节点保留多条历史以给后续路径留出真实备选；13 个音节以上沿最优路径拼接备选（`sentence/viterbi/splice.rs`），短句不拼（拼出的备选几乎都与最优路径同字，等于给它多投票）。
- 用户选过的三字及以上词（`chosen_long_word`）选择次数多时直接排第一：模型看不到个人学习，也不认识 左上角 这种词库词或自造短词。

**CLI 评测入口**（都不上屏、不学习）

- `--neural <导出目录>`（`--neural-weight` / `--neural-context` / `--neural-async`）、`--eval-p2c`、`--eval-generate`（P2C 自由生成，量重排架构的上限代价）。
- `--eval-details <输出.jsonl>` 存逐句候选与耗时；没命中的另记 `loss`：`unreachable`（词库拼不出）/ `segmentation`（换切分才拼得出）/ `pruned`（被格子名额剪掉）/ `search`（被束搜索挤掉）/ `scoring`（分数低）/ `assembly`（候选组装排错），由 `Engine::diagnose_sentence` 把原句强制对齐到同一张词图算出。
- `--eval-cold <样本.jsonl> --cold-output <结果.jsonl>`：冷启动字词实验，强制缺省配置与内存学习器、不碰个人数据；`--cold-model` 同时测 P2C 生成。只量候选覆盖与排序代价，不改产品行为。

## crates/qingjian-lm

- 只有 `TrigramModel`：`LanguageModelFiles` 在数据目录找 `zhangju-full.qjm` / `zhangju-lite.qjm`（桌面先找完整版、Android 先找轻量版），都没有就退化为一元词频整句；不读二元 `lm.qj`。
  `.qjm` 是 `Kind::TrigramModel` 容器（`dict-convert pack trigram` 生成），也兼容裸 `ZYNGRAM1`（如知意 `zh.ngram`，LGPL-2.1-or-later，只在 CLI `--ngram` 评测对比时读，不随包；Windows Server 启动时清掉旧版留下的 `downloads\models\zhiyi-ngram`）。读取器按文件头注释的格式自己实现（知意的代码是 GPL-3.0-only，不搬）。
- 一次映射经 `Arc` 同时挂成 `LanguageModel`（整句）与 `PhraseModel`（选词重排里给整段候选打 ln P(候选 | 上文)）。词表含 `<s>` 时句首查询按 `BOS_WEIGHT` 插值。
- `successors` 给上屏后的联想（`Engine::follow_ups`，手机键盘的候选条用）：补回被分词器吞进合成词的高频搭配（`COMPOUND_SUCCESSOR_OFFSET`）；联想词上屏走 `commit_follow_up`，不算选词、不计键数。排序与整句转换同一套插值（`UserNgram::blend`，看前两个词），个人接续按占比算，不单独定插值常数，只取次数最多的 `MAX_PERSONAL_SUCCESSORS` 个；整个词接不满时按词尾两字、一字补。标点只在「吗」「呢」后建议问号（`follow_up_question_mark`），不按词学标点：接哪个标点看整句，不看末尾的词。
- `dict-convert bigram` 只用来统计语料一元词频（`lm-unigram.tsv`，给 `lexicon` 建词库用）。

## crates/qingjian-platform

- `Config`：TOML 配置，首次运行写模板，`set_value` 用 toml_edit 原地改键保留注释（分节写成 `code.wubi86` 就是嵌套表）。导出导入（`config::transfer`）去掉 `[[custom_phrases]]`、`predict.api_key`、`status_bar.x/y`，导入时这几项保留本机原值。
  自定义短语独立存于配置同目录 `custom-phrases.tsv`（6 列带转义 TSV，O(N) 读写，读到 `config.toml` 里的 `[[custom_phrases]]` 就并进来再移走，写错的条目与写错的行都留原处，文件读不了时拒绝保存），导入认青简 TSV、青简 TOML、「文字<Tab>输入码」2–5 列文本（Rime `custom_phrase.txt`）与一行多候选 `码: [a, b]`；自定义中文词条释义表存于同目录 `chinese-gloss.tsv`，三端热加载均独立监听这两个文件与 `blocked-words.tsv`。
- 按键配置：上屏键 `[shortcut] commit_candidate` / `commit_raw` 支持单字符串或非空数组（`CommitKeySet` + `CommitKeys::route`，Windows 与 Linux 共用，macOS 还没接；注音缺声调时空格仍先补一声，#1264、#1445）；
  二三候选直选 `[shortcut] select_second` / `select_third`（`QuickSelectKeys`，三端共用，两项相同时都失效，双拼占用 `;` 与辅码触发优先）；中英切换 `[shortcut] switch_mode` 与 `[general] english_mode`。
  只在组句时拿走的组合键（单字模式、按词跳、以词定字）的有效值由 `ShortcutConfig::single_chars_key` / `next_word_key` / `pick_char_key` 给，三个桌面壳共用：撞上别的组合键或「译词修饰键 + 数字」时让给对方，以词定字另让开单字模式、按词跳与所有翻页键。
  macOS 的 `delete_syllable_key` 与 `cancel_composition_key` 沿用这套规则，另让开已有组句组合键。两者相同时优先向左删除，避免误清整段。
- 输入方案是两条独立的轴：拼音侧 `[general] scheme`（全拼 / 双拼九套 / 用户双拼 / 大千注音 / 关）与形码侧 `[general] code`，都开就是混输。分两条轴是因为单选的 `scheme` 表达不了混输；旧键（`shuangpin` / `zhuyin` / `scheme = "wubi86"`、`wubi`）都还在读、文件不自动改写。
- 方案发现：底层解析、目录扫描与导入移除抽到了轻依赖的 `crates/qingjian-schemes`（`code`、`shuangpin`、`import`、`SchemeMeta`、`CodeRules`），桌面端（`qingjian-platform::code_schemes` / `shuangpin_schemes` 重新导出）与移动端（`qingjian-mobile`、`qingjian-android`）共用。手机设置页的列表、导入与移除在 `qingjian_mobile::schemes`，JNI 与 iOS 的 C ABI 只转一层；导入撞上别的方案的 id 时换成带序号的 id，种类与名称都相同才原地更新。`code`（形码）与 `shuangpin`（用户双拼，`type = "shuangpin"`）共用 `schemes/<id>/scheme.toml`；随包方案目录由壳给，同 id 的用户方案盖过随包的。压缩包解压留在移动壳侧（Android `ZipInputStream`、iOS `Compression`），Rust 侧不引 `zip` 依赖。
  用户在设置里改的规则存 `[code.<id>]`，盖过 `scheme.toml`。id 不能撞拼音侧写法与日志里的 `wubi`，因为输入日志把两侧拼成 `<拼音>+<形码键>`。内置九套双拼仍编在 Core 里，回放与 CLI 不依赖外部文件。
- `SchemeSlot` 是壳持有的「装着哪套」：热加载时码表文件没变就不重读（多半改的是别的设置，8.9 万条每次重读白花），只改规则走 `set_code_rules`；`prepare` 可在后台查找与加载，`apply_prepared` 不碰文件系统。用户方案的名字也由它给（`scheme_label`）。
- 词库开关：屏蔽词独立存于配置同目录 `blocked-words.tsv`（词、`exact` / `contains` 两列，自定义短语不受影响；`exact` 只挡这一个词、不分大小写，见 `BlockedWord`；按简体比，在转繁体之前过滤；读到 `[dictionaries] blocked` 就并进来再移走，文件读不了时拒绝保存）；`[dictionaries] base = false` 时基础词库只出单字（字与读音只在基础词库里，整本摘掉就打不出字；单独一项而不进 `disabled`，因为用户词库也可能叫 base）。四个壳在装配与热重载两处各调一次。
- `UserDirs`：三个桌面平台共用的用户目录布局（`learning/`、`records/`、`custom/`，本机根下 `clipboard/`、`downloads/`、`cache/`；Windows 本机根是 `%LOCALAPPDATA%\Qingjian`）。`prepare` 建目录并迁移旧版本平铺的文件，输入法与设置程序启动时各调一次；安卓不用它。
- `extra_dictionaries`、`code_tables`、`aux_schemes`：列出与加载随包 / 导入 / 下载的词库、码表与辅码方案，`snapshot` 只 stat 不解析，给壳轮询。
  桌面、Android 与 iOS 共用 `qingjian_dictionary::select_extra_dictionaries`：`downloads/` 与随包同名词库按版本去重（旧版或未启用领域跳过），`custom/` 一律加载并统一覆盖同名随包或下载副本，且 `general` 不管在哪都标成补充词库。
  辅码只装一套：`AuxCodeConfig::pick` 选（`[aux_code] scheme`），设置程序下拉框用同一个 `pick`，显示的就是输入法实际用的那套；随包码表（`codes/` 下的笔画与首部件）只收单字，词靠词码规则现算。首部件只在用户选了时才用（`pick` 的缺省与找不到时的回退都跳过它），免得顶掉没选过方案的人在用的笔画或导入码表。
- `pipe`（只在 Windows 编）：命名管道的名字、安全描述符与身份校验（#699），Server 与 DLL 共用。管道名带用户 SID 与登录会话号；`client_is_same_user` 要在收到第一帧之后调（先读过数据才能模拟客户端）。
- `placement`：候选窗与符号面板贴光标行、键位提示贴候选窗、右键菜单贴鼠标各放在哪，macOS 与 Windows 共用；坐标 y 向下，macOS 在 `candidates/screen_rect.rs` 换算。与光标行的间隙由壳给（macOS 4 点，Windows 2 像素再让开主题投影）。macOS 按会话的拼音状态记住候选窗是否在上方，组句中上方仍放得下就留在上方，行内拼音暂时没有候选时也保留，组句结束、形码空码续输重起或失焦时清除。
- `monitor`（只在 Windows 编）：显示器工作区与缩放查询、按光标所在显示器摆窗口，Server 与 DLL 共用。
- `protocol`：Windows Server ↔ DLL 的 IPC 类型（`PROTOCOL_VERSION`）。加 `#[serde(default)]` 的字段新老互通、不 bump 协议版本；新增枚举变体必须 bump。

## crates/qingjian-render

设计与验收见 `docs/design/rendering.md`，主题格式见 `docs/design/theme.md`「格式（schema 1）」。

- 竖排倒序时，含候选列表的纵向 flex 容器用 `ColumnReverse`，流内子节点上下外边距互换，翻页在顶、拼音在底。普通候选按原下标展开，由容器倒排；表格仍按倒序行号定位。
- 分工：画位图的部分（场景树、动画、文字、字体、阴影、局部重画 `Stage`、`SvgImage`）在 `crates/bamboo-slip`；这里留帧数据、主题格式、`renderer/build/` 建树、点击区域、状态条、符号面板与图标（`icon/`）。改了引擎回来跑本 crate 的快照测试。
- 快照测试 `tests/snapshots.rs`：样例帧（`tests/scenes/`，与 `examples/preview.rs` 共用）逐像素比 `tests/snapshots/<os>/`，字体环境对不上时跳过。改了渲染跑 `QINGJIAN_UPDATE_SNAPSHOTS=1 cargo test -p qingjian-render --test snapshots` 重出基准，看过变了的 PNG 再提交，差异图在 `target/tmp/render-snapshots/`。
- 内置主题编进 crate（`BUILTINS`，图片第一次画到才解码）；没写 `extends` 的主题都以青简绿为底。**新增内置主题前先查主题仓库 qingjian-themes 有没有同名 id，加了之后同步它 `tools/check.py` 的 `RESERVED_IDS`**，否则同名的用户主题会被拒绝加载。
  用户主题在 `<数据目录>/themes/<id>/`，`ThemeLibrary` 按目录戳热加载；显示面分文件（`candidates.json`、`status.json` 等）读时合进 `theme.json`，结构错按键路径报回所在文件。
- Linux Fcitx5 自绘候选窗经 `apps/linux/render-ffi` 的窄 C ABI 调用 `qingjian-render`；插件每帧传 JSON、显示尺寸与深浅色，FFI 刷新用户主题目录、按主题字族调用 `fc-match`、重建命中与曝光结果。X11/XWayland 由 XCB 贴位图，GNOME Shell 50 Wayland 由 `apps/linux/gnome/extension` 提供 D-Bus 承载；失去后端资格时回到 Fcitx5 面板。主题显示参数由 Linux Server 帧附带，协议旧字段保持兼容。
- 贴着输入行摆时按 `Rendered::visible_overhang` 避让投影：只算看得见的那几行，按位图留边算会隔出一行空白（#757）。`Rendered::hits` 是点击区域，壳只在这些区域收鼠标、其余穿透。
- 拼音行另出 `Rendered.preedit`（各字之间那道缝的 x），壳点拼音行时按最近的缝调 Core 的 `move_cursor_to_marked` 挪光标（Android；九宫格挪光标的读法保留见 core `nine_key`）。
- 候选文字显示截断在 `renderer/build/clip.rs`（换行画成 `↵`、超宽加「…」），只改画出来的，壳按序号上屏不受影响。次选差异字 `Row::diff` 只在主题写了 `diff` 颜色时分色；Windows 的 GDI 退路不画。
- 横排矩阵：视口在 Core `candidate::layout::Grid`，方向键走法在 `candidate::arrows::route`（两个壳只记焦点、执行它给的动作）；`[general] horizontal_grid`、`grid_page_keys`（#805）与 `grid_page_keys_by_row`（#846）缺省关。
- 字体（坑最多的一块）：
  - fontdb 按平台清单只加载几个字体文件、不扫系统；文件要过轮廓检查（`glyf` / `CFF ` / `CFF2`）。macOS 26+ 的苹方是私有 `hvgl` 轮廓，swash 读不出，跳过、简体回退到 Songti.ttc。
  - 清单之外的字靠按需回退（`text/fallback.rs`）：整形出 `glyph_id == 0` 时问一次系统回退链（macOS `CTFontCreateForString`，含用户自装字体；Windows `IDWriteFontFallback::MapCharacters` 只认系统按文字预设的名单，它给的字体画不出时再在系统字体集合里找第一个有这个字的，用户自装的补充字库靠这一步），能画的字体文件装进 fontdb 重新整形；每个字只问一次（正负都缓存），换 locale 或装新字体时清掉。macOS 上回退到 `hvgl` 字体（扩展 G 生僻字在 PingFangUI.ttc 里）时这个字交给 CoreText 测宽、画位图贴在基线上。
  - cosmic-text 只在认得出汉字时按 locale 回退，整段只有全角标点会落到港版 / 日版、标点画到字格正中；所以中日韩各地区字体都加载，`fonts/cjk_region.rs` 按帧里的 `locale` 每组只留一版（壳按 `qingjian_platform::glyph_locale` 填）。回退按库顺序挑面，顺序每次一样。
  - 弯引号 `“”‘’` 中西文共用码位，西文界面字体可能画成斜的两撇（像 `〝〞`）。整段有中日文字、或没有字母数字时用汉字字体，纯西文与 `don’t` 的撇号照旧（`text/quotes.rs`，iOS 的 CoreText 后端共用这套判断）；正文字体自己有汉字时跟正文字体。
  - Windows 补 `simsunb.ttf` / `SimsunExtG.ttf` 给扩展区生僻字、`seguisym.ttf` 给 ➤ 这类符号。
  - cosmic-text 打了 `opsz` 光学字号补丁（qingjian-team/cosmic-text 分支 `qingjian-opsz`，workspace `[patch.crates-io]` 钉 rev）。设置里选了字体（#957）时主要几条字族链换成它。
  - 缺的字重按 50 一档补（`fonts/weight_aliases.rs`），配置里的字重也取最近的 50 的倍数：cosmic-text 只认字重完全相等的面，别的数会让汉字换字族。补的时候，整个字族的面标成同一档的按 PostScript 名认粗细：macOS 的楷体、圆体、手札体几张面都标 400。
  - CoreText 后端遇到带 `wght` 轴的字体（苹方、系统字体）直接写轴坐标，中间字重才连续；别的字体用字重 trait，由系统挑最近的面。
- 主题图片：`.svg` 走 resvg（关掉文本、位图与外部文件读取）；位图 PNG / JPEG / WebP，读完文件头先挡 4096 边长。
- 主题预览图（`preview/`）：`write_previews` 把五个显示面画成 2 倍图，文件名是主题仓库 `check.py` 与官网认图的约定。两个壳的 `--theme-preview <主题目录>` 是入口（Windows release 是 GUI 子系统，从 cmd 跑时先 `AttachConsole`），主题仓库 `tools/preview.py` 调它，30 秒超时按版本太旧提示。
- `examples/preview.rs`：出 PNG 与真机截图并排比、`--measure` 与 AppKit 对宽度、`--theme <目录>` 画用户主题。
- 竖排候选的过渡只在内容高度和倒排方向相同的帧之间配对，避免缩窗后高亮从新窗口外滑入。
- 动画的开销（引擎在 bamboo-slip `stage/partial/`）：有循环动画时每次出帧就把不动的内容按画序切段，之后的动画帧与高亮过渡只在动的节点占过的区域里叠段重画。
  - 段只留画到的那块，空段不留。
  - 过渡中的节点也当「动的节点」。
  - 全透明的动画层（只在另一种外观下才有画面）不算变化。
  - 重叠的变化区先合并。
  - 只平移整像素加不透明度的层自己逐像素混合，不走 tiny-skia 的双线性管线。
  - 每帧重建场景树时，图片填充框按「同一份图、同样参数、同一位置大小」从上一棵树接过来（`ImageMemo`），只留最近两次出帧用到的。
  - 图片按轴对齐缩放铺进框时走自己的整数双线性（`canvas/scaled.rs`），每列、每行的采样只算一次。
  - 整块图层叠加与缩放填充按行切条并行（`canvas/bands.rs`）：每条至少 2^18 像素，最多 4 个线程（含调用方），用画布自己的小线程池，不占 rayon 全局池（模型推理在用）。各行互不相干，结果与单线程逐字节相同。
  - 拉伸的 SVG 按盒子边长往上取档栅格（每个二倍区间 16 档），每张 SVG 缓存 8 个尺寸。缓存里没有这一档时，先拿最接近的一张拉伸顶着，准确的交给后台线程（`svg_image/rasterizer.rs`）；画好后舞台在下一次 `tick` 丢掉含临时图的缓存、整张重画。顶着的帧 `next_frame` 至少是一帧，使用方照常来要，壳不用改。
  - 顶着画的图片框不进 `ImageMemo`。后台画好后连着重画两轮还在顶着（同一张 SVG 一帧里要的尺寸比缓存多），就当场画准。一次性出图（`Stage::rasterize`）、九宫格与单色图标都当场画；逐像素比对的测试用 `set_background_raster(false)` 关掉。

  开销只跟动的那几块的面积有关，所以主题里铺满整窗的动画层仍是最贵的，能缩小范围就缩小。
- `examples/anim_bench.rs`：按主题量空闲每帧、打字每键、移高亮每步、翻页每次与单帧峰值（横排、竖排、展开矩阵）。改了画法或动画前后各跑一次比数。

## crates/bamboo-slip-i18n

- 每个有界面文字的 crate 各有 `locales/<语言>.toml`，在 `i18n.rs` 里用 `catalog!` 编译时嵌入，代码写 `tr("节.键")` / `tr_args`。简体中文是源语言、英文要全，其余语言缺的键退到英文再退到中文；各 crate 有测试核对废键、占位参数与英文不缺键。
- 改文案或审译文用 `tools/i18n/review.py` 出多语言对照网页（缺省列工作区改过的键，`--all` 列全部）。繁体中文用台湾用语（視窗、檔案、設定；寫「台」不寫「臺」），示例里打出来的简体字照原样留。
- 界面语言是进程级的：`[general] ui_language` 没写时是简体中文（不少中文用户系统首选语言是英文，跟随系统会让他们一升级就看到英文），写 `system` 才跟随系统。
  比对中文文案的测试先 `pin_locale("zh-Hans")`，免得并行测试里读配置改了它。大数写法跟语言走（`numbers.myriad`）。

## crates/qingjian-download

- 词库清单顶层的 `contribute_url` 是官网的词条投稿页，由词库仓库的 `tools/index.py` 写；只认 `https://qingjian.app/` 下的地址，写坏了只是不显示入口，不影响列词库。
- 词库、模型、主题三个仓库同一套，桌面设置程序与 Android 共用（主题只有桌面用）。`RemoteIndex` 同时取 Gitee 与 GitHub 的 `index.json`，先回来且读得懂的用；`Downloads` 一次一个，按 `manifest.json` 分块核对 SHA-256，中途失败不动原来装着的。
- 主题包（`Install::File`）只核对后原样放到 `downloads/themes/`，解包、校验与安装由设置程序走手动导入那一段（`settings/themes`），装完删包；主题清单、封面与截图读主题仓库的 `index` 分支（发版任务每次整个换掉），不在 main；标签的译名也在清单里，来自那边的 `tags.json`。
- `DownloadError` 不带文案，各端自己翻。连接类错误分类时丢了底层原因，`describe` 前先记一条 debug 日志（TLS 握手失败、连接被重置都显示成「连不上」）。
- TLS 同云联想：桌面 `native-tls`（加系统代理），Android 只开 `rustls`。设 `QINGJIAN_DOWNLOAD_MIRROR` 只从这个地址下，本机起静态服务测下载用。
- 青简自己的安装包走 `package/`（`PackageDownload`）：一整个文件、不分块，几个地址同时连、断了用 `Range` 换地址接着下，边下边算校验值。大小与校验值由调用方给，来自签过名的更新索引；流程见 `docs/design/update.md`。

## crates/qingjian-update

- 设计见 `docs/design/update.md`。`index/` 是索引的下载（20 秒超时、2 MB 上限）与验签（`PUBLIC_KEYS`，`verify_strict`），`checker/` 是调度与落盘状态 `update.json`；`Version` 自己实现语义化版本比较，不引 semver。
  HTTP 客户端用 `qingjian-download::client_builder`（桌面系统 TLS，安卓 ring 加内置根证书）；渠道与开关是本 crate 自己的 `Channel` / `CheckConfig`，`platform` 特性提供与桌面配置的互转。安卓只在宿主 App 进前台时查，键盘服务不调。
- 更新日志各平台共用一份，界面只放得下前几条：都经 `Available::notes_for` 排成本平台在前、不分平台其次、别的平台最后，再用 `plain_note` 去掉 Markdown 记号。
- `examples/check.rs` 手动走一遍；发版侧的签名工具是 `tools/release-sign`。

## apps/cli

Core 的验证工具，`cargo run -p qingjian-cli -- kaifa`；全部参数见 `--help`（文档在 `args.rs`）。排序、整句、纠错的改动先跑它再合。

- 评测三件套：`--replay <input-log.jsonl>`（按日志回放，只在内存里学习，`--user-dict` 带上现有学习数据；同时统计上屏后联想的命中）、`--eval-text <文本>`（整句冷启动还原，`--eval-save` 冻结成 `句子\t拼音\t上文` 保证比的是同一份句子）、神经模型那几个见 qingjian-neural 一节。
  性能测试用 release 构建跑 `--typing`（目标每键 10 ms 以内）。
- 回放按日志每条的 `scheme` 字段切方案（`replay/scheme.rs`），只在方案串变化时才换码表（换一次要克隆 8.9 万条）。日志里是形码但没给 `--code` 时那部分只计数：拿拼音读法喂形码的键会算出像真的、实则无意义的命中率。
- 接模型：`--ngram` 换三元模型；`--zhiyi-onnx <目录> --onnx-runtime <dll>` 与 Windows Server 同一条路，评测、回放、查询都等后台分回来再取结果（`rescoring::settled`，最多三轮）。
- `--png <目录>` 把每段输入的第一页候选画成 PNG（官网演示图、主题截图），另写 `frames.json` 给官网画动画。拼音行照 macOS 壳 `imk/controller/display.rs`、候选行照 Windows Server `ui/candidates/row.rs` 换算（`shot/row.rs`），**壳里这两处改了要跟着改**。
- `--tune 名=值` 扫常数网格（名字见 `tuning.rs`，壳只用缺省值）。
- `--check-char-coverage`：逐个音节查已加载词库里的单字是否都在候选里，缺字或重复就报错退出；改候选上限、去重或词库后跑一遍。
- 用户数据工具：`--mine-log`（从输入日志挖词库缺词，`--mine-apply` 把全拼行并进用户词）、`--check-user-words`（按读音核对用户词，`--purge-user-words` 删）。
  `Learner::flush` 的契约是失败只记日志、不返回错误，所以删完要读回 `user-words.tsv` 核实，不凭 `flush` 没吭声就报「已落盘」。

## apps/macos

IMK 输入法，源码按 `app / host / imk / candidates / menubar / preferences` 分目录；打包、签名、公证的步骤见 skill `qingjian-macos-test`。

候选窗每帧读取系统的「减少透明度」与「增强对比度」。启用任一项时，`candidates/backdrop.rs` 用系统背景色的 `NSBox` 替换材质视图并移除玻璃外观探针，增强对比度时使用系统文字色描边。
下图为 macOS 27 实机候选窗，左列为原有显示，右列为调整后。从上至下依次为常规、减少透明度、增强对比度。

![同一蓝色背景上的候选窗轮廓与底色对比](macos-glass-comparison.png)

**在 Linux 上也能对它做类型检查**（不链接，但编译错误与 clippy 都查得到）。`qingjian-macos` 在非 Apple 平台上是硬 `compile_error!`、提交钩子也排除它，唯一的拦路虎是 `onig_sys`（candle → tokenizers 带进来的 C 库）要编 C，给它一个假的 pkg-config 条目：

```bash
rustup target add aarch64-apple-darwin
# 在仓库根目录跑。与 .githooks/pre-commit 用同一个目录，钩子跑过一次就已经生成好了
onig="$PWD/target/darwin-check/onig"
mkdir -p "$onig/include" && : > "$onig/include/oniguruma.h"
printf 'prefix=%s\nincludedir=${prefix}/include\nName: oniguruma\nDescription: only for cargo check, never linked\nVersion: 6.9.9\nLibs: -lonig\nCflags: -I${includedir}\n' \
  "$onig" > "$onig/oniguruma.pc"
PKG_CONFIG_PATH="$onig" PKG_CONFIG_ALLOW_CROSS=1 RUSTONIG_SYSTEM_LIBONIG=1 \
  cargo clippy --target aarch64-apple-darwin -p qingjian-macos --all-targets -- -D warnings
```

与 CI 的 macOS job 同一道门；跑测试、打包、装机仍得在 Mac 上。

- 打包：`scripts/bundle.sh --install` 装到 `~/Library/Input Methods/`（开发用），`--pkg` 出分发包（postinstall 跑 `--register`）；签名身份、公证 profile、`QINGJIAN_SKIP_DATA_FETCH`、`QINGJIAN_TARGET` 等环境变量见脚本开头。有 Developer ID 时由内而外先签嵌套的设置与剪贴板 app 再签外层。
- 装完菜单里没有青简（macOS 27）：`--register` 与系统设置里的添加都只启用了输入模式 `app.qingjian.inputmethod.Hans`，父项没启用，注销重登后才正常。所以 postinstall、安装器结尾页与用户文档都把「注销重登」放第一步。
  同一个 bundle id 留两份登记也会添乱：bundle.sh 用完就删掉 `target/` 里的副本、再按路径从 LaunchServices 注销（`forget_bundle`；顺序不能反，登记是异步的）。
- 配置：菜单与设置程序都只写 `config.toml`，`Host::apply_config` 一条通路热加载（激活期间每秒看一次 mtime）。输入法进程由 launchd 拉起、看不到 shell 环境变量，密钥写进配置同目录的 `.env` 或 `config.toml` 的 `api_key`。
- 组句编辑键（`imk/controller/edit.rs`）以 `Engine::composition` 非空为准，英文组词和非拼音方案也能用。向左删除沿用 ⌥⌫ 的 `delete_syllable_backward`，整段取消直接调用 `clear`。删空后按物理键拦截 IMK 收到的同一次长按的连发。部分终端会在组句结束后自行处理快捷键，长按 ⌃W 仍可能删除命令行文字。
- 单击 Shift 切中英要在 `recognizedEvents:` 里声明 `NSKeyDownMask | NSFlagsChangedMask`：缺省只回 keyDown，Shift 的按下 / 抬起收不到。macOS 的 `switch_mode` 只认 `shift`，缺省用 Caps Lock 切。
  组句中切到英文会把拼音原样上屏（`commit_raw_after_switch`）；`remember_mode_per_app` 按小写 bundle identifier 在本次运行期间记中英状态。
- 翻页键选 `-=` 时没有上一页 / 下一页就落回原语义（`display.rs::page_key`），Windows / Linux 还没同步。`[general] vertical_reverse_above`（#293）倒排时，`↑` / `↓` 与 Emacs 候选键 `Ctrl+P` / `Ctrl+N` 共用 `vertical_arrow_step`，按视觉方向移动高亮。
- macOS 切换提示（`host/mode/osd.rs`）：`[general] mode_hint_at_caret` 默认关。开启时中 / 英 / 越切换在上屏后、Host 借用外向当前 IMK 会话取光标，复用候选窗的屏幕定位与主题高亮配色（`KeyboardColors::of` 的 `pressed` / `on_pressed`）。光标无效时回到右上角，弹出候选窗或失焦时收起，候选窗已显示时丢弃迟到的提示。纯大小写切换仍用原提示。
- 隐藏行内拼音（`preedit = "window"`）：平时给应用放零宽空格占位（`HIDDEN_MARKED_TEXT`，#816 规避微信 4.x 重复处理按键）；Telegram（`ru.keepcoder.Telegram` / `com.tdesktop.Telegram` / `org.telegram.desktop`）与苹果邮件（`com.apple.mail`）在空框收到占位 marked text 会立刻触发 `commitComposition:`（#1352），由 `Host::uses_hidden_marked_text` 跳过零宽占位，既不打断组句又保持只在候选窗口显示。
- 候选窗层级（`candidates/window.rs`）：经 `IMKTextInput.windowLevel`（`i32` / `CGWindowLevel`）读取当前客户端窗口层级；报的低于 101 时再用 `CGWindowListCopyWindowInfo` 查这个应用在屏幕上的窗口最高在第几层，取较高的（`host/presenting/window_level.rs`；PixPin 的截图窗口在 102 层却报 19，查询只在激活与候选窗弹出前做）。按 `max(101, 层级 + 10)` 动态抬升并封顶至 `kCGMaximumWindowLevel - 1`，双拼键位提示与中英模式 OSD 同步到同层级、右键菜单高 1 层；换 Space 重建面板时沿用当前层级，离开高层级浮窗或 `deactivateServer:` 时回落到 `POPUP_MENU_LEVEL`（101）（#550 / #1141）。
- 系统文本替换（`host/config/text_replacements.rs`，`[general] system_text_replacements` 缺省开）：激活时从 `NSUserDefaults` 重读、经 Core `merge_replacements` 并进自定义短语；内容可能含证件号、地址，日志只记条数。
- 本地整句模型：安装包不带模型，由设置程序下载到 `downloads/models/`；`host/model/` 后台加载并预热（首次 Metal 编译）后接上，每键先读应用光标前 64 字给 Engine 当前文，`RescoreMonitor` 按 `RESCORE_DEBOUNCE`（30 ms）防抖请求，后台算完经 `set_rescoring_wake` 主线程即时唤醒并在需要时直发次轮，轮询定时器只作兜底。
- 辅码码表随包在 `Resources/codes/`（bundle.sh 从 `data/generated/codes/` 拷，连同署名），按键规则与 Windows Server 一致。
- 日志在 `~/Library/Logs/Qingjian/`（按天留 7 天），数据与配置在 `~/Library/Application Support/Qingjian/`。端到端验证用 `osascript` 往 TextEdit 发按键再读回（终端要辅助功能权限，输入法得在中文模式）。

## apps/windows

一个产品两个 package：`server`（IPC 分派 + Engine + 命名管道 + 自绘候选窗与状态条）与 `tsf`（文本服务 DLL，lib 名固定 `qingjian_tsf`），另有旧版 WinUI 设置 `settings`（兜底）与 `installer`（Inno）。
不合成一个 crate，因为 DLL 不能带 Engine 的依赖树，见 `apps/windows/README.md`；协议设计见 `docs/design/architecture.md`「Windows：TSF」。

**Server 与 DLL 怎么分工**

- DLL 跑在每个应用进程里，拿不到 Server 那份配置，`%APPDATA%\Qingjian` 对 AppContainer 里的商店应用也读不到（不该为它加 ACE）。所以按键到达前就要知道的设置（切换键、内置英文模式、保留键、拼音位置等）由 **Server 读配置、经 `InputSettings` 下发**：`OpenSession` 回包带一次，之后每拍 `SyncMode` 跟着走，改完约 320 ms 生效。
- `SessionOpened` 只回给协议版本对得上的 DLL：老 DLL 的 `open` 只写不读，多回一条会被当成下一次 `Poll` 的应答，连接就废了。
- 会话号：TSF 的 client id 各进程都是同样那几个值，DLL 用线程 id（`com::session_id`）报，Server 的管道层按连接换成自己分配的全局号（`ipc/sessions.rs`）。
- 中英模式缺省全局共享，`remember_mode_per_app` 时按 exe 名（不分大小写）在 Server 内存里记；`InputSettings.restore_mode` 让重连的 DLL 先取 Server 状态。四条切换入口都汇到 `service/mode.rs::switch_mode`。转换模式 compartment 每个线程一份，系统与别的程序都会写它，所以只写不跟：前台没在组句时每 320 ms 核对，不一致就写回。
- 系统的 Ctrl + Space（输入法 / 非输入法切换）由设置页单独列项，经 `ImmGetHotKey` / `ImmSetHotKey` 读写，会影响其他简体中文输入法；它翻的「输入法开 / 关」compartment 关 = 英文、开 = 中文，我们切模式时写成一致。
- 连不上 Server 时 DLL 自己拉起它（`service/launch.rs`）：`uiAccess=true` 的 exe 用 `CreateProcess` 报 740，所以用 `ShellExecuteW`；进程内冷却 + 跨进程互斥体防止砸出一串。
  Server 一开始就占 `Local\QingjianServer`，占不到直接退出：管道要等装配完才建，只靠管道判重时第二个实例会把词库与模型整套加载一遍才退出。

**TSF 的坑**

- 符号面板键（`[shortcut] symbol_panel`，Windows 缺省 `Ctrl+Shift+Z`，空串禁用）由 Server 经 `InputSettings` 下发。仅空闲时登记为 TSF 保留键，组句、面板打开或翻译评审时撤销；普通按键入口也匹配同一有效键。按当前会话走普通面板入口，与直达翻译组的 `translate_panel` 分开。若手改配置与有效的换位提示采用键重复，面板键让路，不看提示总开关。详细日志可区分配置、登记与撤销、普通按键与保留键、返回帧，不记录输入正文。
- 保留键：首次获焦可能早于 `Activate` 设好 `thread_mgr`，保留键同步必须放在设置值去重之前，管理器就绪后才能补登记；改键或关闭时撤掉旧登记。句号用 `VK_OEM_PERIOD`，不能用字符的 ASCII 值（那是 Delete）。
- 组句中才登记、退出组句立即撤掉的保留键（`Ctrl + 字母` 类）见 core 一节的「其余入口」：常驻登记会抢走应用自己的快捷键。
- 显示属性枚举的 COM 输出槽可能未初始化，必须 `ptr::write` 写入，不能用 Rust 赋值（会释放一个野指针）；有原生 vtable 单测。
- 往文档里写字一律走 `composition/text.rs`，不直接调 `SetText` / `InsertTextAtSelection`：空的 `&[u16]` 指针是 `0x2`，不看长度就读首字的宿主会崩（#367、#998、#1409）。
- 每个 `#[implement]` 的 COM 类都放一个 `ModuleLock` 字段，对象还活着 DLL 就不会被卸载；调 `candidate_list().show()` 前先放开 `engine` 的借用，宿主可能在回调里重入。
- 数字 / OEM 标点 / 空格按当前布局用 `ToUnicodeEx` 解析（flag bit 2 免得改键盘状态）。没在组句的数字与半角标点在 `OnTestKeyDown` 先问 Server：放行就不吃，免得 `InsertTextAtSelection` 在数字密码框里倒序、在 Tk 里被当成功能键（它拿上屏字符的编码当虚拟键码，`.` 等于 Delete）。
- 光标矩形统一报物理像素：`GetTextExt` 不可用时用 `GetGUIThreadInfo` 兜底，逻辑坐标经 `LogicalToPhysicalPointForPerMonitorDPI` 换算，否则非 PerMonitorV2 宿主在缩放屏上候选窗漂移（#167）。
- 量到的矩形先看形状再用（`anchor::has_layout`：高为正、宽高不全小于 2 像素）：AutoCAD 对折叠 / 空范围返回屏幕角的高 0 矩形，中心点在屏内、宽度为 1，空矩形与屏幕外两道判据都拦不住，补行高后会变成 1 像素宽的竖条，更分不出真假（#167）。
- 组句文字写进文档之前先量一次插入点作段首种子：Firefox 在组句刚建立的那一拍对 `GetTextExt` 返回 `TS_E_NOLAYOUT`，此时插入点还没进改动区，能量到（#167）。
- 报位置时量不到可信矩形：本拍不报（Server 没有矩形就不画窗），由轮询定时器每拍开只读会话补量，每键最多 6 拍（约 480 ms），用尽才报鼠标位置。首键因此晚约 80 ms 出现，换来不先闪在鼠标处再跳回光标（#167）。
- 任务栏「中 / 英」图标右键菜单：DLL 转发 `ShowMenu` 并让出前台权，Server 在独立线程的助手窗口上弹；在宿主（`explorer.exe` / `InputHost.dll`）UI 线程跑 Win32 模态菜单会让 explorer 崩溃（#1232 / #1219 / #1261）。

**候选窗**

- Server 自绘候选窗每次更新后 `SetWindowPos(HWND_TOPMOST)` 重新升到置顶首位（保留 `SWP_NOACTIVATE`）：Windows 搜索页之后弹出的置顶窗口会盖住较早创建的候选窗。
- 系统界面宿主（开始菜单、任务栏搜索等沉浸式 Shell）按 TSF 活动视图窗口的进程名白名单判定。名单要同时保留 Windows 11 的 `searchhost.exe` 与 Windows 10 任务栏搜索的 `searchapp.exe`，否则旧系统退回 Server 候选窗会被搜索面板盖住。命中后 Server 的窗口压不上去，改由 DLL 在宿主进程内自己用轻量 GDI 画（`tsf/src/com/candidates/`），owner 是宿主窗口。
  不用 `qingjian-render`：DLL 被加载进每个应用进程，多链一个渲染库体积翻倍，进程里也读不到用户主题目录。Server 负责读主题，把语义变量解析成 `CandidateSkin`（浅深两套配色、高亮行字色、圆角、系统装了的字族）随 `InputSettings.candidate_skin` 下发，DLL 按它建 GDI 主题；旧 Server 不带时退回内置配色。背景图、阴影、动画、符号面板、右键菜单、键位提示仍只在 Server 的青简渲染器里，在这类界面里不生效或可能被压住。
- 自己画候选的应用（全屏游戏，UI-less）：DLL 经 `ITfCandidateListUIElement` 把当前页交给应用；应用回 `bShow = FALSE` 时不报光标位置，Server 没有 `last_rect` 就不画（不能改发 `HideCandidates`，它会顺带取消云联想）。
  端到端验证：`cargo run -p qingjian-windows-tsf --example host -- tsf+uiless "nihao "`。
- 拼音位置 `[general] preedit`：Server 随 `Frame.preedit_mode` 下发，DLL 按 `inline()` 决定放不放行内拼音，Server 按 `in_window()` 决定候选窗顶部画不画拼音行。

**其余**

- 云联想：自动入口走防抖，`[shortcut] predict`（缺省 Ctrl+Alt+J）由 TSF 保留键转发到显式入口，都受云联想总开关约束；手动结果用前置布局，自动结果用末尾布局。
- 用量：CloudPredictor、CloudGlossFiller 与设置页测试连接共用一个 `records/api-usage.json`。
- 本地整句模型：停键防抖 30 ms，后台结果到了直接叫醒工人循环（`Work::Wake`），不等轮询（`dispatch/rescore/`）。
- `[general] numpad_digit`：`select`（缺省）小键盘数字选候选，`direct` 送进缓冲区原样上屏。
- 输入方案在启动与热加载各装配一次（`dispatch/schemes.rs`）；选了形码却找不到方案时警告并按拼音跑（配置说五笔、引擎还在拼音是静默错位，宁可吵）。辅码按键分流在 `dispatch/key/input.rs`，规则与 macOS 一致。
- 词库：Server 每次轮询比对用户 `dicts` 的快照，配置没变也重载增删改；配置解析失败时词库沿用上次有效的开关（#36）。
  导入只有词没拼音的词表走 `import::import_word_list`：读音按「随包基础词库 + 领域词库」取（词表写明的 → 整词 → 最长匹配切分 → 单字取最常见读音），一个词只写一条读音组合，字不认识的词进 `Report::unknown` 不静默丢；CLI 是 `--import-words` / `--import-to`。
- Server 受控退出走 `ExitCode` 返回，好刷掉 tracing 队列；原生异常与强制终止仍可能没有记录。
- 简繁快捷键 `[shortcut] toggle_traditional`（缺省关）：在简体与上次用的繁体（`[general] last_traditional`）之间切，不上屏也不清空组句；与选区翻译冲突时禁用。

## assets

- `assets/sample/`：手写样例词库与释义表，不是产品数据。
- 随包形码方案（五笔）：词库仓库 `official/schemes/wubi86/` 发的 `wubi86.qj`（码表由 `dict-convert wubi` 生成，来源与许可见那边的 README，Apache-2.0），
  dicts-fetch 按 dicts.lock 取到 `data/generated/schemes/`；`bundle.sh` 按锁文件拷到 `Resources/schemes/`，Windows 安装器拷到 `{app}\data\generated\schemes\`
  （与两边的找法对齐：macOS `paths::bundled_schemes_dir`、Windows `dispatch::schemes::find_bundled_schemes`）。
- `assets/emoji/emoji-zh.tsv` / `emoji-en.tsv`：Unicode CLDR 中文 / 英文 annotations 转出的 emoji 表（Unicode License v3，可发布；中文词与英文词各配 emoji，两张表加载时合成一张），
  `cargo run --release -p qingjian-dict-convert -- --out-dir assets/emoji emoji --language zh data/cldr/annotations-zh.json data/cldr/annotationsDerived-zh.json`（en 同理）。
- `crates/qingjian-core/data/panel/{catalog,keywords}.tsv`：符号面板的分类与搜索关键词，`uv run tools/corpus/symbol_panel.py`（参数见脚本头）由维护者整理的符号库、
  Unicode emoji-test.txt（只收完全限定、不带肤色、Emoji 15.1 以内）与 CLDR 中文 annotations（名字与关键词）生成。
- `crates/qingjian-core/data/{emoji,kaomoji,symbols,words}.tsv`：编进 Core 的小表（口语 emoji 叫法、颜文字、符号，以及词库没有的那些词的读音），来源见同目录 README。
- 英文词表词频：`uv run tools/corpus/english_frequency.py data/generated/english.tsv -o data/generated/english-frequency.tsv`，再 `... english <词表> --frequency <那个文件>`。

## tools/gloss-gen

用 LLM 批量生成释义表：`cargo run --release -p qingjian-gloss-gen -- generate`（密钥读 `QINGJIAN_API_KEY`，结果 JSONL 在 `data/generated/`，不进 git、可续跑，`--limit 80` 试跑）
再 `... export`（写 `glossary-{en,ja,vi}.tsv`，产品数据在 `../qingjian-dicts/official/glossary/`，见那里的 README；格式 `词\t词性. 译词[|假名]`）。只补越南语时 `generate --languages vi --out data/generated/gloss-vi-llm.jsonl`，再对这个 JSONL `export`。CLI 与 bundle.sh 用的是这些文件；打包时 `dict-convert pack glossary --language vi` 会写 `glossary-vi.qj`。

## tools/dict-convert

产品数据的生成工具，输出到 `data/generated/`（gitignore）；各子命令的参数见 `--help`，取数规则与常数在源码注释里。随包词库、码表大多已改由词库仓库 qingjian-dicts 发版、`dicts-fetch.py` 取，这里的命令是那边打包时调的。

- `lexicon`：从 `../qingjian-dicts/official/upstream/` 建基础词库 `dict.tsv` 与领域词库 `dicts/<领域>.qj`，流程见 `../qingjian-dicts/official/lexicon/zh/base/BUILD.md`。
  各项输入缺省全并、缺文件报错，不要的用 `--no-*` 排除：手列时漏过一份，那批词就从 `dict.tsv` 里悄悄没了（C盘 / U盘 打不出来，#807）；`lexicon/tests.rs` 核对那几份额外词都在。
  改了词库的词发数据时要重跑 `bigram --phrases`，否则新词只拿兜底分、会被同音的模型词压过。
- 通用大词库（`lexicon/general.rs`）：规则与词库仓库的 `tools/general.py` 是同一套，**改一边要同步另一边**。它的词不进 `bigram` 分词词表（一元最大概率切分会把片段整块切走），所以并不并都不用重跑语言模型；领域词不挪进基础词库（会让人名进第一档）。
- `english`：转词库仓库的英文词表，同编码优先全小写，专名写法靠 `07_display_forms.tsv` 补。`tones`：生成 Core 的 `data/tones.tsv`（进 git）。`chaizi`：生成拆字表（開放詞典網，CC BY 3.0），数据在词库仓库 `official/chars/chaizi`，拆字查询的对齐规则在 Core 的 `chaizi` 模块。
- `wubi`：Rime 形码码表 → `词\t编码\t词频`。码表自带的权重不用（那是码表顺序不是语料词频，用了同一个词在形码和拼音下排得不一样），词频按词面从青简词库回填；解析复用用户导入 Rime 词库的同一个解析器。
- `bigram`（语料统计；`--brand` 的品牌词与中英混杂词词表里没有就报错，跳过的话模型里也跟着没有）、`mine`（挖缺词）、`phrases`（挖短语层，词库已并入过短语时加 `--refresh`）。
- `pack dict|lm|glossary|codes|model|trigram`：打 `.qj` / `.qjm`。`pack codes` 把单字表与词库算成随包码表：笔顺表出 `codes/stroke.qj`（单字前 4 笔 + 末笔，词组按字首笔），一字一个字母的表原样当码（首部件）。在词库仓库 `official/codes/` 下发版，笔顺或拆字表改了对应那本也要升版本重发。
- `stroke`：从 han-ideographs-stroke-order（CC0，按 GF 0023—2020）按字表白名单筛出笔顺表 `chars/stroke-order.tsv`，数据在词库仓库 `official/chars/stroke-order`，问字模式与辅码共用这一份，第三列 `aux` 的只给辅码。来源见 `../qingjian-dicts/official/upstream/stroke/README.md`。
- `ipa`：从 CMUdict 生成英文音标，规则见 `ipa.rs`。

## apps/linux

协议、状态与排错见 [linux-fcitx5.md](linux-fcitx5.md)，双前端见 [linux-dual-frontend.md](linux-dual-frontend.md)，形码见 [linux-wubi.md](linux-wubi.md)，打包见 [linux-packaging.md](linux-packaging.md)。

- `qingjian-linux-server` 装配本地 Engine 与学习、云联想、本地整句模型（支持 `[model] name = "tongbian" | "zhiyi"`、`zhiyi_model` 与 `zhiyi_tier`；通变优先下载目录、其次随包，知意走 `zhiyi` 特性纯 Rust 推理并从下载目录加载、无 ONNX 依赖；热加载按模型目录文件快照检测原地更新，仅改档位不重载权重；共用 `RESCORE_DEBOUNCE` 30 ms 防抖，后台结果经 `set_rescoring_wake` 即时唤醒事件循环并直发次轮，与 Windows / macOS 一致）。
- Fcitx5 / Fcitx4 按键事件上报的 `surrounding.before` 同步写入 `Engine::set_rescoring_context` 供本地模型重排参考，部分上屏且组句未结束时追加保留，清空组句、失焦或进入私密 / 密码输入时清除；应用未提供前文（含 IBus）时自动回退 `context_memory_seconds` 会话历史。
- Linux Fcitx5 候选窗自绘由 `QINGJIAN_RENDER_FFI` 构建开关控制，X11/XWayland 再由 `QINGJIAN_X11_BACKEND` 控制，GNOME Shell 桥由 `QINGJIAN_GNOME_BACKEND` 控制。CMake 插件静态链接 `libqingjian_render_ffi.a`，GNOME 用户扩展 UUID 为 `qingjian@qingjian.local`，当前只声明 Shell 50；AppImage 安装流程复制并启用扩展，源码/tar 安装写入 XDG 数据目录。deb/rpm 安装系统级扩展，用户需启用它。
- 配置热加载（`dispatch/reload`）的目录快照、解析与资源读取都在后台任务里，输入线程只非阻塞领结果，扫描卡住或失败时沿用旧配置：**文件系统的慢操作不能放回按键处理循环**。`preedit`、`input_log` 仍要重启。
  方案变化会静默取消所有上下文的未提交输入，无关设置不取消。
- 线上类型在 `qingjian_platform::protocol::linux`，不在 Server crate 里：前端不能为了用协议类型拖进 Engine 的依赖树（与 Windows DLL 同一条理由）。Fcitx5 插件的协议版本写死在 `qingjian.cpp` 的 OpenSession，要与 `PROTOCOL_VERSION` 同步。
- 插件只转换事件（Shift / Ctrl 本身报成 VK `0x10` / `0x11`），中英切换、候选点击、分页与失焦提交都由 Server 决定；单击切换键在按下时记进 `switch_tap`，中间按了别的键、切换键按下前已有带该修饰键状态的普通键按下（同批事件的异步调度可能让字母事件先到）或失焦都作废；普通键抬起不影响快速打字后的单击切换。切换键本身的抬起保持 Passthrough（不 Consumed），否则 GNOME Wayland 的 text-input 客户端收不到修饰键抬起、Shift / Ctrl 会一直按着（Mutter 只对通过输入法过滤的事件更新客户端修饰键状态）。按需联想的组合键按字符匹配（`.` 的键码与 Delete 冲突）；以词定字（`[shortcut] pick_char`，叠 Shift 取末字，缺省关）避开翻页键与已占用快捷键，按字母 / 数字键码 / 句号分开比对以兼容 Fcitx5 / IBus / Fcitx4 的 Shift 键符映射，配置热加载即时生效。
- 没声明 `KeyEventOrderFix` 的 D-Bus 客户端走同步的 `key/native`：GTK4 输入模块的 `ForwardKey` 回调不处理事件，不能先接受再回送。整次等待 200 ms，排队与重入不续期，超时清队列重新握手；未消费的原事件交还框架，不用文字提交模拟按键。
  真实 GTK3 / GTK4 回归：`QINGJIAN_WUBI_KEYS_TEST=1 QINGJIAN_GTK_VERSION=4.0 apps/linux/tests/wubi/session.sh fcitx5`。
- 共用的 `ipc/connection.cpp` 记日志时 Fcitx5 用 `FCITX_WARN()`、Fcitx4 用 `FcitxLog(WARNING, ...)`；`FCITX_WARNING` 是旧版枚举值，不能当日志宏用。框架日志只记操作名、阶段、耗时、errno 这类白名单字段，不记按键、候选与上屏文本。
- Fcitx5 配置入口经唯一的 `ExternalOption` 直接拉起青简设置（向上找同前缀的 `bin/qingjian-settings`，找不到按 PATH，不经 shell）。跳过中间页要上游 fcitx5-configtool `8b853b11a32a` 之后的版本，Ubuntu 24.04 自带的 5.1.4 仍显示中间页，验证要实际点。
- `scripts/install.sh` 按机器上有的框架装前端（`--frontend auto|fcitx5|ibus|both`），`files.py` 只照清单做（带 SHA256，装前核对目标不是别人的文件）。
  **IBus 不读 `~/.local/share/ibus/component/`**，只认 `IBUS_COMPONENT_PATH`，所以另装 environment.d 片段把用户目录放在最前面（同名组件以前面的为准）；`XMODIFIERS` 只用来提示，不决定装什么。
  卸载要先 `systemctl --user disable --now` 再删文件：单元文件没了 systemd 就停不掉 Server，它会一直占着 socket。

## apps/linux/ibus

第二个前端（IBus），与 `fcitx5` 平级：同一个 Server、同一套协议。按键、焦点、重置与面板三样已经通，
对着真 ibus-daemon 验过（`tests/ibus_engine.rs`）。密码框（`SetContentType`）代码有但没验过。

- `client/`：一条 Unix socket，一问一答。**哪些消息有回包是协议的一部分**——`OpenSession` 与 `LinuxEvent` 有，
  `CloseSession` 与展示回执没有；读多了卡住，读少了下一次答复串位。`Shared` 是 `Arc<Mutex<Option<Connection>>>`：
  锁毒化后取回数据接着用，出错就扔掉连接下次重连（会话要重开）。超时 200 ms，与 Fcitx5 插件一致。
- `key/`：keysym + X11 修饰键掩码 → `KeyEvent`。**这张表与 `apps/linux/fcitx5/src/key/mapping.cpp` 必须一字不差**，
  两个前端喂同一个 Server 同一套 `[shortcut]`，不一致同一个键在两个框架下行为就不同。
  最容易错的是 Shift+数字：X11 给的 keysym 是 `@`，而译词 / 删候选快捷键按物理数字行认，要折回 `0x32`，`character` 仍留 `@`。
- `ibus/`：D-Bus 那一层。`engine.rs` 每个输入上下文一个对象（对象路径当 Server 那边的上下文标识），
  `IBusEngine` 的 zbus 接口设 `spawn = false`：zbus 默认每个方法调用单独 spawn 任务，接口锁不保证按 D-Bus 到达顺序获取，同一批按键的按下 / 抬起可能被乱序回复。
  `variant.rs` 拼 IBus 的 GVariant 对象，`view.rs` 把帧折成 preedit / 候选表 / 辅助行三样，
  `service.rs` 找总线地址（`IBUS_ADDRESS` → 按 ibus 的规则算地址文件名 → 扫目录只认 PID 还活着的）。
  **没有「主循环重画」**：Linux Server 不主动推送（严格一问一答，IBus 前端不轮询异步更新帧），
  每一帧都是某次事件的回包——走进程内引擎那一版的 `active.rs` 与节拍循环因此整块不需要了。
- `UpdatePreeditText` 的参数是 `(vubu)`，**最后那个 `mode` 不能省**：ibus-daemon 解不出来会整条丢掉，
  只在它自己的日志里留一条 CRITICAL，症状是拼音行不显示而这边一点错都看不到。
- `--check nihao`：连 Server、开会话、报能力与焦点、逐键发上去、打印回来的候选；Server 没起着时直接报连不上。
- 端到端测试要等引擎激活再敲键：切引擎之后 daemon 还要走一遍 FocusOut → Enable → FocusIn，
  不等的话第一个字母会被 FocusOut 当「缓冲原样上屏」交出去（真人用的时候引擎早激活好了，撞不上）。

## 独立的选区翻译提供方

Core 的 Engine::set_translation_predictor 与 translation_enabled 将显式选区翻译与普通联想分开；未配置时沿用原提供方，显式配置但不可用时不回落在线服务。手动选区保留首尾空白，私密输入及取消请求使迟到结果失效。

## 青简剪贴板（qingjian-clipboard、apps/clipboard）

- 独立进程：输入法只有在输入框有焦点时才收得到按键，全局呼出做不到；功能关着时也不占输入法的内存。
- `ClipStore`：SQLite（`rusqlite` bundled），缺省在 `%LOCALAPPDATA%\Qingjian\clipboard\history.db`（v 模式的 `cb` 不读这里，它直接读系统剪贴板），上限 1000 条，一条最多 10 万字符。id 是设备 id + 序号；删除清空内容与格式、留删除标记，给多端同步用。版本 2 的库就地迁移（试用版的历史不丢），更旧的直接重建（没发布过）。
- 内容分文本、富文本、代码、图片、文件。HTML、RTF、文件列表存系统剪贴板的原始字节，写回时一字不差；图片存 PNG 加长边 640 的缩略图。同时有文字和图片时按文字记。重复靠内容指纹（FNV-1a，不含缩略图）。
- 自己写剪贴板时用 `SELF_WRITE` 挡掉随后的变化通知，只把那一条挪到最前，图片不会重新编码一遍。来源程序取剪贴板主人窗口的进程，没有主人时看前台窗口。
- 代码识别与高亮在 `qingjian-code`（从 core 搬出，core 用 `pub use` 转出 `code`），这样剪贴板不用带上引擎。
- 面板是 bamboo-slip 的面板窗口（`WindowOptions::panel` + `App::take_window_command`）。`Edge::horizontal` 决定卡片横排横滚（上下弹出）还是竖排竖滚（左右弹出）。
- 回车放在根节点处理，不走 `SearchField` 的 `on_commit`：`TextField` 失焦时也发它，点一下卡片就会多粘贴一次。
- 粘贴：写剪贴板 → 等 80 ms 面板藏好 → 切回呼出前的前台窗口 → 等 40 ms → 模拟 Ctrl+V。目标窗口是管理员权限时模拟按键会被系统拦下，内容留在剪贴板上。
- 代码卡片一行是一个 `Visual::RichText`，分片段上色、照常折行，不要拆成横排的多个节点（折不了行）。
- 面板的输入法（`set_ime_allowed`）开了就不关，秘密输入除外：进程里第一次开要阻塞着等文字服务加载，是首次打开面板慢的主要原因；启动时藏着窗口预先开不起作用。
- 外观用 bamboo-slip 的 Fluent 预设（`WidgetColors::fluent`、`WidgetTheme::fluent`）与系统强调色（`Accent::system`）；Windows 11 22H2 起且没关透明效果时开亚克力（`WindowOptions::backdrop` 给 `Backdrop::Transient`，走 winit 的接口，不要自己延伸窗口框架：系统会把标题栏按钮画进内容区）。类型色、代码高亮色留在 `palette.rs`。
- 配置在输入法的 `config.toml`：`[clipboard] enabled`、`edge` 与 `[shortcut] clipboard`。剪贴板进程不依赖 `qingjian-platform`（`ClipSettings` 自己读这几个键），两边写法要一起改。监听线程每秒看一次文件修改时间，快捷键与方向不用重启。
- 托盘（`system/tray.rs`，原生菜单）：打开面板、暂停记录、设置（同目录有设置程序才有）、开机启动（只有单独运行时有，写 HKCU Run；由输入法拉起时归输入法）、退出。由输入法拉起时退出等于关掉总开关。纯消息窗口弹不了菜单，托盘单独一个不显示的窗口。
- 同时有文件列表和位图（有的程序复制图片时给一个临时文件加几种图片格式）按图片记，文件列表也留着；粘贴时写回图片，文件还在才加文件列表。图太大退回只记路径。去重只看图片内容，同一张图每次的临时路径不同。
- 大小：文件与文件夹只记路径（`CF_HDROP`），不读内容；总大小复制时记一次（`FORMAT_FILE_SIZE`，只看本机磁盘上的文件，有文件夹或在网络盘上就不记，不参与去重）；文字超过 100 万字符、文件列表超 4 MB、图片编码后超 32 MB 的整条不记（截断了粘贴出来是残缺的，也不往下落到别的格式）；HTML、RTF 超 8 MB 只丢格式留文字。读之前先看大小。整个历史超 512 MB 从最旧的删起。
- 隐私：暂停与黑名单在读剪贴板之前判断（`ClipSettings::records`），不记的内容不进内存。数据库开 `secure_delete`，删除连指纹一起清；设置程序的「清空」调同目录的 `qingjian-clipboard --clear`，清完 `VACUUM`。
- Server 按 `enabled` 用 `--managed` 拉起进程，关掉时进程自己退出；直接运行（单独下载的版本）不看 `enabled`。命名互斥量保证只开一个。

## 剪贴板同步（qingjian-clipboard-sync）

- 通道只要一条字节流，局域网和以后的蓝牙共用配对、加密与合并。连接开头一个字节分流：同步、配对、询问（扫描用，不加密，只回 id、名字和型号）。
- 配对用 SPAKE2 换出密钥作 Noise XXpsk3 的 PSK。不用「两边比对 6 位码」：中间人能穷举临时密钥凑出相同的码。PSK 在最后一条握手消息才生效，发起方写完就以为成功，所以要等对方回确认。配对时互报监听端口（`PairHello`）：连接来源是临时端口，连不回去。
- 合并按内容算 id（`content_id`），比修改时刻（毫秒），同一时刻删除优先。`forgotten` 是本机裁掉或清空：不传给别的设备，本机也不再要回来。一轮一问一答，不保持长连接。
- 防回环：自己写的不再记，Windows 靠 `SELF_WRITE`，macOS 靠 `OWN_CHANGE`，Android 靠 `ClipboardSync.lastReceived`；
  收到的内容放上系统剪贴板时标成只在本机（`Payload::local_only`，iOS 用 `localOnly`），否则通用剪贴板、云剪贴板会把它送回来源设备，在那边算成新复制的。
  手机厂商的互联软件不认这个标记，所以剪贴板上还是上次收到的那条时不重写（桌面 `last_received`，Android `putOnClipboard`）。
- 发现：桌面端 mdns-sd；Android 11 起应用读不到网卡状态标志，mdns-sd 会跳过所有网卡，所以走 `NsdDiscovery.kt`（服务类型与 TXT 键两边要一致）。有的路由器不转发组播和广播、只有单播能到，所以设备页开着时还逐个连同一 /24 的首选端口 53319（`service/scan.rs`），有设备连不上时也隔 5 分钟扫一次找新地址；端口被占用的设备扫不到，只能手填。
- 地址：一台电脑常同时报好几张网卡的地址（虚拟机网卡的 169.254、Clash 这类代理 TUN 的 198.18），每次 mDNS / NSD 通告只带其中一部分。`Nearby` 攒下最多 4 个，按 `discovery::reach_rank` 排（私有地址最先、回环最后，同档新的在前）；同步时先试名单里上次连通的地址，再挨个试这几个，都连不上才发 `SendFailed`；名单里的地址只在真连通后才更新，发现到的地址不直接写进去。
- 连接状态只看实际连接结果（`Link`），不看 mDNS：组播被拦时同步照样通。后台 2 分钟对账一次，设备页开着 10 秒一次。
- 停止：`SyncService` 丢掉时只等监听和发现的线程，端口放开后马上重开仍占得到 53319；主动同步那一轮可能正等网络超时，留在后台收尾，名单先 `close`，不会盖掉重开后写的。界面线程上可以直接停。iOS 进后台才停，失去焦点（控制中心、系统弹窗）不停。
- 转发：一轮里收到了新内容，就马上和来源以外的已配对设备各同步一轮（`Command::Forward`），没有直接配对的设备靠中间那台传到。只算真正记下的：收了却还会再要的（存不下、排不进清单）不触发转发，否则会转个不停。
- 清单最多报 `MAX_STAMPS` 条，三端共用；报满时不要比最旧一条更旧的，收下也排不进去。
- 存储：Windows 的 `StoreReplica` 和面板各开一个连接，收到非 PNG 图片要留原始字节（`sync_original`），转过的 PNG 算不回原 id。Android 的 `HistoryReplica` 把 id、毫秒和删除状态记在 `clipboard-sync-state.json`，历史文件只有秒；面板和监听直接改历史，所以每次对账。
- 霓虹灯：Windows 是每台显示器四条贴边的分层窗口（`system/neon/`，`--neon ok|fail` 可单独看效果），手机两端由 `qingjian-mobile` 的 `overlays/neon.rs` 画在键盘上，键盘没显示时不亮；旧的 Kotlin 键盘用 `NeonEdgeView`，只能加在 `InputPanel` 的布局里，在输入法视图外再包一层键盘会贴到屏幕顶上。节奏和颜色两边要一起改。
- 真机对测用 `cargo run -p qingjian-clipboard-sync --example peer`，内容只在内存，不碰系统剪贴板。

## apps/android 工具栏

屏幕工具栏的复制验证码与系统自动填充使用 `InlineSuggestionsHost`：中间区域横向滚动，两端入口由 `Toolbar` 保留；胶囊高 40dp、宽至多 240dp，远端 Surface 单独裁剪。详见 [内联自动填充](android.md#内联自动填充)。
