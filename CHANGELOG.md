# Changelog

All notable changes are documented here. This project follows Semantic Versioning.

## [Unreleased]

## [0.10.7] - 2026-12-26

- Check Apple Silicon support during in-app updates with Core Foundation so users do not need developer tools. Reject checksum records naming another ZIP.
- Clean up temporary downloads after failed updates. Preserve backups on failed restoration and explain how to start a restored app if its restart fails.
- Check the ZIP layout and limits before extraction. Verify both uploaded files against GitHub's SHA-256 digests before publishing.
- Pin GitHub Actions to reviewed commits and check for updates weekly with Dependabot.

## [0.10.6] - 2026-12-22

- Use native Kana activation when switching to Google Japanese Input or Mozc, avoiding the background input-source selection that can leave the focused IME in direct input.
- Allow repeated right Command taps to reselect English and activate Japanese again when Japanese is already shown. Preserve the Kana quiet period and cancel the retry on typing, clicks or other shortcuts.

## [0.10.5] - 2026-11-27

- Reactivate Japanese input on a right Command tap when macOS already shows Japanese but the focused IME is still typing Roman text.
- Keep a minimum interval between observed Kana events and cmd-kana's recovery events across clicks, selection changes, and event monitoring restarts.

## [0.10.4] - 2026-11-20

- Select the Japanese input source directly on a right Command tap to avoid triggering Kana reconversion.
- Verify the text and selection range before replacing a word through Accessibility.

## [0.10.3] - 2026-11-19

- Pause input recording after caret movement or text selection during composition. Resume at the next input boundary.
- Avoid simulated deletion when Accessibility cannot replace text, including when a selection is active.

## [0.10.2] - 2026-11-16

- Shortened the Settings/menu link label to "GitHub" and changed its destination to the repository top page.

## [0.10.1] - 2026-11-15

- Added a "Download source (GitHub)" button in Settings and a matching menu-bar item that open the latest GitHub Release in the default browser.
- Show the download URL when the default browser cannot be opened.

## [0.10.0] - 2026-11-13

- Added on-demand GitHub Releases checks and in-app download, verification, replacement, and restart.
- Preserve the previous app until the updated app finishes launching; roll back failed installations or launches.
- Renamed the existing restart action to distinguish it from downloading an update.
- Added download, installation, privacy, license, and uninstall guidance.
- Added a free, unnotarized GitHub Release flow, with optional Developer ID/notarization tooling for future use.
- Corrected the updater's Apple Silicon executable check and added a native regression test.

## [0.9.3] - 2026-11-12

- Corrected replacement lengths for small kana, extended romaji syllables, alphabetic symbol shortcuts, and consecutive `nn` pairs.
- Cancel replacement after Delete or history overflow rather than guessing the remaining IME composition or truncating a syllable.
- Track both held Command keys and suppress Command-click and modifier-only chords without leaving the next tap stuck.
- Avoid recording known English-mode input as a Japanese replacement candidate, and discard state when event monitoring is interrupted.
- Added Linux input checks and repeated conversion/timing regression coverage.
- Delegate Google Japanese Input/Mozc double taps to native Eisu conversion instead of deleting IME-owned marked text; preserve the original provider across the first Eisu switch and handle the 500–550 ms timing gap.
- Skip guessed deletion lengths for Shift-dependent input on the non-Google path. Google-specific `nn` and invalid-prefix behavior is handled by the IME itself.
- Added 2,196 recorded live Mozc composition fixtures and a reproducible engine check covering raw commits and 63 Shift/input-mode combinations.
- macOS Google Japanese Input source detection and native event delivery still require the manual integration checks in `docs/GOOGLE_IME_TESTING.md`; Linux engine checks do not establish those results.

## [0.9.2] - 2026-08-27

- Prevented rapid right Command taps from sending duplicate Kana events that could reopen IME conversion.
- Clear recorded conversion history after a right Command switch, conversion confirmation, punctuation, or new typing after an English switch.
- Prevented stale input history from expanding a later left double-tap replacement to older text left of the cursor.

## [0.9.1] - 2026-08-13

- Removed Input Monitoring and Accessibility status rows from the menu-bar menu; permission details remain available in Settings.

## [0.9.0] - 2026-08-13

- Keep the settings UI running when permissions are missing and automatically retry event monitoring after permission changes.
- Prevent duplicate cmd-kana processes with a per-user process lock.
- Added in-app troubleshooting guidance for resetting Input Monitoring and Accessibility permissions.

## [0.8.0] - 2026-08-13

- Added a settings toggle to launch cmd-kana automatically at login on macOS 13 and later.
- Show the actual macOS login-item authorization state instead of storing a duplicate preference.
- Launch silently in the menu bar when macOS starts the app as a login item.
- Corrected the declared minimum system version to macOS 11.0 to match the arm64 binary.

## [0.7.2] - 2026-08-13

- Added an Update button to the settings window so the app can restart while its menu-bar item is hidden.

## [0.7.1] - 2026-08-13

- Fixed left double-tap conversion for mixed full-width Latin and Kana output such as `ｋふぁ`.
- Added automated macOS CI, release-candidate archives, checksums, and release documentation.
- Expanded input-state and romaji edge-case tests.

## [0.7.0] - 2026-08-13

- Added a native settings window with menu-bar visibility and permission status.
- Added shortcuts to the relevant macOS privacy settings.
- Preserved the tested Command-key input behavior from 0.6.0.

## [0.6.0] - 2026-08-13

- Replaced the previous word directly through the Accessibility API where supported.
- Kept a fast event-based fallback for unsupported controls.
- Added exact physical-key-to-romaji tests.

## [0.5.0] - 2026-08-13

- Switched to native virtual Eisu and Kana key events.
- Removed Carbon input-source selection and persistence logic.

## [0.1.0] - 2026-08-13

- Initial left/right Command input switching implementation.
