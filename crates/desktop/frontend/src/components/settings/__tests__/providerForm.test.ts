import { describe, expect, it } from 'vitest';
import { headerRowsToMap, isValidProviderId } from '../providerForm';

describe('providerForm', () => {
  it('validates provider ids', () => {
    expect(isValidProviderId('my-gateway_1')).toBe(true);
    expect(isValidProviderId('My GW')).toBe(false);
    expect(isValidProviderId('-a')).toBe(false);
    expect(isValidProviderId('a'.repeat(65))).toBe(false);
  });
  it('converts header rows dropping blanks', () => {
    expect(
      headerRowsToMap([
        { key: ' X-Org ', value: 'team' },
        { key: '  ', value: 'ignored' },
        { key: 'X-B', value: '' },
      ]),
    ).toEqual({ 'X-Org': 'team', 'X-B': '' });
  });
});
