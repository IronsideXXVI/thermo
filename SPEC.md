# How Thermo works

The design of Thermo: which parts of Google's API it uses, the rules it follows, and how the code and interface are laid out. To install or use it, see the [README](./README.md).

---

## 1. Goals

**Thermo** is a fast, self-contained, native Linux desktop application written in **Rust** for managing a **Google Nest Thermostat** on **Omarchy** (Arch Linux + Hyprland + Wayland) via Google's official **Smart Device Management (SDM) API**.

### Hardware and environment
- **Thermostats:** Any thermostat the SDM API exposes (`sdm.devices.types.THERMOSTAT`), including homes with several.
- **Host:** Omarchy (Arch Linux, Hyprland, Wayland) with a Secret Service keyring. x86_64 and aarch64.

### Core Design Principles
1. **100% Official SDM API Support:** Implement *every* thermostat read trait and control command officially exposed by the Google SDM API—nothing unofficial, fragile, or cookie-scraped.
2. **Zero Background Bloat (Strict App Lifecycle):** No home server, no Home Assistant, no persistent `systemd` daemon. Everything (HTTP client, foreground sync loop, and ephemeral localhost OAuth callback server) runs strictly inside the `thermo` process while the window is open, and **shuts down cleanly and immediately** when the window closes.
3. **Standalone Bespoke App Aesthetic:** The application window does **not** follow the Omarchy desktop theme. It has its own dedicated, refined, Nest-inspired dark hardware UI with dynamic thermal lighting reflecting live HVAC state.
4. **Omarchy Theme-Reactive Papercraft Icon:** While the app window has its own bespoke look, its **desktop/launcher/dock icon** is a custom **Papercraft-style `.svg.tpl` Omarchy icon** that automatically changes colors whenever the user switches Omarchy themes.
5. **Testable & Verifiable Without Live Credentials:** Includes a complete **Demo / Mock Mode (`--demo`)** simulating a real Nest thermostat so UI, dial physics, Eco/Fan/Mode interactions, and tests can be built and verified end-to-end without Google credentials.

---

## 2. Functional Requirements (Official Google SDM API Coverage)

### 2.1 Supported SDM Endpoints
- **OAuth 2.0 Partner Connections Authorization URL:**
  ```text
  https://nestservices.google.com/partnerconnections/{project_id}/auth
    ?redirect_uri={redirect_uri}
    &access_type=offline
    &prompt=consent
    &client_id={client_id}
    &response_type=code
    &scope=https://www.googleapis.com/auth/sdm.service
    &state={csrf_nonce}
  ```
- **OAuth 2.0 Token Exchange & Refresh:**
  `POST https://oauth2.googleapis.com/token`
- **List Devices:**
  `GET https://smartdevicemanagement.googleapis.com/v1/enterprises/{project_id}/devices`
  Filter devices where `type == "sdm.devices.types.THERMOSTAT"`.
- **Get Single Device State:**
  `GET https://smartdevicemanagement.googleapis.com/v1/enterprises/{project_id}/devices/{device_id}`
- **Execute Device Command:**
  `POST https://smartdevicemanagement.googleapis.com/v1/enterprises/{project_id}/devices/{device_id}:executeCommand`
  Headers: `Authorization: Bearer <access_token>`, `Content-Type: application/json`.

### 2.2 Supported SDM Read Traits (Every Official Thermostat Trait)

| Trait Key | Fields | UI / Behavior Requirement |
| :--- | :--- | :--- |
| `sdm.devices.traits.Info` | `customName` | Display thermostat name (fallback to room/parent relation or `"Nest Thermostat"` if empty). |
| `sdm.devices.traits.Connectivity` | `status` (`ONLINE` \| `OFFLINE`) | Show online dot; if `OFFLINE`, display clear offline banner and disable write controls gracefully. |
| `sdm.devices.traits.Temperature` | `ambientTemperatureCelsius` | Live indoor temperature readout, formatted in device/user scale (°F or °C). |
| `sdm.devices.traits.Humidity` | `ambientHumidityPercent` | Live indoor relative humidity (`44%`) displayed cleanly near ambient temp. |
| `sdm.devices.traits.ThermostatHvac` | `status` (`OFF` \| `HEATING` \| `COOLING`) | Drives live status badge AND the dial's ambient thermal glow (warm amber for Heating, ice blue for Cooling, neutral for Off/Idle). |
| `sdm.devices.traits.Settings` | `temperatureScale` (`FAHRENHEIT` \| `CELSIUS`) | Automatically defaults display scale to match the thermostat; allow optional local display override in Settings. All SDM writes remain in Celsius. |
| `sdm.devices.traits.ThermostatMode` | `mode`, `availableModes` (`HEAT`, `COOL`, `HEATCOOL`, `OFF`) | Renders mode selector pills; only enables modes present in `availableModes`. Display `HEATCOOL` as **"Auto"** (or **"Heat • Cool"**) in the UI. |
| `sdm.devices.traits.ThermostatTemperatureSetpoint` | `heatCelsius`, `coolCelsius` | Drives target dial position(s). Single setpoint handle in `HEAT` or `COOL`; dual lower/upper handles in `HEATCOOL`. |
| `sdm.devices.traits.ThermostatEco` | `availableModes`, `mode` (`OFF` \| `MANUAL_ECO`), `heatCelsius`, `coolCelsius` | Renders Eco toggle & displays Eco low/high bounds when active. |
| `sdm.devices.traits.Fan` | `timerMode` (`ON` \| `OFF`), `timerTimeout` (RFC 3339 timestamp) | Renders Fan control & live ticking remaining countdown (`mm:ss` / `Hh Mm`). **If the `Fan` trait is absent** (e.g., HVAC has no `G` wire), disable/hide fan controls gracefully with a subtle explanation instead of erroring. |

### 2.3 Supported SDM Write Commands (Exact JSON Schemas)

All commands are `POST ...:executeCommand`:

1. **Set Mode (`HEAT`, `COOL`, `HEATCOOL`, `OFF`)**
   ```json
   {
     "command": "sdm.devices.commands.ThermostatMode.SetMode",
     "params": { "mode": "HEAT" }
   }
   ```
2. **Set Heat Setpoint (when mode is `HEAT`)**
   ```json
   {
     "command": "sdm.devices.commands.ThermostatTemperatureSetpoint.SetHeat",
     "params": { "heatCelsius": 21.0 }
   }
   ```
3. **Set Cool Setpoint (when mode is `COOL`)**
   ```json
   {
     "command": "sdm.devices.commands.ThermostatTemperatureSetpoint.SetCool",
     "params": { "coolCelsius": 23.5 }
   }
   ```
4. **Set Heat–Cool Range (when mode is `HEATCOOL` / Auto)**
   ```json
   {
     "command": "sdm.devices.commands.ThermostatTemperatureSetpoint.SetRange",
     "params": { "heatCelsius": 20.0, "coolCelsius": 23.5 }
   }
   ```
   - **Deadband Enforcement:** Nest requires a minimum spread between `heatCelsius` and `coolCelsius` (typically **1.5°C / ~3°F**). Clamp and push the opposing handle smoothly in the UI so invalid ranges are never sent.
   - **Absolute Safety Clamps:** Respect Nest's valid thermostat setpoint envelope (typically `10.0°C`–`32.0°C` / `50°F`–`90°F`).
5. **Toggle Eco Mode (`MANUAL_ECO` or `OFF`)**
   ```json
   {
     "command": "sdm.devices.commands.ThermostatEco.SetMode",
     "params": { "mode": "MANUAL_ECO" }
   }
   ```
   - **Eco Precondition Handling:** Google SDM returns `400 FAILED_PRECONDITION` if setpoint commands are sent while `ThermostatEco.mode == "MANUAL_ECO"`. When Eco is active, visually indicate Eco mode on the dial with its `heatCelsius`–`coolCelsius` safety bounds; if the user attempts to adjust temperature while in Eco, show a clear inline action (**"Exit Eco & Set Temperature"**) or smoothly exit Eco (`ThermostatEco.SetMode -> OFF`) before applying the requested setpoint (make auto-exit vs. prompt clear and predictable).
6. **Fan Timer (`ON` with duration or `OFF`)**
   ```json
   {
     "command": "sdm.devices.commands.Fan.SetTimer",
     "params": { "timerMode": "ON", "duration": "1800s" }
   }
   ```
   ```json
   {
     "command": "sdm.devices.commands.Fan.SetTimer",
     "params": { "timerMode": "OFF" }
   }
   ```
   - Offer quick duration presets: **15m** (`900s`), **30m** (`1800s`), **45m** (`2700s`), **1h** (`3600s`), **2h** (`7200s`), **4h** (`14400s`), **8h** (`28800s`), **12h** (`43200s`), plus **Stop Fan** (`OFF`).
   - Note: SDM accepts durations from `1s` to `43200s` (12 hours).

### 2.4 SDM Rate-Limit Hygiene & Sync Strategy
Google allows, per account, **10 QPM** each for `devices.executeCommand` and `devices.get` and **5 QPM** for `devices.list`; and per thermostat, across every app, **5 commands a minute and 100 an hour** ([limits](https://developers.google.com/nest/device-access/project/limits)). Thermo MUST respect these limits by design. `outbox.rs` holds the rules, with no I/O or clock of its own, and `limits.rs` the counts:
- **Wanted vs. confirmed:** For each thermostat, keep what Google last confirmed and what the user has since asked for. The screen shows the latter at once. Only the difference is sent, so `70° → 75° → 72°` emits **1 API request** and ending back at `70°` emits none.
- **Quiet window:** Send **1.5s** after the last change of any kind (temperature, mode, Eco, fan). While the knob is held, nothing is sent; if it stays still for 10s, the release is assumed lost.
- **One command at a time per thermostat,** in an order it accepts: leave Eco, then mode, then temperature, then enter Eco, then fan. A target set just before leaving its mode is sent first.
- **Budget:** At most **4 commands a minute and 90 an hour** per thermostat, and 8 a minute per account. Over budget, only the latest choice waits, and the header shows "Sending in 20s".
- **Shared between processes:** The counts live in `$XDG_RUNTIME_DIR/thermo/limits.json`, readable only by the user and locked while in use, so the window and the commands draw on one allowance (`limits.rs`). It also holds the commands' last reading, and never a credential.
- **Refusals (`429`) and lost connections:** Keep the change and retry after 15s, 30s, then every 60s, or later if Google asks. A change that can't be sent within **5 minutes** is dropped with a notice. Other errors drop the change and re-read the thermostat.
- **Foreground-Only Adaptive Sync:**
  - Immediate fetch on app launch and on manual refresh (`R` key or refresh button).
  - Post-command verification fetch ~1.5s after a command succeeds to confirm authoritative thermostat state.
  - Periodic background refresh while window is focused: default **30 seconds** (configurable in Settings between `30s` and `120s`), paused while a change is waiting.
  - Automatic and manual refreshes share a budget of **4 a minute**.
  - When window loses focus: slow down to **60 seconds**.
  - On `429 Too Many Requests`: back off 15s → 30s → 60s. Show a calm, dismissible notice only if a change is waiting or there is nothing on screen yet.
  - On `401 Unauthorized`: automatically refresh the access token once using `refresh_token` and retry the failed request transparently; only prompt re-authentication if refresh fails (`invalid_grant`).
- **Strictly Scoped Lifecycle:** All timers, HTTP clients, and the ephemeral OAuth callback server are owned by the app's Tokio runtime and tied to a `tokio_util::sync::CancellationToken`. Closing the window first sends any unsent change (3 seconds at most). If the change has to wait, a sheet asks whether to wait for it or quit without it. The app then cancels all tasks, closes any bound local TCP port, and exits cleanly with status `0`.

---

## 3. Authentication, Onboarding & Security

### 3.1 Built-In Setup Wizard (First Run & Settings)
No hand-editing config files should be required to connect a real Nest thermostat:
1. On first launch (when no credentials exist), display a polished **Welcome / Connect Nest** screen with two clear actions:
   - **Connect Google Nest (SDM API)** — opens the guided setup form.
   - **Try Demo Mode** — launches immediately with simulated thermostats so the user can explore the UI right away.
2. The guided setup form collects:
   - **Device Access Project ID** (UUID from Google Device Access Console)
   - **OAuth 2.0 Client ID** (from Google Cloud Console)
   - **OAuth 2.0 Client Secret**
   - **Local Callback Port** (default `8484`, editable; displays the exact Redirect URI `http://127.0.0.1:8484/callback` with a one-click **Copy** button to paste into Google Cloud Console)
3. Includes a collapsible **"Quick Setup Checklist"** summarizing the 5 Google setup steps (Google Cloud project → Enable Smart Device Management API → Set the consent screen to External and publish it → Create OAuth Web Client with redirect URI `http://127.0.0.1:8484/callback` → Register \$5 Device Access Console project & link OAuth Client ID).
4. **Ephemeral OAuth Flow ("Sign in with Google"):**
   - Generates a cryptographically random 32-byte URL-safe `state` nonce.
   - Binds a lightweight local HTTP server strictly on `127.0.0.1:<port>` (never `0.0.0.0`) inside the app process.
   - Opens the Google Partner Connections Manager URL in the user's default browser (`open` crate / `xdg-open`), and also provides a "Copy Auth URL" fallback button.
   - Displays a waiting spinner with a **Cancel** button (canceling shuts down the local HTTP listener immediately).
   - When Google redirects to `/callback?code=...&state=...`:
     - Verifies `state` matches the generated nonce (reject mismatches with HTTP 400).
     - Serves a clean styled HTML success page (`"Connected to Thermo — you can close this browser tab."`).
     - **Immediately shuts down the localhost HTTP listener.**
     - Exchanges `code` for `access_token` + `refresh_token`, saves secrets securely, loads thermostats, and enters the main thermostat UI.

### 3.2 Credential & Config Storage
- **Secrets (`client_secret`, `access_token`, `refresh_token`, `token_expiry`):** Stored securely in the system keyring via the **`keyring`** crate (`service = "thermo"`, using Linux Secret Service / `org.freedesktop.secrets`). Provide clear, actionable error messages if the keyring is locked/unavailable rather than silently writing plaintext secrets.
- **Non-Secret Config:** Stored at `$XDG_CONFIG_HOME/thermo/config.toml` (`~/.config/thermo/config.toml`) via atomic temp-file + rename:
  - `project_id`, `client_id`, `oauth_port`
  - `selected_device_id`
  - `temperature_unit`: `"auto"` (follow thermostat) | `"fahrenheit"` | `"celsius"`
  - `poll_interval_secs`: `30`
  - `auto_exit_eco_on_temp_adjust`: `false` (default prompt, toggleable to auto-exit)
- **Redaction Rule:** Never print tokens, auth codes, or client secrets to stdout, stderr, or tracing logs.

---

## 4. Technical Architecture (Rust)

### 4.1 Recommended Crate Stack
Use modern Rust (Edition 2024, Rust 1.90 or later):
- **GUI:** `iced = { version = "0.14", features = ["wayland", "canvas", "tokio", "svg"] }`
  - Set Wayland `application_id` to `"thermo"` via `window::settings::PlatformSpecific { application_id: "thermo".to_string(), ..Default::default() }` so Hyprland and the Omarchy dock/launcher bind the window directly to `thermo.desktop` and the Papercraft `thermo` icon!
- **Async Runtime & Cancellation:** `tokio` (`rt-multi-thread`, `macros`, `net`, `time`, `sync`, `signal`), `tokio-util` (`sync` for `CancellationToken`).
- **HTTP & Serialization:** `reqwest` (`json`, `rustls-tls` or default TLS), `serde` (`derive`), `serde_json`, `toml`, `url`, `chrono` (`serde`).
- **Auth & Security:** `keyring`, `rand`, `base64`, `open`.
- **Paths, CLI & Errors:** `directories`, `clap` (`derive`), `thiserror`, `tracing`, `tracing-subscriber`.

### 4.2 Module Structure
```text
thermo/
├── Cargo.toml
├── SPEC.md
├── README.md
├── assets/
│   ├── fonts/                  # Adwaita Sans (SIL OFL), compiled into the binary
│   ├── thermo.desktop          # XDG desktop entry template
│   ├── thermo.svg.tpl          # Source copy of Omarchy Papercraft icon template
│   └── thermo.png              # 256x256 fallback icon for Original icon pack
├── docs/                       # README images
├── packaging/
│   └── PKGBUILD                # Arch package
├── skills/
│   └── thermo/SKILL.md         # Teaches coding agents the commands
├── scripts/
│   └── install.sh              # Release build + install (or --uninstall) for the current user
└── src/
    ├── main.rs                 # Arguments, tracing, Iced launch
    ├── cli.rs                  # The commands: status, set, mode, eco, fan
    ├── skill.rs                # Installs the agent skill
    ├── config.rs               # XDG config.toml persistence + SecretStore trait & Keyring impl
    ├── domain.rs               # Thermostat, HvacState, ThermostatMode, EcoMode, FanState, TempUnit, conversions & deadband math
    ├── backend/
    │   ├── mod.rs              # Async ThermostatBackend trait (list, get, set_mode, set_heat, set_cool, set_range, set_eco, set_fan)
    │   ├── sdm.rs              # Official Google SDM API client, JSON parsing, token refresh, 429/401 handling
    │   ├── oauth.rs            # Partner Connections URL builder, ephemeral 127.0.0.1 callback server, token exchange
    │   └── mock.rs             # Realistic simulated Nest thermostat backend for --demo & automated tests
    ├── state.rs                # App state machine, sync scheduler
    ├── outbox.rs               # What to send to Google and when: quiet window, order, retries
    ├── limits.rs               # Request counts, shared between processes
    └── ui/
        ├── mod.rs
        ├── layout.rs           # Window size -> layout; the only place that knows about breakpoints
        ├── theme.rs            # Palette, type, widget styles & thermal moods
        ├── icons.rs            # Line icons
        ├── dial.rs             # The interactive dial: glow, ring and reading
        ├── controls.rs         # Mode bar, Eco and Fan tiles, notices, sheets
        ├── header.rs           # Thermostat menu, status line, refresh, shortcuts, settings
        ├── onboarding.rs       # Guided Google SDM OAuth setup wizard + Demo mode entry
        ├── settings.rs         # Preferences, account status, reconnect / sign-out
        ├── shortcuts.rs        # Keyboard shortcuts sheet (?)
        └── gallery.rs          # Test-only: draws every screen at many sizes without a window
```

### 4.3 CLI Interface
- `thermo` — Launch GUI normally (opens Setup Wizard if unconfigured, otherwise connects and loads thermostat).
- `thermo --demo` — Launch GUI backed by the simulated in-memory Nest thermostat backend (two thermostats: `"Living Room"` and `"Upstairs"`).
- `thermo --version` / `thermo --help` — Print version/help cleanly without opening a GUI window.
- `thermo status`, `set`, `mode`, `eco`, `fan` — Read or change the thermostat without a window or a display, using the window's sign-in. `--json` for programs, `--thermostat` to choose one, `--demo` for simulated ones.
  - **Same rules as the window:** a change goes through the `Outbox`, minus the quiet window, so order, "already set" and limits are the same.
  - **Always a fresh reading before a change,** of that one thermostat. `status` may reuse a reading up to a minute old when it's too soon to take another, and says how old it is.
  - **Never guesses:** with several thermostats a change must name one. A temperature out of range, too few or too many of them for the mode, or Eco being on (unless Settings allows leaving it) stops with an explanation instead of being adjusted.
  - **Waits** up to 65 seconds for a limit, then fails with how long is left. It never retries by itself.
  - **Exit status:** 0 done, 1 failed, 2 wrong arguments. Errors go to stderr. Their `code` in JSON doesn't change between versions.
- `thermo skill show | install | uninstall` — The agent skill (`skills/thermo/SKILL.md`), built into the binary. Installed in `~/.agents/skills/thermo` and linked from `~/.claude/skills` if Claude Code is there. Never replaces a different skill.

---

## 5. UI / UX Design Specification (Standalone Bespoke Aesthetic)

Thermo should feel like a **dedicated physical Nest thermostat crafted for a modern desktop**—calm, tactile, legible at a glance, and joyful to use with either mouse or keyboard.

### 5.1 Window Geometry & Layout
- **Default Size:** `440 × 680` px, minimum `200 × 200` px. Nothing may overflow or be cut off at any size a tiling window manager can produce.
- **Layout (`src/ui/layout.rs`):** One function maps the window size to a layout. The control deck sits below the dial in tall windows and beside it in wide ones, and shows full controls, icons only, or nothing as space runs out. The dial takes what is left.
- **Type:** Adwaita Sans, bundled in `assets/fonts/` so the app looks the same everywhere.
- **Visual Language (Independent of Omarchy System Theme):** near-black canvas, translucent raised surfaces, off-white text in three strengths. Colour is reserved for what the HVAC system is doing. The palette lives in `src/ui/theme.rs`.
  - **Thermal glow** behind the dial: warm orange while heating, blue while cooling, green in Eco, neutral when idle or off. It crossfades between states.

### 5.2 Top Header Bar
- **Left:** Thermostat name (a menu if there are several), then a status line that is empty when all is well: `Demo`, and `Saving…`, `Sending in 20s`, `Connecting…` or `Not connected`. Its space is always kept, so nothing moves when it appears.
- **Right:** Refresh, keyboard shortcuts and Settings, each with a tooltip.

### 5.3 The Signature Interactive Dial (`src/ui/dial.rs`)
- **270° tick ring**, open at the bottom, sized from a single radius. Smaller dials drop secondary text rather than shrinking it past legibility.
- **Room marker:** a thin white bar at the current indoor temperature.
- **Lit ticks** run from the room's temperature to the target while the system is working, or across the comfort band in `HEATCOOL`.
- **Knobs:** one in `HEAT` or `COOL`, two in `HEATCOOL` with the deadband enforced (`3°F` / `1.5°C`). Only the ring can be grabbed, so a stray click in the middle changes nothing, and a drag stops at the ends instead of jumping across the gap. Scrolling anywhere on the dial moves `1°F` or `0.5°C` per step.
- **Centre:** what is happening (`Heating to`, `In range`, `Eco is on`), the target, then `Inside 70° · 44% humidity`. In `HEATCOOL` both targets show; the bright one is the one that −, + and the arrow keys move. Click either to choose. It starts on the one nearest the room's temperature.
- **− and +** sit in the ring's gap.
- **Repainting:** iced's software renderer repaints the bounds of whatever changed, so the glow, ring and text are separate layers with exact bounds. This is what keeps a full-screen 2× window at 60fps.

### 5.4 Control Deck (Below the Dial)
1. **Mode Segmented Bar:** Four clean pill buttons: `Heat` | `Cool` | `Auto` | `Off`. Active mode gets subtle semantic highlight; modes missing from `availableModes` appear disabled with tooltip.
2. **Eco tile:** shows `Off` or the Eco range; click to toggle. Adjusting the temperature in Eco asks **Leave Eco and set 72°** or **Stay in Eco** (or leaves Eco by itself if enabled in Settings).
3. **Fan tile:** shows `Off`, the time left, or `Not wired`. Click to pick `15m`, `30m`, `45m`, `1h`, `2h`, `4h`, `8h` or `12h`, or to stop it.
4. **Notices:** one dismissible notice for network errors, rate limits or an expired sign-in. Passing information clears itself; problems stay until resolved.

### 5.5 Keyboard Shortcuts (First-Class Omarchy Ergonomics)
Disable bare single-letter shortcuts whenever a text input has focus (e.g., inside Onboarding/Settings):
- `↑` / `k` / `+` and `↓` / `j` / `-` — Warmer and cooler
- `←` / `→` — Choose the Heat or Cool target in `HEATCOOL`
- `Shift+↑` / `Shift+↓` — Adjust the Cool target in `HEATCOOL`
- `1` / `2` / `3` / `4` — `Heat` / `Cool` / `Auto` / `Off`
- `e` — Eco, `f` — Fan timer, `d` — Next thermostat, `r` — Refresh, `,` — Settings, `?` — Shortcuts
- `Tab` / `Enter` — Move through and submit the sign-in form; `Enter` also confirms leaving Eco
- `Esc` — Close or go back
- `Ctrl+Q` (or `q` when not typing) — Quit

---

## 6. Omarchy Desktop Entry & Papercraft Theme-Reactive Icon

### 6.1 Papercraft Icon Design (`thermo.svg.tpl`)
- **Icon Basename:** `thermo` (must match `Icon=thermo` in `thermo.desktop`).
- **Files:**
  1. Source copy in this repo: `assets/thermo.svg.tpl`
  2. Installed copy, laid over Omarchy's own set: `~/.config/omarchy/icons/papercraft/thermo.svg.tpl`
  3. Static fallback PNG for when the user switches to the `Original` icon pack: `assets/thermo.png` installed to `~/.local/share/icons/hicolor/256x256/apps/thermo.png` (rendered cleanly at 256×256). **Do NOT leave a static regular file at `~/.local/share/icons/hicolor/scalable/apps/thermo.svg`**, because Omarchy intentionally refuses to overwrite user-owned regular files there with its theme-reactive symlink.
- **Visual Design & Papercraft Rules:**
  - Canvas: `width="512" height="512" viewBox="0 0 512 512"` with standard outer group `<g transform="translate(256 256) scale(1.2) translate(-256 -256)">`.
  - Archetype: **Dark Rounded Device Badge (Archetype 3)**, matching the other Papercraft icons:
    - Rounded badge (`x="84" y="84" width="344" height="344" rx="74"`) with `{{ icon_shadow }}` hard drop shadow (`translate(0 10)`), `{{ icon_body }}` fill, and `{{ icon_edge }}` (`stroke-width="5"`).
    - Cut-paper Nest-inspired **270° open-bottom circular thermostat dial ring** in diagonal `url(#main)` (`{{ icon_main }}` → `{{ icon_main_end }}`) with hard `{{ icon_shadow }}` offset underneath.
    - Subtle inner dial ticks or secondary inner track in `{{ icon_ink }}` or low-opacity `url(#main)`.
    - Crisp foreground **thermostat indicator / minimal thermometer or dial needle + center dot** in `{{ icon_paper }}` with hard `{{ icon_shadow }}` underneath (clean, bold geometry that reads unmistakably at 32px dock size as well as 256px!).
  - **Zero hardcoded hex colors** inside `thermo.svg.tpl`—strictly use Omarchy's `{{ icon_* }}` tokens so it recolors cleanly on both dark and light Omarchy themes.
- **Apply & Visual Verification Checklist:**
  1. Run `omarchy icons set "$(omarchy icons current --id)"`.
  2. Verify `~/.local/share/icons/hicolor/scalable/apps/thermo.svg` is a symlink pointing to `~/.local/state/omarchy/current/icons/thermo.svg`.
  3. Render a 256×256 preview with `rsvg-convert -w 256 -h 256 ~/.local/state/omarchy/current/icons/thermo.svg -o preview.png` and **visually inspect the PNG** to confirm centering, optical weight, crisp edges, zero white fringes, and clean hard shadows. Delete `preview.png` after verification.

### 6.2 Desktop Entry (`assets/thermo.desktop`)
Install to `~/.local/share/applications/thermo.desktop`:
```ini
[Desktop Entry]
Type=Application
Name=Thermo
Comment=Control your Nest thermostat
Exec=__THERMO_BIN__
Icon=thermo
Terminal=false
Categories=Utility;
Keywords=nest;thermostat;hvac;climate;temperature;
StartupNotify=true
StartupWMClass=thermo
```
`scripts/install.sh` fills in the path; the Arch package uses `Exec=thermo`.
