# Accessibility

Sunny is a keyboard-first launcher for Windows 10 and 11. Accessibility matters because a launcher is the fastest path to everything else on the PC; nobody should be blocked by a mouse-only step or unreadable contrast. This document covers our priorities, what we ask of contributors, and how to report barriers.

## Priorities

- **Keyboard first.** Every action is reachable from the keyboard; shortcuts are listed in Settings → Shortcuts.
- **Readable UI.** Both light and dark themes use theme variables with sufficient contrast, and text stays opaque over the desktop backdrop.
- **Windows platform support.** We follow Windows 10/11 conventions and supported text scaling where WebView2 allows it.

We do not yet claim WCAG conformance; no formal evaluation has been completed.

## Contributor expectations

- Keep new controls keyboard reachable and give them accessible names (aria-label, labels for inputs).
- Keep text and icons legible in both themes; never hardcode a colour in CSS, add a variable.
- Use textContent (or escapeHtml) for untrusted text so assistive technology sees the right content.
- Run the frontend behavior tests and check the Settings window in both themes.

## Reporting barriers

Open an issue with the bug report template at .github/ISSUE_TEMPLATE/bug_report.md and describe the barrier, the steps to reproduce, your Windows build, and any assistive technology in use. Security-sensitive reports go to the address in SECURITY.md.
