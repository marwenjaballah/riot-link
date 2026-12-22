# ⚡ Riot Link

<div align="center">

![Version](https://img.shields.io/badge/version-2.0.0-blue.svg?style=for-the-badge)
![Built With](https://img.shields.io/badge/built%20with-Pure%20Rust%20%2B%20Iced-orange.svg?style=for-the-badge)
![Platform](https://img.shields.io/badge/platform-Windows%2010%20%2F%2011-0078D6.svg?style=for-the-badge)
![Safety](https://img.shields.io/badge/game%20memory-never%20touched-brightgreen.svg?style=for-the-badge)
![License](https://img.shields.io/badge/license-MIT-purple.svg?style=for-the-badge)

**A fast, lightweight, 1-click Riot Games account switcher built in Pure Rust for players with multiple legitimate accounts.**  
*Switch between regional servers, off-role practice accounts, or casual profiles in milliseconds—~9.7 MB native binary, ~28 MB RAM, zero runtime bloat.*

<br/>

[![Download Latest Release](https://img.shields.io/badge/Download-RiotLink.exe%20(v2.0.0)-00d2d3?style=for-the-badge&logo=windows&logoColor=black)](https://github.com/marwenjaballah/riot-link/releases/latest/download/RiotLink.exe)
[![View All Releases](https://img.shields.io/badge/GitHub-All%20Releases-334155?style=for-the-badge&logo=github)](https://github.com/marwenjaballah/riot-link/releases)

<br/><br/>

<img src="assets/preview.png" alt="Riot Link Application Interface" width="880" style="border-radius: 8px; box-shadow: 0 10px 30px rgba(0,0,0,0.5);" />

</div>

---

## 🎯 Why Riot Link?

If you play Riot games across multiple accounts—such as maintaining separate accounts on different regional servers (e.g. EUW and NA), practicing off-roles in League of Legends, playing casual TFT, or sharing a gaming PC in a household—manually typing usernames, passwords, and authenticating every time is tedious.

**Riot Link provides a native, 1-click convenience launcher:**
* **Pure Rust + Iced Native UI**: Instant startup, ~28 MB RAM footprint, ~9.7 MB standalone `.exe`—no Python interpreter, Electron, or WebView overhead.
* Saves authorized local sessions and game/client settings (`Riot Client`, `League of Legends`, `VALORANT`, `Teamfight Tactics`) on your machine.
* Lets you switch profiles or re-import updated settings in seconds.
* Never interacts with live games or game memory.

---

## ✨ Key Features

* **⚡ 1-Click Instant Switching**: Click `Switch Account` on any saved profile and the official Riot Client opens already authenticated.
* **🔄 Re-Import Active Settings**: Snapshot updated Riot Client preferences, game configurations, and session tokens for the active account with one click (`Update Settings`).
* **🛡️ Ban-Proof Design**: Riot Link **never touches game memory, never injects code, never modifies game files, and never force-terminates live games**. All game binaries are launched and executed strictly through the official Riot Client.
* **⛔ In-Match Protection**: If a game is active (`League of Legends.exe`, `VALORANT.exe`), Riot Link strictly blocks switching to protect against abnormal match departures.
* **🔒 Zero Plaintext Passwords**: Your passwords are never asked for, transmitted, or saved. Only local session tokens managed by the official Riot Client are used.
* **📲 Session Persistence**: Leverages Riot Client's native "Stay signed in" device authorization on your PC for seamless profile switching.
* **🔄 Built-In In-App Updates**: Checks GitHub Releases for new versions, verifies SHA256 against `checksums.txt`, and atomically replaces the executable in place.
* **📥 Minimize to System Tray**: Runs quietly in your Windows notification tray on close, with quick-switch tray menu and `Ctrl+K` quick search.
* **🎮 Profile Customization**: Organize accounts with tags (`Main`, `Alt`, `Ranked`, `Practice`, `Casual`), pins, notes, and custom accent colors.
* **📦 Portable Backup & Restore**: Export and restore your saved profiles as a portable `.zip` when migrating to a new PC or reinstalling Windows. *(Intended strictly for personal use on your own hardware).*
* **💻 Portable Standalone Executable**: Single native `.exe` with zero installation or external runtime required.

---

## 📥 Download & Install

### Option A: Standalone Executable (Recommended)

1. Download the latest executable directly:
   * **[Download RiotLink.exe (v2.0.0)](https://github.com/marwenjaballah/riot-link/releases/latest/download/RiotLink.exe)**
   * Or download the full ZIP archive: **[RiotLink-v2.0.0-windows-x64.zip](https://github.com/marwenjaballah/riot-link/releases/latest/download/RiotLink-v2.0.0-windows-x64.zip)**
2. Place `RiotLink.exe` in any folder of your choice (e.g. `C:\Games\RiotLink\` or Desktop).
3. Run `RiotLink.exe`! Your existing `%APPDATA%\RiotLink` profiles from `v0.x` are automatically preserved.

> [!NOTE]
> **Windows SmartScreen Notice**: Because Riot Link is an open-source tool without a commercial EV code signing certificate, Windows Defender SmartScreen may show an unrecognized app banner.
> - Click **"More info"**
> - Then click **"Run anyway"**
> 
> Riot Link is 100% open-source. Passwords are never collected, and session data never leaves your computer. You can review the complete source code directly in this repository.

### Option B: Run from Source (Rust)

```powershell
# 1. Clone the repository
git clone https://github.com/marwenjaballah/riot-link.git
cd riot-link

# 2. Run unit tests
cargo test --workspace

# 3. Launch in release mode
cargo run --release --bin riot-link
```

---

## 📖 Quick Start Guide (1-Minute Setup)

### 1️⃣ Save Your First Account
1. Open your official **Riot Client**.
2. Enter your credentials, **make sure "Stay signed in" is checked**, and log in.
3. Open **Riot Link** and click **`+ SAVE CURRENT ACCOUNT`** at the top.
4. Give it a nickname (e.g. `Main EUW`), select a tag and accent color, and click **Save Profile**.

### 2️⃣ Add Additional Accounts
1. In Riot Link, click **`LOG IN ANOTHER ACCOUNT`** at the top.
   *(This safely exits Riot Client and presents a clean login screen without invalidating your saved profiles).*
2. Log into your **second account** in Riot Client, ensuring **"Stay signed in"** is checked.
3. Once logged in, click **`+ SAVE CURRENT ACCOUNT`** in Riot Link!

### 3️⃣ Switch Anytime
* Click **`Switch Account`** on any profile card.
* The official Riot Client will launch already signed into that account.

---

## ❓ Frequently Asked Questions

#### How does Riot Link interact with Vanguard and anti-cheat?
Riot Link operates strictly as an external session manager. It does not read or write game memory, inject DLLs, alter game files, or hook into any game processes. It copies Riot Client's own configuration files while Riot Client is closed, then starts the official Riot Client via standard detached execution.

Because Riot Link never touches live games, it does not trigger Vanguard anti-cheat. However, Riot Link is an independent open-source project and is **not affiliated with or endorsed by Riot Games**.

#### How does session authorization work with Two-Factor Authentication (2FA)?
When you log into the official Riot Client with "Stay signed in" checked, Riot's authentication service authorizes your computer and creates a local session token. Riot Link preserves and restores these authorized local configuration files on your machine so you do not need to re-enter your credentials on each switch.

#### Can I click "Sign Out" inside the Riot Client?
⚠️ **Avoid clicking "Sign Out" inside the Riot Client window.** Clicking "Sign Out" instructs Riot's authentication servers to revoke and delete that session token. If you want to switch or add another account, use **`Switch Account`** or **`LOG IN ANOTHER ACCOUNT`** in Riot Link instead.

#### What if a profile shows `LOGGED OUT`?
If an account session expires or was accidentally signed out:
1. Open Riot Client and log back into that account (with "Stay signed in" checked).
2. In Riot Link, click the highlighted **Re-import / Refresh** icon on that account card to re-link your session.

---

## 🔨 Building from Source

Requires the [Rust toolchain](https://rustup.rs/) (`cargo` / `rustc`):

```powershell
# Run tests
cargo test --workspace --locked

# Build optimized standalone executable
cargo build --release --workspace --locked
```

The resulting standalone binary will be generated at `target/release/riot-link.exe`.

---

## 🤖 Continuous Integration & Releases

Automated builds and GitHub Releases are powered by [`.github/workflows/release.yml`](.github/workflows/release.yml):
- Runs `cargo test --workspace --locked` on every push and pull request to `main`.
- Automatically builds `RiotLink.exe`, creates the `.zip` package, computes SHA256 `checksums.txt`, and publishes a GitHub Release on `v*` tag pushes.

---

## 👨‍💻 Author & Credits

Developed with ❤️ by **[Marwen Jaballah](https://github.com/marwenjaballah)**.

*(The legacy Python `v0.2.1` source code is archived in the `legacy/python` branch.)*

---

## 📄 License

Distributed under the [MIT License](LICENSE).

---

## ⚖️ Disclaimer

*Riot Link is not endorsed by or affiliated with Riot Games. Riot Games, VALORANT, League of Legends, and Teamfight Tactics are trademarks or registered trademarks of Riot Games, Inc. Use at your own discretion.*
