# Visual baseline · Electron 0.1.0

**Reference only.** These macOS captures document the original desktop before the proposed Tauri port. The [target design system](ui-ux.md) describes the candidate. A matching screenshot is one part of acceptance. Keyboard navigation, focus restoration, announcements and permission checks need their own tests.

## Original screens

[Open all 14 original PNGs in the offline handbook](walkthrough.html#screens). Select a state and appearance, then open the full-size view or save the original image. The guide theme is independent of the captured appearance.

| State | Compare at native size | Original PNG files |
| --- | --- | --- |
| Welcome | Sidebar width, orbit, project selector, composer baseline and initial focus | [Light](baselines/electron-0.1.0/start-light.png) · [Dark](baselines/electron-0.1.0/start-dark.png) |
| Team limits | Modal position, labels, selected mode, sliders and controls | [Light](baselines/electron-0.1.0/limits-light.png) · [Dark](baselines/electron-0.1.0/limits-dark.png) |
| Department mention | Collapsed Publishing group, member status, draft and send affordance | [Light](baselines/electron-0.1.0/team-light.png) · [Dark](baselines/electron-0.1.0/team-dark.png) |
| Question | Chosen option, custom answer, Skip and Send | [Light](baselines/electron-0.1.0/question-light.png) · [Dark](baselines/electron-0.1.0/question-dark.png) |
| Activity | Participant order, action summary, expanded details and the waiting state | [Light](baselines/electron-0.1.0/activity-light.png) · [Dark](baselines/electron-0.1.0/activity-dark.png) |
| Approval | Actor, copy destination, command disclosure and Deny focus ring | [Light](baselines/electron-0.1.0/approval-light.png) · [Dark](baselines/electron-0.1.0/approval-dark.png) |
| Compact approval | Closed drawer button, readable paths and action visibility at 660 × 480 and 125% zoom | [Light](baselines/electron-0.1.0/compact-light.png) · [Dark](baselines/electron-0.1.0/compact-dark.png) |

The versioned [checksum manifest](baselines/electron-0.1.0/SHA256SUMS) identifies the original PNG files. Use the images themselves for visual comparisons. Both compact captures show a closed drawer. Test opening it, closing it with Escape and restoring focus interactively.

## Reproduce the reference state

These captures use a disposable Northstar project, the [archived Electron smoke fixture](electron-0.1.0.md#reproduce-the-baseline) (`ui-smoke.cjs`), a simulated Codex connection and synthetic model names. The capture run used a short approval reason and a named project. No command in the screenshot is a live request. The PNGs contain the rendered web content, excluding OS window decoration. The stored desktop images are 1180 × 787 px. The compact images are 660 × 480 px. The capture run used a device scale factor of one.

1. Select the matching fixture, theme, content viewport, zoom, fonts and display scale. Match the available web content rectangle separately from the outer window size.
2. Wait for fonts, layout and focus to settle. Freeze the same animation phase on both builds or mask only the moving parts. Substitute predictable data for nondeterministic labels. Record any mask and its reason.
3. Save a candidate PNG at source resolution. Compare dimensions first. Align the images without stretching or resampling. Use an overlay and an absolute pixel difference map. Keep both originals with the diff and platform metadata.
4. Review layout, text wrapping, colors, icons, focus rings and clipped actions separately. Identify antialiasing and font rasterization differences on the target operating system. Require a reviewed reason for every intentional change. Do not mask a missing control, permission detail or text overflow.
5. Keep references immutable by version. A new accepted design gets a new reference set. The macOS captures cannot certify Linux rendering. Establish separate Linux references before sign-off.

## Acceptance record

For each state record the reference version, candidate build, platform, webview version, theme, viewport, zoom, device scale, changed regions, reason, reviewer and disposition. Require a fresh capture after a correction. The images here establish the starting point. No candidate build has been certified.
