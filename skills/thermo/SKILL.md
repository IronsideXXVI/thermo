---
name: thermo
description: Read and control the user's Google Nest thermostat with the thermo command. Use when they ask how warm or humid it is at home, whether the heating or cooling is running, or to change the temperature, switch between heat, cool, auto and off, turn Eco on or off, or run the fan. Triggers include thermostat, Nest, heating, AC, "it's cold in here", "turn it up", "set it to 72". Not for the weather, or for computer temperatures and fans.
---

# Thermo

`thermo` controls real heating and cooling in the user's home. Run it with a command: plain `thermo` opens a window.

```bash
thermo status --json          # every thermostat
thermo set 72                 # one temperature, in Heat or Cool
thermo set 68 75              # lowest and highest, in Auto
thermo mode heat              # heat, cool, auto or off
thermo eco on                 # or off
thermo fan 30m                # 1m to 12h, or off
```

- Add `--json` to any of these for output to parse.
- Add `--thermostat "Upstairs"` to choose one. Changes need it when there are several.
- Temperatures are in the user's own unit. Add `F` or `C` to be sure: `thermo set 21.5C`. The range is 50 to 90°F, or 10 to 32°C.
- `--demo` uses simulated thermostats, for trying a command without touching the real one.

## Rules

- **Change only what the user asked for, when they ask.** A question gets `status`, not a change. "It's cold in here" is a reason to offer a change, or to make a small one if they've told you to handle it.
- **Read first.** `status` tells you the mode, the current target and which modes exist. For "warmer" or "turn it down", work out the new target from the current one; 2°F or 1°C is a good step.
- **Ask before turning the thermostat off**, unless they said to. In cold weather that can freeze pipes. Ask, too, before switching mode or leaving Eco if they only gave a temperature.
- **Say what you did**, with the thermostat and the new setting.
- **Never look for the credentials.** Thermo keeps them in the system keyring and uses them itself.

## Reading the output

`status --json`:

```json
{
  "age_secs": 0,
  "thermostats": [
    {
      "name": "Living Room", "id": "…", "online": true, "unit": "F",
      "temperature": 70.0, "humidity": 44.0,
      "mode": "heat", "modes": ["heat", "cool", "auto", "off"],
      "target": { "heat": 72.0 }, "eco": false,
      "running": "heating",
      "fan": { "on": false, "ends_at": null }
    }
  ]
}
```

- `running` is `heating`, `cooling` or `idle`.
- `target` has `heat`, `cool` or both, depending on the mode, and is `null` when it's off. In Eco it's the Eco range.
- `fan` is `null` when the thermostat can't run the fan by itself.

A change prints `{ "changed": true, "thermostat": { … } }`. `changed` is `false` if it was already set that way, so repeating a command is harmless. `running` is left out, as the equipment takes a moment to respond.

## Limits

Google allows only a few requests a minute, shared with the Thermo window. Thermo counts them for you:

- A command may pause for up to a minute before it answers. Let it finish; give it at least 90 seconds, and don't start it again.
- Work out the final setting and send that once, instead of stepping towards it.
- Don't poll. A room takes many minutes to change, so check again only if asked.
- `status` may return a reading up to a minute old; `age_secs` says how old.

## When it fails

It exits with 1 and explains on stderr; with `--json`, as `{ "error": { "code", "message", "retry_after_secs" } }`. Wrong arguments exit with 2.

| `code` | What to do |
| :--- | :--- |
| `signed_out`, `keyring` | Only the user can fix this. Ask them to open Thermo and sign in, or to unlock their keyring. |
| `rate_limited` | Tell the user, or wait `retry_after_secs` and try once more. |
| `network` | A change may or may not have been made. Check with `status` before trying again. |
| `eco_on` | Ask whether to leave Eco, then `thermo eco off` and set the temperature. |
| `mode_off` | Ask which mode they want. |
| `needs_range`, `needs_one`, `range_too_narrow`, `out_of_range` | Correct the temperatures. The message says how. |
| `which_thermostat`, `not_found` | Choose one of the names in the message, or ask. |
| `offline`, `unsupported`, others | Tell the user what the message says. |
