import { describe, expect, it } from 'vitest';
import { phaseLabel } from '../phaseLabel';

describe('phaseLabel', () => {
  it('已登记阶段返回中文文案', () => {
    expect(phaseLabel('planning')).toBe('规划中...');
    expect(phaseLabel('deep_think')).toBe('深度思考...');
    expect(phaseLabel('verifying')).toBe('验证结果...');
  });

  it('未知阶段回落为通用文案', () => {
    expect(phaseLabel('some_future_phase')).toBe('处理中...');
    expect(phaseLabel(null)).toBe('处理中...');
    expect(phaseLabel(undefined)).toBe('处理中...');
  });
});
