---
name: "iKuaiGroupSwitch Design System V2"
description: "Minimal warm healing mobile-first design system with Morning Mist Cream light mode and Sleep-Aid Midnight Navy dark mode."
---

# iKuaiGroupSwitch — Design System V2 (Minimal Warm Healing · Mobile-First)

> **Product**: `iKuaiGroupSwitch` (`iKuai 分组开关`) — a serene, tactile **mobile-first native utility** (Android `390×844` primary, macOS `1020×720` calm companion window secondary), built with **Rust + CPUI (`0.4.3`)**.
> **Anti-web principle**: NEVER design this like a web admin panel, SaaS dashboard, or multi-column data table. Design it like a beloved native mobile utility (think quiet wellness / sleep / Apple Home–level serenity) with generous negative space, floating organic cards, and effortless one-thumb control.
> **Rendering feasibility (`cpui`)**: Achieve depth with solid/soft radial tonal layers, concentric alpha circles for the breathing orb, `28px` squircle/organic corners, subtle rim highlights, and gentle ambient shadows — no complex WebGL, noisy glassmorphism, or dense chrome.

---

## 1. Aesthetic Pillars (极简温润治愈美学)

1. **Warm Morning Mist & Midnight Sleep-Aid Parity**
   - Light Mode (`晨雾奶白`): `#F6F4EF` canvas — warm, paper-soft, never sterile hospital white.
   - Dark Mode (`深夜助眠深蓝黑`): `#0D111A` canvas — calm twilight navy-black, zero eye strain at night.
2. **Organic Large Radii (`28px`)**
   - Primary hero cards, grouped sheets, modal drawers, and floating bottom dock use **`28px`** generous organic corners; controls, filter chips, inputs, and switches use full capsules (`9999px`).
3. **Silky Gradient Breathing Orb (丝滑渐变呼吸光球)**
   - The quiet emotional centerpiece reflecting forwarding state in real time:
     - **Active (`分流中`)**: soft, luminous multi-stop radial gradient orb with delicate diffused outer halo (sage mint + morning mist blue + warm pearl in Light; muted aurora teal + twilight indigo + moonlight core in Dark).
     - **Paused (`全直连`)**: hushed, resting pearl/slate orb without bright saturation.
4. **Minimalist Large Tabular Numerals (`tabular-nums`)**
   - Calm, generous sans-serif numerals (`48px–56px`, weight `300–500`, `tabular-nums`) anchor the orb and KPI readouts without visual clutter.
5. **Delicate Micro-Skeuomorphic Tactile Controls (细腻微拟物触感按钮)**
   - Soft physical affordance, never heavy retro bevels:
     - Raised capsule/circle buttons: subtle vertical micro-gradient + `1px` crisp top inner highlight + whisper-soft warm/dark ambient drop shadow.
     - Recessed switch tracks & pill wells: soft inner cavity shadow holding a plush circular pearl thumb.

---

## 2. Color Tokens

### Light Mode — 柔和晨雾奶白
| Token | Value | Functional Role |
| :--- | :--- | :--- |
| `bg.canvas` | `#F6F4EF` | Main screen background (warm morning mist cream) |
| `bg.surface` | `#FCFBF8` | Organic `28px` cards and grouped sheets |
| `bg.well` | `#EDE9E0` | Recessed pill tracks, search bar well, switch OFF track |
| `bg.button.raised` | `linear-gradient(180deg, #FFFFFF 0%, #F1EEE7 100%)` | Micro-skeuomorphic tactile button face |
| `shadow.ambient` | `0 10px 28px rgba(64, 54, 42, 0.06)` | Soft warm ambient elevation |
| `shadow.rim` | `inset 0 1px 0 rgba(255, 255, 255, 0.92)` | Top-edge light catch on cards/buttons |
| `shadow.inset` | `inset 0 2px 4px rgba(55, 46, 35, 0.08)` | Delicate pressed/recessed track depth |
| `border.hairline` | `rgba(34, 37, 42, 0.06)` | Soft whisper divider inside grouped sheets |
| `text.primary` | `#22252A` | Warm charcoal headings, device names, large numerals |
| `text.secondary` | `#6E706C` | Calm stone subtitles, IP/connection metadata |
| `text.tertiary` | `#9A9891` | Soft oat captions, offline labels, placeholders |
| `accent.sage` | `#4E8A78` | Active proxy switch ON track, primary CTA, active status dot |
| `accent.sage.soft` | `#E6F1EC` | Soft tint behind active dock pill & subtle status indicator |
| `orb.active` | `radial-gradient(circle at 38% 32%, #F9F6EE 0%, #A8D5C5 38%, #8EB6D6 72%, rgba(142,182,214,0) 100%)` | Silky breathing orb when routing active |
| `orb.paused` | `radial-gradient(circle at 38% 32%, #FAF8F4 0%, #E2DDD3 55%, rgba(226,221,211,0) 100%)` | Resting mist orb when paused |
| `status.warning` | `#C0843E` | Subtle amber-clay text for `随机 MAC` / `孤立 IP` |
| `status.warning.soft` | `#F6EDE0` | Soft warning tint |
| `status.danger` | `#C85A53` | Calm terracotta-red for errors & failed actions |
| `status.danger.soft` | `#F8E9E8` | Soft error tint |

### Dark Mode — 深夜助眠深蓝黑
| Token | Value | Functional Role |
| :--- | :--- | :--- |
| `bg.canvas` | `#0D111A` | Main screen background (sleep-aid midnight navy-black) |
| `bg.surface` | `#151B28` | Organic `28px` cards and grouped sheets |
| `bg.well` | `#090C13` | Recessed switch OFF track, filter track, input wells |
| `bg.button.raised` | `linear-gradient(180deg, #1F283B 0%, #171E2E 100%)` | Dark micro-skeuomorphic tactile button face |
| `shadow.ambient` | `0 12px 32px rgba(0, 0, 0, 0.42)` | Deep quiet elevation |
| `shadow.rim` | `inset 0 1px 0 rgba(255, 255, 255, 0.08)` | Subtle moonlight top-edge sheen |
| `shadow.inset` | `inset 0 2px 5px rgba(0, 0, 0, 0.48)` | Tactile recessed cavity depth |
| `border.hairline` | `rgba(238, 241, 246, 0.07)` | Soft hairline inside grouped sheets |
| `text.primary` | `#EEF1F6` | Soft moonlight white (never glaring `#FFFFFF`) |
| `text.secondary` | `#8F9BB0` | Calm blue-gray secondary text |
| `text.tertiary` | `#5E6B82` | Muted slate timestamps & placeholders |
| `accent.sage` | `#5EB89E` | Active proxy switch ON track, primary CTA, status dot |
| `accent.sage.soft` | `#152E2A` | Soft twilight teal tint for active dock pill |
| `orb.active` | `radial-gradient(circle at 38% 32%, #D5F0EA 0%, #4FA397 38%, #4C69AD 70%, rgba(13,17,26,0) 100%)` | Serene bioluminescent breathing orb |
| `orb.paused` | `radial-gradient(circle at 38% 32%, #3A465C 0%, #1E2638 58%, rgba(13,17,26,0) 100%)` | Resting night orb when paused |
| `status.warning` | `#E0A864` | Warm amber hint for `随机 MAC` / `孤立 IP` |
| `status.warning.soft` | `#2B2316` | Soft warning tint |
| `status.danger` | `#E0746E` | Calm muted coral for errors |
| `status.danger.soft` | `#2E191B` | Soft error tint |

```yaml
colors:
  light:
    canvas: "#F6F4EF"
    surface: "#FCFBF8"
    well: "#EDE9E0"
    on-surface: "#22252A"
    on-surface-secondary: "#6E706C"
    on-surface-tertiary: "#9A9891"
    primary: "#4E8A78"
    on-primary: "#161616"
    primary-soft: "#E6F1EC"
    on-primary-soft: "#2D5E50"
    warning: "#C0843E"
    on-warning: "#1D1B18"
    warning-soft: "#F6EDE0"
    on-warning-soft: "#8A5B22"
    danger: "#C85A53"
    on-danger: "#111111"
    danger-soft: "#F8E9E8"
    on-danger-soft: "#8F3833"
  dark:
    canvas: "#0D111A"
    surface: "#151B28"
    well: "#090C13"
    on-surface: "#EEF1F6"
    on-surface-secondary: "#8F9BB0"
    on-surface-tertiary: "#5E6B82"
    primary: "#5EB89E"
    on-primary: "#0D111A"
    primary-soft: "#152E2A"
    on-primary-soft: "#7FD4BC"
    warning: "#E0A864"
    on-warning: "#0D111A"
    warning-soft: "#2B2316"
    on-warning-soft: "#E8BA7E"
    danger: "#E0746E"
    on-danger: "#0D111A"
    danger-soft: "#2E191B"
    on-danger-soft: "#EB938E"
```

---

## 3. Typography

- **Primary Font**: `-apple-system, BlinkMacSystemFont, "SF Pro Rounded", "SF Pro Display", "PingFang SC", "Noto Sans SC", system-ui, sans-serif`
- **Monospace Font (sparingly, for IPs/CIDRs/config path)**: `"SF Mono", "JetBrains Mono", ui-monospace, Menlo, monospace`
- **Tabular Numerals**: `font-variant-numeric: tabular-nums;` mandatory on hero numerals, device counts, IPs, rates, and priorities.

| Role | Size | Weight | Notes |
| :--- | :--- | :--- | :--- |
| Hero Numeral (Orb) | `52px` (mobile) / `60px` (desktop) | `300`–`400` | Tight tracking `-0.03em`, `tabular-nums` |
| Quiet App Title | `20px` | `600` | Calm, compact — never loud web branding |
| Section Label | `12px`–`13px` | `500` | Secondary stone ink above `28px` cards |
| Device Name | `15px` | `500`–`600` | Clean single line |
| Subtitle / IP / Meta | `12px`–`13px` | `400` | Concise 1 line (`192.168.1.101 · 5G`) |
| Pill / Button / Nav | `13px`–`14px` | `500` | Friendly touch targets (≥ `44px` mobile) |

Icons: inline-svg

```yaml
typography:
  hero-numeral:
    fontFamily: "Inter"
    fontSize: 52px
    fontWeight: 300
    lineHeight: 56px
    letterSpacing: -0.03em
  app-title:
    fontFamily: "Inter"
    fontSize: 20px
    fontWeight: 600
    lineHeight: 26px
    letterSpacing: -0.02em
  section-label:
    fontFamily: "Noto Sans SC"
    fontSize: 13px
    fontWeight: 500
    lineHeight: 18px
  device-name:
    fontFamily: "Noto Sans SC"
    fontSize: 15px
    fontWeight: 600
    lineHeight: 20px
  body-md:
    fontFamily: "Noto Sans SC"
    fontSize: 13px
    fontWeight: 400
    lineHeight: 18px
  label-md:
    fontFamily: "Noto Sans SC"
    fontSize: 13px
    fontWeight: 500
    lineHeight: 18px
  caption:
    fontFamily: "Noto Sans SC"
    fontSize: 12px
    fontWeight: 400
    lineHeight: 16px
  mono-sm:
    fontFamily: "JetBrains Mono"
    fontSize: 12px
    fontWeight: 400
    lineHeight: 16px
```

---

## 4. Layout Principles

### Mobile Primary (`390×844`)
- Generous `20px` outer horizontal margin on the open `#F6F4EF` / `#0D111A` canvas.
- Top utility strip: tiny app title (`iKuai`) + subtle green connection dot on left; two `40px–44px` circular micro-skeuomorphic tactile icon buttons on right (`刷新`, `月牙 / 太阳` theme switch).
- **Zero boxy clutter**: Breathing gradient orb sits freely on the warm canvas with centered large tabular numeral (`3` active proxy devices) and whisper-quiet summary line (`8 在线 · 12 总计 · Honk 192.168.1.3`), plus **one** raised tactile pill button (`暂停分流` / `启用分流`).
- Filter pills (`全部` / `在线` / `代理` / `直连`) sit in a soft recessed capsule track, paired with a calm search pill.
- Device list lives inside a soft `28px` rounded card (`bg.surface`) with spacious rows (`68px–72px`), **one calm subtitle line**, minimal whisper tags (`随机 MAC` only when true), and one plush micro-skeuomorphic toggle switch per row.
- **Floating Bottom Pill Dock** (`28px`–`9999px` capsule, `60px` height, `16px` margin from sides & bottom) with 3 gentle items: **`设备`** / **`代理组`** / **`设置`**.

### Desktop Companion Secondary (`1020×720`)
- Never stretch into a wide enterprise admin dashboard or top-bar website!
- Split calmly on the open `#F6F4EF` / `#0D111A` canvas:
  - **Left serene panel (`~360px`)**: title + dot + theme/refresh tactile circles, floating **breathing gradient orb** + large tabular numeral `3` (`台走代理`) + quiet stats + raised tactile **`暂停分流`** pill, and a soft floating capsule nav (`设备` / `代理组` / `设置`).
  - **Right spacious panel (`flex: 1`, generous padding)**: search pill + filter capsule + one `28px` rounded organic sheet for devices, proxy group members, or settings — calm, breathable, native app proportions.

```yaml
spacing:
  xs: 4px
  sm: 8px
  md: 12px
  lg: 16px
  xl: 20px
  2xl: 24px
  3xl: 32px

rounded:
  well: 20px
  organic: 28px
  full: 9999px

motion:
  breathe:
    duration: 4000ms
    delay: 0ms
    timingFunction: ease-in-out
```

---

## 5. Privacy & Copy Rules

- All visible UI text is Simplified Chinese, calm and concise.
- Use generic placeholder IPs (`https://192.168.1.1`, `192.168.1.3`, `192.168.1.101`–`192.168.1.199`) and fictional device names (`客厅 Apple TV`, `书房 MacBook Pro`, `卧室 iPhone`, `家庭 NAS`, `扫地机器人`).
- Never embed real Bearer tokens, passwords, or personal network topology.
