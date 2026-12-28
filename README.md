# StatsCitizen 2.0

A native Rust telemetry dashboard for Star Citizen, made for a second monitor. It changes by itself when you are on foot, piloting, driving or crewing.

![Dashboard with demo data](docs/dashboard.png)

## What it does

- **Dashboard:** 27 modules you can add, remove and reorder for each context.
- **Session and history:** money earned and spent, contracts, purchases, deaths and time per ship.
- **Brand theme:** boarding a ship shows its manufacturer's logo and takes its colour.
- **Overlay (optional, off by default):** liquid glass modules on top of the game, with adjustable transparency.
- **Actions:** one press sends one documented game action. No macros.

## Use it

1. In Star Citizen, open Options > Comms, FOIP, VR & Head Tracking and turn on **Game Telemetry**.
2. Run `StatsCitizen.exe`.
3. Drag the window to the monitor you want and press F11.

| Key | Action |
|---|---|
| F11 | Full screen dashboard |
| Ctrl+Alt+O | Overlay on or off |
| Ctrl+Alt+E | Arrange the overlay (Esc to finish) |
| Ctrl+Alt+M | Overlay: full, minimal or alerts only |
| Ctrl+Alt+S | Stealth |
| Ctrl+Alt+Up/Down | Overlay transparency |

## Build it

You need Windows, Rust and the Visual Studio C++ build tools.

```powershell
powershell -ExecutionPolicy Bypass -File tools\get-protoc.ps1
cargo build --release
cargo test --release --lib
```

The app is written to `target\release\StatsCitizen.exe`.

## Your data

Telemetry comes from the game's official local interface, and contracts and purchases from `Game.log`. Everything stays on your PC. Settings and sessions are in `%APPDATA%\StatsCitizen2`. The app does not inject code or read game memory.

## Status

Alpha. Contracts have only been tested with sample log lines, and the overlay's FPS cost has not been measured. The plan (in Spanish) is in [plan.md](plan.md).

## Licences

The code is [MIT](LICENSE). The Star Citizen SDK has [its own terms](assets/licenses/CIG-SDK-LICENSE.txt), which only allow free, non-commercial projects. JetBrains Mono is under the [OFL](assets/fonts/OFL.txt). Manufacturer logos belong to Cloud Imperium and are not covered by the MIT licence; see [their notes](assets/brands/README.md).

Independent project. Not endorsed or supported by RSI or Cloud Imperium Games.
