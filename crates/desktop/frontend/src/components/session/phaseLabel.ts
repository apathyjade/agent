/**
 * 流式阶段到中文文案的映射。
 *
 * 未知阶段回落到通用文案，避免前端升级滞后时显示原始英文或空白。
 */
const PHASE_LABELS: Record<string, string> = {
  classifying: '正在分析意图...',
  building_context: '正在构建上下文...',
  thinking: '正在思考...',
  deep_think: '深度思考...',
  planning: '规划中...',
  verifying: '验证结果...',
  executing_tool: '正在执行工具...',
  waiting_confirmation: '等待确认工具调用...',
  processing_result: '正在处理结果...',
  completed: '完成',
  incomplete: '未完成',
};

/** 返回阶段的展示文案；未登记阶段回落为「处理中...」。 */
export function phaseLabel(phase: string | null | undefined): string {
  if (!phase) return '处理中...';
  return PHASE_LABELS[phase] ?? '处理中...';
}
