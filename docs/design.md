# VoiceCraft — interface design (v0.1 redesign, 2026-11-28)

Direction asked by the owner: **fun, warm and confident**, in the spirit of modern voice-app art direction (warm cream canvas, near-black ink, pastel accents, an elegant serif for display text with italic emphasis, a friendly rounded sans for everything else, very rounded shapes, pill buttons). Everything here is original to VoiceCraft: no assets, text or code from other products. This document replaces the earlier "calm paper" rules (no gradients / no animations / no decorative elements): light motion and colourful touches are now welcome when they help.

## Typography
- **Display**: Instrument Serif (regular + italic). Page titles 40 px, section titles 26 px, hero text 34–44 px. Titles mix regular and *italic*: the last word or phrase is set in italic (e.g. "Bonjour, *on dicte ?*", "Vos *réunions*", "Réglages"). Never bold.
- **Text**: DM Sans 400 / 500 / 600 / 700. Body 15 px, small 13 px, labels 13 px 600 uppercase-free, buttons 15 px 600.
- Inter is removed.

## Colour tokens
| Token | Light | Dark | Use |
|---|---|---|---|
| canvas | #FFFCEE | #141218 | window background |
| surface | #FFFFFF | #1F1C25 | cards, inputs |
| surface_alt | #F5EFD9 | #2A2632 | sidebar, segmented controls, subtle fills |
| ink | #1B1A17 | #F7F3E6 | main text, primary buttons fill |
| on_ink | #FFFCEE | #141218 | text on ink fills |
| muted | #6F695C | #A8A2B3 | secondary text |
| line | #1B1A17 at 14 % | #FFFFFF at 14 % | borders, dividers |
| violet | #7C4DFF | #A98BFF | brand accent (links, focus ring, toggles on, progress, selected tab underline) |
| lilac | #EADCFF | #3B3052 | hero card, selected nav pill background in dark, tags |
| pink | #FFD3F1 | #4A2D45 | stat tile, tags |
| coral | #FF7350 | #FF8C6E | recording dot, destructive buttons, "live" badges |
| sun | #FFD27A | #4D3F22 | stat tile, warnings background |
| mint | #CFF2DA | #213D2E | success background, "allowed" badges |
| danger_text | #B42318 | #FF9B8A | error text |

## Shapes
- Cards: radius 24, 1 px `line` border, no shadow in light; 1 px border in dark. Padding 20–24.
- Buttons are **pills** (radius = height / 2), height 40 (36 small). Primary = ink fill + on_ink text. Secondary = surface fill + 1.5 px ink border. Ghost = no border, ink text, surface_alt on hover. Destructive = coral fill + ink text.
- Inputs: radius 14, height 40, surface fill, 1 px line border, violet 2 px focus ring.
- Segmented controls / tab bars: a surface_alt pill track; the selected segment is an ink pill with on_ink text.
- Toggles (checkbox replacement where it is an on/off setting): pill switch 40×24, violet when on.
- Tags / badges: small pills (height 24) with a pastel fill (mint = allowed / done, sun = waiting, coral = live / recording, lilac = info).
- Keycaps: shortcut keys drawn as small rounded rectangles (radius 8, surface fill, 1 px line border, 2 px bottom border) with the key symbol inside — used wherever the shortcut is shown.

## Layout
- Sidebar 220 px on surface_alt, with at the top the app icon (32 px, `assets/app-icon-128.png`) and "VoiceCraft" in Instrument Serif 24. Navigation items are pills; the selected one is ink with on_ink text. A small footer in the sidebar shows the model state as a tag (e.g. mint "Prêt").
- Content column max 760 px, generous spacing (24/32).

## Motion (subtle, always under 200 ms, never blocking)
- Hover on buttons / nav items / cards: background colour eases in (egui `animate_bool_with_time`, 0.12 s).
- Toggles slide their knob (0.15 s).
- Section changes: no animation (keep it instant and stable).
- Live elements may pulse gently (recording dot, opacity 0.5–1, 1.2 s period).

## Screens
- **Home**: serif greeting with italic emphasis; a **hero card** (lilac background, radius 28) with the big line "Maintenez *⌥ Espace* et parlez." where the shortcut is rendered as keycaps, and a short subline; to its right or below, the model state tag. Then three **stat tiles** (pink, sun, mint): words dictated this week, number of dictations this week, minutes saved (words ÷ 40 wpm typing − speaking time). Then "Dictées récentes" as cards with a copy pill button. Permission problems appear as a sun-coloured banner card with the fix buttons.
- **Meetings, History, Vocabulary, Settings, Onboarding, meeting panel**: same tokens and components; titles in serif with an italic word; lists as cards; multi-select bars as a floating ink pill at the bottom of the list ("3 sélectionnées · Fusionner · Supprimer").
- **Onboarding**: one big serif title per step with italic emphasis, a step indicator made of three small pills (violet = current), friendly copy, large primary buttons.

## Icons (v0.2)
- Line icons drawn in code on a 24 px grid, stroke 1.75 (scaled), rounded ends, tinted with the text colour of the control. 18 px in the sidebar and regular buttons, 16 px in small buttons, placed before the label with an 8 px gap. Never decorative: only where they name an action or a section.
