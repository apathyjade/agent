import { describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';

import { ClarifyPrompt } from '../ClarifyPrompt';

describe('ClarifyPrompt', () => {
  it('展示问题与轮次', () => {
    render(<ClarifyPrompt question="要改哪个模块？" round={1} max_rounds={3} />);

    expect(screen.getByText('要改哪个模块？')).toBeTruthy();
    expect(screen.getByTestId('clarify-round').textContent).toContain('第 1/3 轮澄清');
  });

  it('点击关闭时回调', () => {
    const onDismiss = vi.fn();
    render(
      <ClarifyPrompt question="要改哪个模块？" round={2} max_rounds={3} onDismiss={onDismiss} />,
    );

    fireEvent.click(screen.getByLabelText('关闭澄清提示'));

    expect(onDismiss).toHaveBeenCalledTimes(1);
  });
});
