import { test, expect } from '@playwright/test';

test.describe('Agent App', () => {
  test('app loads and shows the sidebar', async ({ page }) => {
    await page.goto('/');
    await expect(page.locator('aside')).toBeVisible();
  });

  test('dark mode toggle works', async ({ page }) => {
    await page.goto('/');
    const toggle = page.locator('button[aria-label*="dark" i], button[aria-label*="theme" i]');
    if (await toggle.count() > 0) {
      await toggle.click();
      await expect(page.locator('html')).toHaveClass(/dark/);
    }
  });

  test('settings modal can be opened', async ({ page }) => {
    await page.goto('/');
    const settingsBtn = page.locator('button[aria-label*="setting" i], svg.lucide-settings').first();
    if (await settingsBtn.count() > 0) {
      await settingsBtn.click();
      await expect(page.locator('[role="dialog"], .fixed.inset-0')).toBeVisible({ timeout: 3000 });
    }
  });
});
