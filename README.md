# Thermo

Control your Nest thermostat from the [Omarchy](https://omarchy.org) desktop. A small native app, written in Rust, that uses Google's official API.

![Thermo heating, cooling and in Eco](docs/screenshot.png)

- **One dial.** Drag it, scroll it or use the keyboard. It glows orange for heating, blue for cooling and green for Eco.
- **Everything your thermostat does.** Heat, Cool, Auto, Off, Eco, the fan timer, and homes with several thermostats.
- **Fits any tile.** From a 200px square to an ultrawide. The controls rearrange themselves to suit.
- **Private.** Thermo talks only to Google, with your own credentials, and keeps them in your system keyring. No other server, no tracking, and nothing running once you close the window.
- **Works from the terminal, too.** A few plain commands for scripts, and a skill that teaches your coding agents to use them.
- **At home on Omarchy.** Its icon follows your theme, and every action has a key.

Thermo is unofficial. It isn't made or endorsed by Google.

## Try it first

You don't need a thermostat or a Google account to look around:

```bash
thermo --demo
```

## Install

On Omarchy, or any Arch Linux desktop with Wayland:

```bash
git clone https://github.com/IronsideXXVI/thermo.git
cd thermo
./scripts/install.sh
```

This builds Thermo and adds it to your app launcher, for your user only. You need Rust 1.90 or later; on Omarchy, `omarchy install dev env rust` sets it up. The first build takes a few minutes.

- **Update:** `git pull`, then run the script again.
- **Uninstall:** `./scripts/install.sh --uninstall`

## Connect your Nest

Google has no simple sign-in for thermostats. Everyone who uses its API sets up their own access, which takes about 15 minutes and costs **$5, once, paid to Google**. Thermo walks you through it with links to each page:

1. **Create a project** in [Google Cloud](https://console.cloud.google.com/). Use the Google Account your Nest is on. It must be a personal account, not Google Workspace.
2. **Turn on** the [Smart Device Management API](https://console.cloud.google.com/apis/library/smartdevicemanagement.googleapis.com).
3. **Set up the [consent screen](https://console.cloud.google.com/auth/audience):** choose **External**, then **Publish app**. Left in "Testing", Google signs you out every 7 days.
4. **Create an [OAuth client](https://console.cloud.google.com/apis/credentials)** of type **Web application**, with this redirect address:
   ```text
   http://127.0.0.1:8484/callback
   ```
5. **Register** with [Device Access](https://console.nest.google.com/device-access/) and create a project there with that OAuth client's ID.

Then enter the Device Access project ID, the OAuth client ID and the client secret in Thermo, and choose **Sign in with Google**.

### If something goes wrong

| What you see | What to do |
| :--- | :--- |
| "Google hasn't verified this app" | That's your own project from step 3. Choose **Advanced**, then continue. |
| "Access denied" | The consent screen is still in Testing and your account isn't a test user. Publish it, or add yourself. |
| Signed out after a week | The consent screen is still in Testing. Publish it, then sign in again. |
| "redirect_uri_mismatch" | The address in step 4 must match the one Thermo shows, including the port. |
| "Sending in 20s" | Google allows only a few changes a minute. Your latest choice is saved and will be sent. |

## Keyboard shortcuts

| Key | Action |
| :--- | :--- |
| `↑` `k` `+` / `↓` `j` `-` | Warmer / cooler |
| `←` / `→` | In Auto, adjust Heat or Cool |
| `Shift+↑` / `Shift+↓` | In Auto, adjust Cool directly |
| `1` `2` `3` `4` | Heat, Cool, Auto, Off |
| `e` | Eco on or off |
| `f` | Fan timer |
| `d` | Next thermostat |
| `r` | Refresh |
| `,` | Settings |
| `?` | Show the shortcuts |
| `Esc` | Close or go back |
| `q` | Quit |

## Commands and agents

Without a command, `thermo` opens the window. These work without one, once you've signed in there:

```bash
thermo status
thermo set 72
thermo set 68 75
thermo mode heat
thermo eco on
thermo fan 30m
```

`set` takes one temperature in Heat or Cool and two in Auto, in your own unit unless you add `F` or `C`. If you have several thermostats, choose one with `--thermostat "Upstairs"`. Add `--json` for output that's easy to parse, or `--demo` to practice on simulated thermostats. `thermo help` has the rest.

To let your coding agents use them, install the [skill](skills/thermo/SKILL.md):

```bash
thermo skill install
```

It goes in `~/.agents/skills`, with a link for Claude Code. Then ask for things like "is the heat running?" or "make it two degrees warmer". Your agent can then change your real thermostat, so keep its permission prompts on if you want a say in each change. `thermo skill uninstall` removes it.

## Good to know

- **Changes** show at once, but only your final choice is sent, 1.5 seconds after you stop. Google accepts 5 changes a minute and 100 an hour per thermostat; Thermo stays under both, counting the window and the commands together.
- **Credentials** (client secret and Google tokens) live only in the system keyring. Everything else, such as your project ID and temperature unit, is in `~/.config/thermo/config.toml`.
- **Personal use:** Google's [terms](https://developers.google.com/nest/device-access/tos) allow Device Access for personal use only.

## Contributing

Bug reports and pull requests are welcome. Please leave your client secret, tokens and project ID out of them. Branch from `dev` and open the pull request against it.

```bash
cargo run -- --demo
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

`cargo test gallery -- --ignored` draws every screen at several sizes into `target/gallery/`, without opening a window. [SPEC.md](SPEC.md) explains how it all works, and [SECURITY.md](SECURITY.md) how to report a security problem.

## License

[MIT](LICENSE). The bundled Adwaita Sans font is under the [SIL Open Font License](assets/fonts/LICENSE-OFL.txt).

Google, Google Nest and Nest are trademarks of Google LLC.
