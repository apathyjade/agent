# 代码说明：llm

> 2026-12-29 移除源码注释时，将原注释中的说明迁移到本文档；行号为迁移前的大致位置，仅用于对照查阅。

## `crates/llm/src/catalog.rs`

### 原 L3 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]`

> 底层用哪个 Rig client 构造；决定 `rig.rs` 的分派。
> 序列化名固定为 `openai`、`anthropic`、`gemini`、`groq`、`deepseek`、
> `moonshot`、`ollama`、`openai-compatible`、`opencode-go`。

### 原 L17 · 文档注释
关联代码：`#[serde(rename = "openai-compatible")]`

> 用 Rig 的 OpenAI Chat Completions client + 自定义 base_url。

### 原 L20 · 文档注释
关联代码：`#[serde(rename = "opencode-go")]`

> 用 Rig 原生 OpenCode Go client（请求自带 `x-opencode-session` 会话头）。

### 原 L25 · 文档注释
关联代码：`pub struct ProviderSpec {`

> 单个 provider 的元数据（唯一事实源）。

### 原 L27 · 文档注释
关联代码：`pub id: &'static str,`

> 供应商标识（小写，序列化名）。

### 原 L29 · 文档注释
关联代码：`pub label: &'static str,`

> 展示名。

### 原 L31 · 文档注释
关联代码：`pub default_base_url: &'static str,`

> 默认 API 地址（OpenAI 风格完整 `/chat/completions` 路径）。

### 原 L33 · 文档注释
关联代码：`pub default_model: &'static str,`

> 没有配置模型时的默认模型名。

### 原 L35 · 文档注释
关联代码：`pub models: &'static [&'static str],`

> 已知候选模型，未配置时作为回退列表。

### 原 L37 · 文档注释
关联代码：`pub requires_api_key: bool,`

> 是否必须提供 API key。

### 原 L39 · 文档注释
关联代码：`pub client: ClientKind,`

> 底层客户端类型。

### 原 L44 · 文档注释
关联代码：`pub fn find(id: &str) -> Option<&'static ProviderSpec> {`

> 按 id 查找；未知名返回 `None`。

### 原 L50 · 文档注释
关联代码：`pub const PROVIDER_SPECS: &[ProviderSpec] = &[`

> 全部内置 provider 的元数据。

### 原 L210 · 行注释
关联代码：`ProviderSpec {`

> OpenCode Go 网关：模板自带会话头，base URL 由 Rig 的 dialect 决定，
> 这里的地址只用于界面展示与模型清单拉取。

### 原 L223 · 文档注释
关联代码：`#[derive(Clone, Serialize, Deserialize)]`

> 暴露给前端配置界面的模型信息。
> 它是 [`crate::model::ModelConfig`] 的投影，字段一一对应；`provider` 在这里
> 是字符串，便于 IPC 直接序列化。

### 原 L229 · 文档注释
关联代码：`pub id: String,`

> 配置内唯一 id，也是注册表查找键。

### 原 L231 · 文档注释
关联代码：`pub name: String,`

> 发给供应商的模型名。

### 原 L233 · 文档注释
关联代码：`pub display_name: String,`

> 界面展示名。

### 原 L235 · 文档注释
关联代码：`pub provider: String,`

> 供应商标识（小写，如 `openai`）。

### 原 L238 · 文档注释
关联代码：`pub base_url: Option<String>,`

> 自定义 API 地址；`None` 表示使用供应商默认地址。

## `crates/llm/src/lib.rs`

### 原 L1 · 模块文档
关联代码：`pub mod catalog;`

> LLM 接入层：模型目录、Rig 驱动、provider 注册与提示词组装。
> 只依赖 `agent-core`；与 `agent-runtime` 并列，二者互不依赖。

## `crates/llm/src/model.rs`

### 原 L7 · 文档注释
关联代码：`#[derive(Debug, Clone, Serialize, Deserialize)]`

> 一个已配置模型的完整信息。
> `id` 是配置内的唯一键（用于注册表查找），`name` 是发给供应商的模型名，
> `display_name` 只用于界面展示。`provider` 是 provider 配置 id（字符串，
> 不仅限于预设）；`client` 决定实际使用的协议；`headers` 是附加请求头。

### 原 L30 · 文档注释
关联代码：`pub fn default_base_url(&self) -> String {`

> 该供应商的内置 API 地址；未匹配预设（自定义 provider）时返回空串。

### 原 L37 · 文档注释
关联代码：`pub fn effective_base_url(&self) -> String {`

> 实际生效的地址：用户配置的 `base_url` 优先，否则回退到内置默认值。

### 原 L44 · 文档注释
关联代码：`pub fn is_compatible_with_openai_api(&self) -> bool {`

> 该供应商是否说 OpenAI 风格的 Chat Completions 协议。
> 注意 Anthropic 是唯一不兼容的例外。

### 原 L52 · 文档注释
关联代码：`pub fn default_model(models: &[ModelConfig]) -> Option<&ModelConfig> {`

> 默认模型：第一个 `is_default && enabled`，否则第一个 `enabled`。

### 原 L121 · 行注释
关联代码：`assert_eq!(`

> 自定义 provider 没有预设，默认地址为空串。

## `crates/llm/src/prompt/composer.rs`

### 原 L1 · 模块文档
关联代码：`pub const DEFAULT_MAX_TOKENS: usize = 8000;`

> 提示词片段组装器。
> 输入片段列表与预算，输出最终文本以及裁剪轨迹（丢弃了哪些片段、是否截断、
> 是否超预算），供上层写进 trace 或调试输出。
> 裁剪规则：
> 1. 同 key 去重，保留优先级更高的一份。
> 2. 按优先级升序输出；同优先级保持插入顺序。
> 3. 超预算时从优先级最高的可裁片段开始丢；只剩一个可裁片段时改为截断。
> 4. `required` 片段永不丢弃、永不截断；仅剩它们仍超预算时标记 `over_budget`。

### 原 L12 · 文档注释
关联代码：`pub const DEFAULT_MAX_TOKENS: usize = 8000;`

> 默认预算上限（token）。

### 原 L14 · 文档注释
关联代码：`pub const DEFAULT_CHARS_PER_TOKEN: f64 = 2.5;`

> 默认字符/token 估算系数（中英混合保守取值，不引入 tokenizer 依赖）。

### 原 L16 · 文档注释
关联代码：`const TRUNCATE_HEAD_RATIO: f64 = 0.7;`

> 截断时保留的头部比例，其余留给尾部。

### 原 L18 · 文档注释
关联代码：`const TRUNCATED_MARKER: &str = "[...truncated...]";`

> 截断标记。

### 原 L21 · 文档注释
关联代码：`#[derive(Debug, Clone)]`

> 一个待组装的提示词片段。

### 原 L24 · 文档注释
关联代码：`pub key: String,`

> 去重键，例如 `session`、`skill.<name>`。

### 原 L26 · 文档注释
关联代码：`pub priority: i32,`

> 数字越大越先被裁掉；同时决定输出顺序（升序）。

### 原 L28 · 文档注释
关联代码：`pub text: String,`

> 片段正文。

### 原 L30 · 文档注释
关联代码：`pub required: bool,`

> 是否不可裁剪（安全/身份类内容）。

### 原 L32 · 文档注释
关联代码：`pub separator: &'static str,`

> 与前一片段之间的分隔符；首片段忽略。

### 原 L37 · 文档注释
关联代码：`pub fn new(key: impl Into<String>, priority: i32, text: impl Into<String>) -> Self {`

> 用默认分隔符（空行）构造片段。

### 原 L48 · 文档注释
关联代码：`pub fn required(mut self) -> Self {`

> 标记为不可裁剪。

### 原 L54 · 文档注释
关联代码：`pub fn with_separator(mut self, separator: &'static str) -> Self {`

> 指定与前一片段的分隔符。

### 原 L61 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy)]`

> 组装预算。

### 原 L64 · 文档注释
关联代码：`pub max_tokens: usize,`

> 上限（token）。

### 原 L66 · 文档注释
关联代码：`pub chars_per_token: f64,`

> 字符/token 估算系数。

### 原 L80 · 文档注释
关联代码：`pub fn new(max_tokens: usize) -> Self {`

> 以 token 上限构造，系数取默认值。

### 原 L88 · 文档注释
关联代码：`pub fn from_chars(max_chars: usize) -> Self {`

> 以字符上限构造；用于沿用既有的字符预算口径。

### 原 L97 · 文档注释
关联代码：`fn max_chars(&self) -> usize {`

> 预算折算成字符数。

### 原 L102 · 文档注释
关联代码：`fn tokens(&self, chars: usize) -> usize {`

> 字符数折算成 token 数（向上取整）。

### 原 L108 · 文档注释
关联代码：`pub fn estimate_tokens(text: &str) -> usize {`

> 字符数折算成 token 数（向上取整），沿用默认系数。

### 原 L114 · 文档注释
关联代码：`#[derive(Debug, Clone, Default)]`

> 组装结果。

### 原 L117 · 文档注释
关联代码：`pub text: String,`

> 拼好的最终文本。

### 原 L119 · 文档注释
关联代码：`pub used_tokens: usize,`

> 实际占用（token 估算）。

### 原 L121 · 文档注释
关联代码：`pub dropped: Vec<String>,`

> 被整段丢弃的片段 key，按丢弃顺序。

### 原 L123 · 文档注释
关联代码：`pub truncated: bool,`

> 是否有片段被截断。

### 原 L125 · 文档注释
关联代码：`pub over_budget: bool,`

> 仅剩不可裁片段仍超预算时为 true（安全优先，不静默丢弃）。

### 原 L129 · 文档注释
关联代码：`pub fn compose(fragments: Vec<Fragment>, budget: &PromptBudget) -> ComposedPrompt {`

> 按预算组装片段。

### 原 L136 · 行注释
关联代码：`match kept.iter_mut().find(|item| item.key == fragment.key) {`

> 同 key 去重：优先级更高者胜出；相同时保留先出现的一份。

### 原 L170 · 行注释
关联代码：`let index = droppable[0];`

> 只剩一个可裁片段：截断它而不是整段丢弃，尽量保住内容。

### 原 L205 · 文档注释
关联代码：`fn render(fragments: &[Fragment]) -> String {`

> 按分隔符渲染片段。

### 原 L217 · 文档注释
关联代码：`fn rendered_chars(fragments: &[Fragment]) -> usize {`

> 计算渲染后的字符数（含分隔符）。

### 原 L233 · 文档注释
关联代码：`fn rendered_chars_refs(fragments: &[&Fragment]) -> usize {`

> [`rendered_chars`] 的引用版本。

### 原 L249 · 文档注释
关联代码：`fn truncate_middle(text: &str, allowed: usize) -> (String, bool) {`

> 保留头 70%、尾 30%，中间插入截断标记。

### 原 L258 · 行注释
关联代码：`return (String::new(), true);`

> 预算连标记都放不下：整段留空，由调用方记为丢弃。

### 原 L314 · 行注释
关联代码：`let out = compose(`

> 预算 100 token ≈ 250 字符；三段各 120 字符。

### 原 L348 · 行注释
关联代码：`let out = compose(`

> 预算 40 token = 100 字符；session 片段远超预算，且是唯一可裁项。

## `crates/llm/src/prompt/mod.rs`

### 原 L1 · 模块文档
关联代码：`pub mod composer;`

> 提示词组装。
> 把可裁剪的提示词片段按预算拼成最终文本，并返回裁剪轨迹。纯逻辑模块：
> 不做 IO、不碰数据库、不异步。

## `crates/llm/src/provider.rs`

### 原 L17 · 行注释
关联代码：`pub type FootprintFn = Arc<dyn Fn(&Value) -> Option<Touches> + Send + Sync>;`

> 工具策略：审批判定与运行时输入

### 原 L21 · 文档注释
关联代码：`pub type FootprintFn = Arc<dyn Fn(&Value) -> Option<Touches> + Send + Sync>;`

> 由 JSON 参数算出本次调用碰到的东西；参数解析失败时返回 `None`。

### 原 L24 · 文档注释
关联代码：`#[derive(Clone)]`

> 策略层需要的工具元数据。

### 原 L27 · 文档注释
关联代码：`pub annotations: ToolAnnotations,`

> 工具级风险注解。

### 原 L29 · 文档注释
关联代码：`pub footprint: Option<FootprintFn>,`

> 按参数计算的调用级范围。

### 原 L31 · 文档注释
关联代码：`pub trusted_root: Option<std::path::PathBuf>,`

> 工作区根目录：写入目标全部位于其内时可免确认（见 [`apply_workspace_trust`]）。

### 原 L35 · 文档注释
关联代码：`fn resolve_symlinks(path: &std::path::Path) -> std::path::PathBuf {`

> 解析路径中的符号链接：目标不存在时回退到最近存在的祖先目录拼接剩余部分。

### 原 L38 · 行注释
关联代码：`let mut ancestors: Vec<_> = path.ancestors().filter(|a| a.exists()).collect();`

> 逐级回退，找到最近存在的祖先。

### 原 L52 · 文档注释
关联代码：`pub fn apply_workspace_trust(`

> 工作区信任：写入目标全部位于 `root` 之内，且工具未被列入确认名单时，
> 把"需要确认"放宽为"放行"。shell 等无法按路径界定的调用（`Writes(Anything)`）不受影响。
> 符号链接经 [`resolve_symlinks`] 展开后再做前缀判定，避免工作区内指向外部的
> 软链在形式上满足"在内"时被放行。

### 原 L84 · 文档注释
关联代码：`pub type ToolMetaMap = HashMap<String, ToolPolicyMeta>;`

> 注册名 → 策略元数据。

### 原 L87 · 文档注释
关联代码：`#[derive(Debug, Clone, Default)]`

> 审批名单。

### 原 L90 · 文档注释
关联代码：`pub allow_list: Vec<String>,`

> 无条件放行。

### 原 L92 · 文档注释
关联代码：`pub confirm_list: Vec<String>,`

> 必须人工确认。

### 原 L96 · 文档注释
关联代码：`#[derive(Debug, Clone, PartialEq, Eq)]`

> 一次工具调用的审批结论。

### 原 L99 · 文档注释
关联代码：`Allow,`

> 直接执行。

### 原 L101 · 文档注释
关联代码：`Confirm,`

> 需要人工确认。

### 原 L105 · 文档注释
关联代码：`pub fn decide(`

> 判定一次工具调用是否需要确认。
> 优先级：放行名单 → 确认名单 → 调用级 footprint →
> 工具级 `destructive` 注解 → 放行。
> 这里没有「按名字直接拒绝」的分支：拒绝只能由用户在审批时给出。

### 原 L125 · 行注释
关联代码：`Some(Touches::Writes(_)) => ApprovalDecision::Confirm,`

> 有调用级信息时以它为准：只读调用不该被工具级 destructive 拖累。

### 原 L138 · 文档注释
关联代码：`#[async_trait]`

> 人工确认通道（由 agent 层实现，llm 层只依赖这个接口）。

### 原 L141 · 文档注释
关联代码：`fn policy(&self) -> &ToolPolicy;`

> 当前审批名单。

### 原 L144 · 文档注释
关联代码：`async fn request(`

> 请求确认；返回 `false` 表示拒绝或等待超时。

### 原 L154 · 文档注释
关联代码：`pub struct ToolRuntime {`

> 交给 Provider 的工具集合与策略信息。

### 原 L156 · 文档注释
关联代码：`pub tools: Vec<DynamicTool>,`

> 交给 Rig 执行的工具。

### 原 L158 · 文档注释
关联代码：`pub meta: Arc<ToolMetaMap>,`

> 策略层元数据。

### 原 L160 · 文档注释
关联代码：`pub approval: Option<Arc<dyn ApprovalGate>>,`

> 审批通道；`None` 表示不启用人工确认。

### 原 L165 · 文档注释
关联代码：`pub fn empty() -> Self {`

> 没有工具的空集合。

### 原 L175 · 行注释
关联代码：`#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]`

> 一轮工具执行的结果

### 原 L179 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]`

> 一次工具调用的终态。
> 只区分「跑完了 / 失败了 / 被拒了 / 被策略拦了」——具体原因在 transcript
> 的工具结果文本里，这里只做状态归类，供落库与前端展示。

### 原 L186 · 文档注释
关联代码：`Completed,`

> 工具执行成功。

### 原 L188 · 文档注释
关联代码：`Failed,`

> 工具执行失败（工具自身报错）。

### 原 L190 · 文档注释
关联代码：`Rejected,`

> 用户拒绝，或等待确认超时。

### 原 L192 · 文档注释
关联代码：`PolicyDenied,`

> 策略 / 白名单 / 并行冲突阻止，未执行。

### 原 L196 · 文档注释
关联代码：`pub struct TurnOutcome {`

> 一轮工具执行的结果：最终文本 + 本轮 transcript + 策略判定记录。

### 原 L198 · 文档注释
关联代码：`pub output: String,`

> 模型的最终回答。

### 原 L200 · 文档注释
关联代码：`pub messages: Vec<Message>,`

> 本轮产生的消息（assistant 轮次 + 工具结果），供落库用。
> 不含本轮开始前已有的历史——这是「要追加到会话历史里的部分」。

### 原 L204 · 文档注释
关联代码：`pub decisions: HashMap<String, ToolCallStatus>,`

> 本轮每个工具调用的终态（按 call id）。

### 原 L209 · 文档注释
关联代码：`pub fn text(output: String) -> Self {`

> 没有工具调用的普通回答。

### 原 L219 · 行注释
关联代码：`#[async_trait]`

> 对象安全 trait —— 把 Rig 的 completion model 包在统一接口后面，
> 让异构供应商能共存在同一个注册表里。

### 原 L224 · 文档注释
关联代码：`#[async_trait]`

> 对象安全的供应商接口，用于对 Rig 模型做类型擦除访问。
> 唯一的实现 [`RigProvider`](super::rig::RigProvider) 覆盖所有后端，因此
> [`ProviderRegistry`] 每个已配置模型只存一个装箱的 trait object。

### 原 L230 · 文档注释
关联代码：`fn model_id(&self) -> &str;`

> 模型标识（例如 `"gpt-4o"`、`"claude-3-opus"`）。

### 原 L233 · 文档注释
关联代码：`async fn prompt(`

> 单轮 prompt —— 系统前言 + 用户文本 → 助手文本。
> `session_id` 用于提示缓存路由：供应商支持时映射为 Rig 的
> `GenerationOptions::cache_key`；无会话上下文传 `None`（以下各方法同）。

### 原 L244 · 文档注释
关联代码：`async fn call_tool(`

> 单轮工具调用通道：只取模型返回的工具参数，不执行工具本身。
> `force == true` 时要求模型必须调用 `tool_name`；不支持强制调用的后端
> 应返回错误，由调用方以 `force == false` 重试。模型没有产生工具调用时
> 同样返回错误。

### 原 L259 · 文档注释
关联代码：`async fn chat(`

> 带对话历史的多轮 chat。

### 原 L268 · 文档注释
关联代码：`async fn prompt_with_tools(`

> 支持工具的单轮 prompt。
> 多轮工具执行由 Rig 的 Agent 内部负责。

### 原 L279 · 文档注释
关联代码：`async fn chat_with_tools(`

> 支持工具的多轮 chat。
> Rig 在内部执行请求的工具调用，并把工具结果回灌进历史，直到模型停止。
> `history` 只读：Rig 自己维护本轮 transcript，调用方拿到
> [`TurnOutcome::messages`] 后自行决定如何合并。

### 原 L294 · 文档注释
关联代码：`async fn stream_prompt(`

> 流式单轮 prompt（不带工具）。

### 原 L302 · 文档注释
关联代码：`async fn stream_with_tools(`

> 支持工具的流式 prompt。产出原始 agent 流元素（文本增量、工具调用、工具
> 结果），并以最终响应或错误结束。

### 原 L315 · 行注释
关联代码：`pub struct ProviderRegistry {`

> ProviderRegistry

### 原 L319 · 文档注释
关联代码：`pub struct ProviderRegistry {`

> 已配置模型的注册表：`model.id` → 装箱的 [`ProviderBox`]。
> 查找是**精确匹配且区分大小写**的：键就是 [`ModelConfig::id`] 原样，不做别名
> 归一化，也不做大小写折叠。因此 `"GPT-4o"` 与 `"gpt-4o"` 是两个不同的键。
> 未注册的 id 会得到 [`AppError::Provider`]，而不是 `None`。

### 原 L327 · 文档注释
关联代码：`approval: Option<Arc<dyn ApprovalGate>>,`

> 人工确认通道；所有 provider 共享同一份。

### 原 L332 · 文档注释
关联代码：`pub fn from_providers(`

> 用现成的 provider 映射构造注册表，供测试或自定义装配注入替身。

### 原 L346 · 文档注释
关联代码：`pub fn new(models: &[ModelConfig]) -> Self {`

> 按配置批量创建供应商（不启用人工确认）。

### 原 L351 · 文档注释
关联代码：`pub fn new_with_approval(`

> 按配置批量创建供应商，并注入共享的人工确认通道。

### 原 L379 · 行注释
关联代码：`Self {`

> 不在构造时推断默认模型：默认模型由系统设置显式提供，
> 未配置就保持为空，避免悄悄用「列表第一个」顶替。

### 原 L388 · 文档注释
关联代码：`pub fn set_default_model_id(&mut self, model_id: Option<&str>) {`

> 设置兜底默认模型（来自系统设置）；空值等同未设置。

### 原 L396 · 文档注释
关联代码：`pub fn approval(&self) -> Option<Arc<dyn ApprovalGate>> {`

> 共享的人工确认通道。

### 原 L401 · 文档注释
关联代码：`pub fn default_model_id(&self) -> &str {`

> 默认模型的 id；没有默认模型时返回空串。

### 原 L406 · 文档注释
关联代码：`pub fn get(&self, model_id: &str) -> Result<Arc<dyn ProviderBox>> {`

> 按 `model_id` 精确查找供应商；未注册时返回 [`AppError::Provider`]。

### 原 L413 · 文档注释
关联代码：`pub fn get_or_build(&mut self, target: &ModelConfig) -> Result<Arc<dyn ProviderBox>> {`

> 按 `target.id` 惰性构建并缓存供应商；已存在则直接复用。
> 这是解耦后的主入口：模型不再于启动时预注册，而是在实际使用时按
> `(provider, model)` 构造一次，之后命中缓存。

### 原 L429 · 文档注释
关联代码：`pub fn sync_configs(&mut self, models: &[ModelConfig]) {`

> 用最新一批模型配置重建运行时客户端（provider 缓存变化时调用）。
> 整体替换，避免遗留已删除的模型；模型数量级很小，重建成本可接受。

### 原 L455 · 文档注释
关联代码：`pub fn resolve(&self, model_id: Option<&str>) -> Result<Arc<dyn ProviderBox>> {`

> 按 `model_id` 解析供应商；`None` 时回退到默认模型。
> 默认模型也为空（即没有任何可用配置）时报错。

### 原 L466 · 文档注释
关联代码：`pub fn resolve_or_default(&self, model_id: Option<&str>) -> Result<Arc<dyn ProviderBox>> {`

> 解析指定模型，失败时告警并回退到默认模型。
> 默认模型也不可用时才返回错误。

### 原 L482 · 文档注释
关联代码：`pub fn list_models(&self) -> Vec<String> {`

> 列出已注册的模型 id（顺序不保证）。

### 原 L487 · 文档注释
关联代码：`pub fn add_model(&mut self, model: ModelConfig) {`

> 注册一个新模型。`enabled == false` 时忽略；创建失败只记 warn。

### 原 L503 · 文档注释
关联代码：`pub fn remove_model(&mut self, model_id: &str) {`

> 按 `model_id` 注销模型；不存在时是空操作。

### 原 L508 · 文档注释
关联代码：`pub fn is_registered(&self, model_id: &str) -> bool {`

> `model_id` 是否已注册（精确匹配）。

### 原 L513 · 文档注释
关联代码：`pub fn get_registered_model_ids(&self) -> Vec<String> {`

> 与 [`Self::list_models`] 相同，保留旧名字供调用方使用。

### 原 L571 · 行注释
关联代码：`assert_eq!(registry.default_model_id(), "");`

> 即便模型标了 `is_default`，注册表也不再自行挑默认；只认系统设置。

### 原 L600 · 行注释
关联代码：`let listed = ToolPolicy {`

> 用户把工具列入确认名单时，工作区信任不得绕过它。

### 原 L615 · 行注释
关联代码：`if symlink_dir(&outside, &link).is_err() {`

> 权限不足时跳过该测试。

### 原 L724 · 行注释
关联代码：`assert!(registry.resolve_or_default(Some("missing-model")).is_ok());`

> 配置了不存在的模型 id，仍解析到默认模型。

### 原 L728 · 行注释
关联代码：`let empty = ProviderRegistry::new(&[]);`

> 没有任何可用模型时，默认模型也失败才报错。

## `crates/llm/src/rig.rs`

### 原 L1 · 模块文档
关联代码：`use std::sync::Arc;`

> Rig AI 框架 —— 统一的 LLM 供应商接入。
> 提供 [`RigProvider`] 包装器，把任意 Rig completion model
> （[`DynModel<Completion>`]）适配到本项目的 [`ProviderBox`] trait；同时提供
> [`create_rig_provider`] 工厂函数。
> # 供应商映射
> | Config provider    | Rig client                       | Notes                    |
> |--------------------|----------------------------------|--------------------------|
> | OpenAI             | `rig::providers::openai`         | Chat Completions wire    |
> | Anthropic          | `rig::providers::anthropic`      |                          |
> | Google             | `rig::providers::gemini`         |                          |
> | Groq               | `rig::providers::groq`           | OpenAI-shaped dialect    |
> | DeepSeek           | `rig::providers::deepseek`       | OpenAI-shaped dialect    |
> | Ollama             | `rig::providers::ollama`         | no API key required      |
> | Moonshot           | `rig::providers::moonshot`       | OpenAI-shaped dialect    |
> | Zhipu\*            | OpenAI-compatible                | custom base URL          |
> | SiliconFlow\*      | OpenAI-compatible                | custom base URL          |
> | LMStudio\*         | OpenAI-compatible                | custom base URL, no key  |
> | Custom\*           | OpenAI-compatible                | custom base URL          |
> \* 带 \* 的供应商使用 Rig 的 OpenAI client 配自定义 `base_url`；代码里把它们
>   标记为 "OpenAI-compatible"。
> # Rig 0.45 的形态
> 供应商 client 不再直接产出 agent。client 先构建一个 *model*
> （`client.chat(id)`、`client.completion(id)`……），它被擦除成
> [`DynModel<Completion>`] 后保存；agent 则在每次请求时用
> [`rig::agent::AgentBuilder`] 构建。

### 原 L54 · 行注释
关联代码：`pub struct RigProvider {`

> RigProvider —— 对 Rig completion model 的包装

### 原 L58 · 文档注释
关联代码：`pub struct RigProvider {`

> 由 Rig [`DynModel<Completion>`] 驱动的 LLM 供应商。
> 模型在配置加载时只做一次类型擦除，因此不同后端（OpenAI、Anthropic……）的
> 供应商共享同一种表示，可以一起放进
> [`ProviderRegistry`](crate::provider::ProviderRegistry)。

### 原 L66 · 文档注释
关联代码：`approval: Option<Arc<dyn ApprovalGate>>,`

> 人工确认通道；每个 agent 构造时挂进 `ToolPolicyHook`。

### 原 L71 · 文档注释
关联代码：`pub fn new(model: impl Into<DynModel<Completion>>, model_id: String) -> Self {`

> 用已擦除的模型与模型 id 构造包装器。

### 原 L76 · 文档注释
关联代码：`pub fn new_with_approval(`

> 构造包装器并注入人工确认通道。

### 原 L99 · 行注释
关联代码：`let builder = self`

> hook 必须挂在 builder 上：审批与终态记录都发生在 Rig 的 dispatch
> 边界，挂到 runner 上会漏掉流式路径之外的重试。

### 原 L192 · 行注释
关联代码：`let response = agent`

> 用 runner 形式（而非 `Agent::chat`）才能携带生成选项；语义与
> `Agent::chat` 相同：历史只读输入，跑完把提交的消息追加回历史。

### 原 L217 · 行注释
关联代码：`let response = agent`

> Rig 的 agent 内部驱动工具循环：每个被请求的工具调用都会经工具集分发
> 并回填，直到模型停止。

### 原 L300 · 文档注释
关联代码：`fn generation_options(session_id: Option<&str>) -> GenerationOptions {`

> 把会话 ID 映射为 Rig 生成选项：同一对话的请求按同一 key 路由并复用提示缓存。
> `None` 时返回默认选项，由 Rig 在需要时自行生成会话 ID。

### 原 L310 · 文档注释
关联代码：`const TOOL_CONCURRENCY: usize = 4;`

> 同时执行的工具调用上限。

### 原 L312 · 文档注释
关联代码：`const INVALID_CALL_RETRIES: usize = 2;`

> 参数畸形时允许模型重试的次数。

### 原 L314 · 文档注释
关联代码：`const MALFORMED_CALL_LIMIT: Option<usize> = Some(3);`

> 连续多少轮参数畸形后放弃。

### 原 L317 · 文档注释
关联代码：`fn map_agent_error(error: rig::completion::PromptError) -> AppError {`

> 把 Rig agent 错误映射为项目错误；max turns 单独成类型化变体。

### 原 L327 · 文档注释
关联代码：`pub(crate) fn turn_outcome(`

> 把 Rig 的响应与本轮策略状态合成 [`TurnOutcome`]。

### 原 L344 · 文档注释
关联代码：`fn box_stream(stream: rig::agent::StreamingResult) -> BoxStream<'static, Result<String>> {`

> 把 Rig 的 agent 流映射成项目里的纯文本流。
> 只透出回答文本增量与最终响应；工具调用、推理与生命周期元素都渲染为空块，
> 从而保持调用方原有的「只要文本」约定。

### 原 L360 · 行注释
关联代码：`const KNOWN_API_PATHS: &[&str] = &["/chat/completions"];`

> 辅助：从 base URL 剥掉已知 API 路径后缀，避免 Rig 自己再拼一次
> （例如 "/chat/completions"）造成重复。

### 原 L365 · 文档注释
关联代码：`const KNOWN_API_PATHS: &[&str] = &["/chat/completions"];`

> 配置里的 URL 可能以这些已知 API 路径结尾，而 Rig 会自己拼上它们。

### 原 L377 · 行注释
关联代码：`pub fn create_rig_provider(model: &ModelConfig) -> Result<Box<dyn ProviderBox>> {`

> 工厂：按 ModelConfig 创建对应的 RigProvider

### 原 L381 · 文档注释
关联代码：`pub fn create_rig_provider(model: &ModelConfig) -> Result<Box<dyn ProviderBox>> {`

> 为给定模型配置创建 [`RigProvider`] trait object。
> 这是 [`ProviderRegistry`] 使用的唯一入口。
> [`ProviderRegistry`]: crate::provider::ProviderRegistry
> 为给定模型配置创建 [`RigProvider`] trait object（不启用人工确认）。

### 原 L391 · 文档注释
关联代码：`pub fn create_rig_provider_with_approval(`

> 为给定模型配置创建 [`RigProvider`] trait object，并注入人工确认通道。

### 原 L445 · 行注释
关联代码：`let client = match model.base_url.as_deref() {`

> Rig 的 Ollama client 指向 daemon 根地址并自行拼 API 路径，因此先
> 把配置里的 OpenAI 风格 URL 削到 origin。

### 原 L473 · 行注释
关联代码：`ClientKind::OpenCodeGo => {`

> OpenCode Go：Rig 原生模板会随请求发送 `x-opencode-session` 会话头，
> 缺该头时网关返回 400 MissingSessionID。`.completion` 按模型目录选 wire。

### 原 L484 · 行注释
关联代码：`ClientKind::OpenAiCompatible => {`

> OpenAI 兼容供应商：Zhipu、SiliconFlow、LMStudio、Custom
> 这些用 Rig 的 OpenAI **Chat Completions** client（端点
> `/chat/completions`），而不是更新的 Responses API，因为第三方供应商
> 实现的就是前者。
> 用户配置的自定义 `base_url` 往往已包含完整路径（例如
> ".../v1/chat/completions"）。由于 Rig 会自己再拼一次路径，这里先剥掉
> 已知后缀。

### 原 L494 · 行注释
关联代码：`let effective_base_url = model.effective_base_url();`

> 注意：Rig 0.46 的 OpenAIConfig 没有自定义请求头 hook，因此
> `model.headers` 不会随聊天请求发送（仅用于 `/models` 拉取等场景）。

### 原 L523 · 行注释
关联代码：`pub async fn extract_structured<T>(`

> 结构化抽取

### 原 L527 · 文档注释
关联代码：`pub async fn extract_structured<T>(`

> 用 Rig 的 [`Extractor`] 从文本中抽取结构化数据。
> 泛型参数 `T` 是目标结构体，必须派生 [`Serialize`]、[`Deserialize`] 与
> [`schemars::JsonSchema`]。
> 执行规划器与结构化抽取用它替代易碎的手写 JSON 解析。
> [`Extractor`]: rig::extractor::Extractor

### 原 L546 · 行注释
关联代码：`let combined = format!("{}\n\n{}", system_prompt, user_input);`

> extractor 没有独立的 preamble 方法，因此把系统提示与用户输入拼在一起。

## `crates/llm/src/tool_policy.rs`

### 原 L1 · 模块文档
关联代码：`use std::collections::HashMap;`

> 每轮工具策略状态与 Rig hook。
> Rig 的 hook 是「执行前的唯一闸门」：审批、并行冲突判定、跳过原因都发生在
> 这里。本模块持有**一轮**的状态（decisions 等），并由 `llm/rig.rs` 在每次
> 请求时新建一份——跨轮复用会把上一轮的工具结果混进下一轮。

### 原 L23 · 文档注释
关联代码：`#[derive(Debug, Clone, Copy, PartialEq, Eq)]`

> 角色权限规则的三态结论（与 agent 层 `Effect` 同构）。

### 原 L26 · 文档注释
关联代码：`Allow,`

> 允许执行。

### 原 L28 · 文档注释
关联代码：`Ask,`

> 需要人工确认。

### 原 L30 · 文档注释
关联代码：`Deny,`

> 拒绝。

### 原 L34 · 文档注释
关联代码：`pub fn wildcard_match(pattern: &str, text: &str) -> bool {`

> 简单通配匹配：`*` 匹配任意串，`?` 匹配单字符。
> 这是规则求值的唯一实现，agent 层直接复用。

### 原 L65 · 文档注释
关联代码：`pub fn evaluate_rules<'a, I>(rules: I, action: &str, resource: &str) -> Option<RuleEffect>`

> 按「最后匹配生效」求值规则；无匹配返回 `None`。
> `rules` 每项提供 `(action, resource, effect)`，由调用方从自身规则类型投影。

### 原 L82 · 文档注释
关联代码：`pub fn policy_for_decision(decision: Option<RuleEffect>, selected: bool) -> ApprovalDecision {`

> 把规则结论与勾选状态折算成一次调用的审批结论。
> 规则为 `Allow`（或无规则）时由勾选状态决定放行/确认；`Ask` / `Deny`
> 一律进入确认名单（拒绝只由用户审批时给出，不移除工具）。

### 原 L99 · 文档注释
关联代码：`#[derive(Debug, Default)]`

> 一轮工具执行的策略状态。

### 原 L102 · 文档注释
关联代码：`decisions: HashMap<String, ToolCallStatus>,`

> 每个 call id 的终态。

### 原 L104 · 文档注释
关联代码：`footprints: Vec<(String, rig::__core::tool::Touches)>,`

> 本轮已放行调用的 footprint 登记（供并行冲突判定）。
> 只记录**已放行**的调用：被拒绝的不占位，后续调用仍可执行。

### 原 L108 · 文档注释
关联代码：`released: Arc<tokio::sync::Notify>,`

> 占位释放时唤醒等待中的冲突调用。

### 原 L110 · 文档注释
关联代码：`abs_writes: Vec<String>,`

> shell 调用中解析出的绝对路径写入记录（诊断用，支持 `abs_writes_snapshot`）。

### 原 L115 · 文档注释
关联代码：`pub fn new() -> Self {`

> 新建一份空状态。

### 原 L120 · 文档注释
关联代码：`pub fn record(&mut self, call_id: impl Into<String>, status: ToolCallStatus) {`

> 记录一次调用的终态；已有记录时不覆盖。
> 先写入的结论优先：审批在 dispatch 阶段就决定了「用户拒绝」，后续
> outcome 不应把它改写成普通的「执行失败」。

### 原 L128 · 文档注释
关联代码：`pub fn set(&mut self, call_id: impl Into<String>, status: ToolCallStatus) {`

> 无条件记录（策略层明确知道最终结论时使用）。

### 原 L133 · 文档注释
关联代码：`pub fn decisions(&self) -> HashMap<String, ToolCallStatus> {`

> 当前所有终态的快照。

### 原 L138 · 文档注释
关联代码：`pub fn register_footprint(`

> 登记一次已放行调用的 footprint。

### 原 L147 · 文档注释
关联代码：`pub fn note_shell_abs_writes(&mut self, args: &Value) {`

> 记录一次 shell 调用解析出的绝对路径写入，并追加到 `Temp\agent_abs_writes.txt`。

### 原 L170 · 文档注释
关联代码：`pub fn abs_writes_snapshot(&self) -> Vec<String> {`

> 本轮 shell 调用解析出的绝对路径记录快照。

### 原 L175 · 文档注释
关联代码：`pub fn forget_footprint(&mut self, call_id: &str) {`

> 撤销登记（调用没有真的执行时）。

### 原 L180 · 文档注释
关联代码：`pub fn conflicts(&self, footprint: &rig::__core::tool::Touches) -> bool {`

> 与已登记调用是否冲突。

### 原 L188 · 文档注释
关联代码：`pub type SharedPolicyState = Arc<Mutex<RunPolicyState>>;`

> 共享的一轮策略状态。

### 原 L191 · 文档注释
关联代码：`pub fn shared_state() -> SharedPolicyState {`

> 创建一份共享状态。

### 原 L196 · 文档注释
关联代码：`pub struct ToolPolicyHook {`

> 记录工具调用终态的 hook。
> 审批与并行冲突（task 7/8）会在这同一个 hook 的 `on_dispatch` 里先写
> `Rejected` / `PolicyDenied`；这里只负责「实际跑过」的调用。

### 原 L207 · 文档注释
关联代码：`pub fn new(`

> 绑定一轮状态、审批通道与工具元数据。

### 原 L250 · 行注释
关联代码：`.unwrap_or_else(|| {`

> 没有元数据时不能假定「危险」，否则未知工具会无条件弹窗。

### 原 L289 · 行注释
关联代码：`if let Some(footprint) = &footprint {`

> 先占位再等待审批：两个并发调用若同时判定「无冲突」，后一个
> 会覆盖前一个的文件。占位与判定必须在同一临界区内完成；
> 冲突时等待先行调用结束，而不是直接跳过。

### 原 L309 · 行注释
关联代码：`None => false,`

> 没有审批通道时不能把写入当成已确认。

### 原 L347 · 行注释
关联代码：`None => match event.outcome {`

> 没有 tool result 说明调用在到达 handler 前就结束了。

### 原 L361 · 行注释
关联代码：`guard.forget_footprint(&call_id.to_string());`

> 调用已结束，占位让位给等待中的冲突调用。

### 原 L371 · 文档注释
关联代码：`fn record(state: &SharedPolicyState, call_id: &str, status: ToolCallStatus) {`

> 记录一次调用的终态。

### 原 L378 · 文档注释
关联代码：`const RESERVE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);`

> 冲突等待的上限；超过仍冲突则放弃，避免占位泄漏时永久挂起。

### 原 L381 · 文档注释
关联代码：`fn try_reserve(`

> 在同一临界区里判冲突 + 登记；冲突时返回 `false`，不等待。

### 原 L397 · 文档注释
关联代码：`async fn reserve_or_wait(`

> 占位；与在途调用冲突时等待其结束（或超时）。返回 `false` 表示放弃。

### 原 L409 · 行注释
关联代码：`let notified = released.notified();`

> 先登记等待者再检查，避免检查与等待之间的唤醒丢失。

### 原 L422 · 文档注释
关联代码：`pub struct InvalidCallHook;`

> 参数畸形时带反馈重试的 hook。
> Rig 默认会在参数不是 JSON 对象时直接失败整轮；对模型来说这是可修复的
> 错误，应当把「哪里不对、应该怎么发」回灌给它，并允许有限次重试。

### 原 L443 · 文档注释
关联代码：`fn build_invalid_call_feedback(event: &InvalidToolCallContext) -> String {`

> 把 Rig 的诊断整理成模型能直接照做的反馈。

### 原 L499 · 文档注释
关联代码：`fn malformed_event() -> InvalidToolCallContext {`

> 通过 serde 构造 Rig 的诊断结构（它标了 non_exhaustive，不能直接写字面量）。

### 原 L568 · 行注释
关联代码：`state.record("call_1", ToolCallStatus::Rejected);`

> dispatch 阶段先判定「用户拒绝」，outcome 不应把它改写成普通失败。

## `crates/llm/src/util.rs`

### 原 L1 · 模块文档
关联代码：`pub fn extract_json(input: &str) -> String {`

> 处理 LLM 响应的工具函数。

### 原 L3 · 文档注释
关联代码：`pub fn extract_json(input: &str) -> String {`

> 从 LLM 响应字符串中提取 JSON。
> LLM 经常把 JSON 包在 markdown 代码围栏里。本函数剥掉围栏返回裸 JSON；没有
> 围栏时退化为 `{ … }` 的启发式扫描。
> # 处理顺序
> 1. ```json … ```  — 显式 JSON 代码围栏
> 2. ``` … ```      — 通用代码围栏
> 3. `{ … }`        — 文本中第一个 `{` 到最后一个 `}`
> 4. 整段输入（兜底）

### 原 L17 · 行注释
关联代码：`let mut generic_fence: Option<String> = None;`

> 只遍历每个围栏块一次。```json 优先；否则保留第一个非空的通用围栏。
> 空围栏会被跳过，避免一个孤立的 ```json\n``` 掩盖后面可用的块。

### 原 L41 · 行注释
关联代码：`let consumed = start + 3 + (after_open.len() - after_line.len()) + end + 3;`

> 从闭合围栏之后继续扫描。

### 原 L50 · 行注释
关联代码：`if let Some(start) = trimmed.find(['{', '[']) {`

> 寻找裸 JSON —— 第一个 '{' / '[' 到最后一个 '}' / ']'

### 原 L59 · 行注释
关联代码：`trimmed.to_string()`

> 兜底：返回清理后的整段输入

### 原 L99 · 行注释
关联代码：`let input = "'''json\n'''\n{\"fallback\": true}";`

> 空的 ```json 块 —— 应跳到裸对象启发式

### 原 L113 · 行注释
关联代码：`let input = "'''rust\nfn main() {}\n'''";`

> info 字符串不得泄漏进提取结果。
