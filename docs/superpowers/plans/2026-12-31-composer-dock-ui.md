# Composer Dock UI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Unify the welcome and chat composer into one dock card with a compact toolbar, moving the welcome anchor-branch controls into a toolbar trigger and popover.

**Architecture:** `ChatInput` renders the single dock card and accepts optional `toolbarStart` and `notice` slots. `WelcomePage` supplies the anchor-branch trigger/popover and blocking notices; `TaskModeSwitch` and model select share consistent compact styling.

**Tech Stack:** React 19, TypeScript, TailwindCSS, antd Select/Popover, Vitest + Testing Library.

**Spec:** `docs/superpowers/specs/2026-12-31-composer-dock-ui-design.md`

## Global Constraints

- No code comments anywhere.
- Do not change RPC payloads, store actions, or business behavior.
- Keep existing accessible labels (`发送`, `锚点分支`) and existing user-facing error/hint text.
- No new dependencies.

## Review Focus

- Popover content is unmounted while closed; selecting or creating a remote branch must keep the panel usable and select the new branch.
- Sentence-case broken states (detached, no local branches, fetch failure) must remain visible or reachable without trapping the user.
- Disabled send state must still allow the Git-init retry path when Git is uninitialized.

---

### Task 1: ChatInput dock card and toolbar slots

**Files:**
- Modify: `crates/desktop/frontend/src/components/session/ChatInput.tsx`
- Modify: `crates/desktop/frontend/src/components/session/__tests__/ChatInput.test.tsx`

**Interfaces:**
- Produces: `ChatInput({ onSend, disabled, placeholder, toolbarStart, notice }: ChatInputProps)`

- [ ] Add a test asserting `toolbarStart` content renders inside the dock and send still works.
- [ ] Restructure `ChatInput` to one rounded card with input row, optional notice, and footer toolbar containing `toolbarStart`, `TaskModeSwitch`, model select, and send button.
- [ ] Style model select as a compact bordered control with `aria-label="模型"` and replace deprecated `dropdownStyle`.
- [ ] Run `cargo make ui-test-one src/components/session/__tests__/ChatInput.test.tsx`.

### Task 2: TaskModeSwitch compact segmented style

**Files:**
- Modify: `crates/desktop/frontend/src/components/session/TaskModeSwitch.tsx`

- [ ] Restyle container and buttons to consistent compact pill sizing while preserving active class `bg-purple-50` expected by `TaskPanel.test.tsx`.
- [ ] Run `cargo make ui-test-one src/components/session/__tests__/TaskPanel.test.tsx`.

### Task 3: WelcomePage anchor trigger/popover

**Files:**
- Modify: `crates/desktop/frontend/src/components/common/WelcomePage.tsx`
- Modify: `crates/desktop/frontend/src/components/common/__tests__/WelcomePage.test.tsx`

**Interfaces:**
- Consumes: `ChatInput` `toolbarStart`/`notice`; existing anchor store actions.

- [ ] Update tests to open the anchor popover via the trigger before interacting with select/sync/remote/fast-forward controls; keep hint assertions and add a test that panel is closed by default.
- [ ] Replace the large anchor panel with a toolbar trigger button (GitBranch icon + branch/status) and a Popover containing select, sync, local ahead/behind rows, remote branch list, and no-remote hint.
- [ ] Pass blocking notices (`未初始化`, no local branches, missing anchor, branch error) through `ChatInput` `notice`.
- [ ] Run `cargo make ui-test-one src/components/common/__tests__/WelcomePage.test.tsx`.

### Task 4: Verification and docs

- [ ] Update `openspec/changes/composer-dock-ui/tasks.md` checkboxes and card status.
- [ ] Run `cargo make ui-test`, `cargo make ui-typecheck`, `cargo make ui-lint`, `cargo make ci`, `cargo make docs-check`.
