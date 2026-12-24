<div align="center">

# FileNest

**Organize messy folders, batch rename files safely, and lock private documents in portable AES-256-GCM vaults — 100% offline, zero accounts, zero telemetry.**

<p>
  <a href="https://github.com/abatirahman/FileNest/releases/latest"><img src="https://img.shields.io/github/v/release/abatirahman/FileNest?style=flat-square&color=3b82f6" alt="Latest Release" /></a>
  <a href="https://github.com/abatirahman/FileNest/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/abatirahman/FileNest/ci.yml?branch=main&label=CI&style=flat-square" alt="CI Status" /></a>
  <a href="https://github.com/abatirahman/FileNest/releases/latest"><img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux-1e293b?style=flat-square" alt="Platform" /></a>
  <a href="https://tauri.app/"><img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri%20v2-f97316?style=flat-square" alt="Built with Rust & Tauri v2" /></a>
  <a href="#data-transparency--security-architecture"><img src="https://img.shields.io/badge/privacy-100%25%20Offline%20%7C%20Zero%20Telemetry-10b981?style=flat-square" alt="100% Offline" /></a>
</p>

<p>
  <a href="https://github.com/abatirahman/FileNest/releases/latest">Download Latest Release</a> ·
  <a href="#features">Features</a> ·
  <a href="#data-transparency--security-architecture">Data Transparency &amp; Security</a> ·
  <a href="ARCHITECTURE.md">Architecture</a> ·
  <a href="#build-from-source">Build from Source</a> ·
  <a href="https://github.com/abatirahman/FileNest/issues">Report a Bug</a>
</p>

<br />

<img width="2688" height="1512" alt="filenest" src="https://github.com/user-attachments/assets/181ebc95-ebc2-4830-a1c6-6536b6673588" />


</div>

---

## Why FileNest?

Most file utilities force an uncomfortable trade-off: bloated 150 MB+ Electron apps, paid subscriptions, or cloud-connected tools that want access to your personal files.

**FileNest** packs three everyday file workflows into a single native desktop app (~2.8 MB on Windows, ~5.3 MB on Linux) engineered in **Rust + Tauri v2**:

- **Zero Cloud, Zero Accounts, Zero AI:** Every operation happens strictly on your machine. FileNest never phones home, never collects analytics, and never uploads a single byte.
- **Safety-First by Design:** Live before/after previews, 2-phase crash-safe renaming, cross-partition atomic moves, and persistent Undo ensure you never lose track of your files.
- **Real, Verifiable Cryptography:** Portable vaults use industry-standard **Argon2id** and **1 MiB chunked AES-256-GCM** with RAM zeroization — no homegrown crypto, no hidden backdoors.
- **Built for Everyday Clarity:** Clean, accessible UI available in **English** and **Bahasa Indonesia**, with Dark/Light modes and customizable accent colors.

---

## Features

### 1. Smart Folder Organizer
Turn chaotic `Downloads` or project folders into clean structures with full visibility before anything moves.
- **Flexible Input:** Pick individual files, select a full folder, or drag-and-drop files, folders, or mixed selections directly into the window.
- **Optional Custom Destination:** Organize files in-place or move them directly to another folder — even across different drives/partitions (safe `copy → fsync → atomic rename → remove` fallback).
- **Three Grouping Modes:**
  - **By File Type** (`Documents/`, `Images/`, `Videos/`, `Audio/`, `Archives/`, etc.)
  - **By Date** (`YYYY-MM/`)
  - **Direct to Destination Folder (No Subfolders)** for clean flat transfers
- **Fine-Grained Control:** Live category filter chips, per-row checkboxes, conflict rules (`Keep both (1)`, `Skip`, `Overwrite`), optional recursive subfolder scanning, and **persistent Undo** that restores files to their exact original paths.

### 2. Batch File Renamer
Rename one or hundreds of files cleanly without breaking file extensions.
- **Three Focused Modes:**
  - **New Name:** Replace filenames with a clean base name and automatic sequence numbering (`Vacation_001.jpg`, `Vacation_002.jpg`).
  - **Find & Replace:** Swap or strip specific words/characters across files with optional case sensitivity.
  - **Add Text & Clean Up:** Add prefixes/suffixes (with 1-click `{date}` insertion), normalize letter casing, and clean spaces (`_` or `-`).
- **Crash-Safe & Extension-Safe:** Protects standard, compound (`.tar.gz`), and repeated extensions by default, avoids collisions with unselected files, executes via **2-phase temporary UUID renaming**, and supports **persistent Undo**.

### 3. Portable Encrypted Vaults
Lock sensitive documents, IDs, or project archives inside portable encrypted folders on your PC, external SSD, or USB flash drive.
- **Open Any File Seamlessly:**
  - Images (`png`, `jpg`, `webp`, `gif`), plain text, and **PDFs** open directly inside FileNest in memory with **zero temporary files written to disk**.
  - Office files (`.docx`, `.pptx`, `.xlsx`), videos, and other formats decrypt into a private per-session `0700` temporary directory (`0600` file permissions on Linux) and are automatically **truncated and deleted** on lock, auto-lock timeout, vault removal, or app exit.
- **Full Folder Support:** Add entire folders recursively and export them back out with their original folder hierarchy preserved.
- **Portable Anywhere:** Move a vault folder to a USB drive or another computer running FileNest and re-open it anytime via **Open Existing Vault**.
- **Owner-Verified Vault Removal:** Removing a vault always requires Argon2id password verification first, letting you choose clearly between **Unlink from List (Keep Files Safe)** or **Delete Vault & All Files Permanently**.

---

## Data Transparency & Security Architecture

FileNest is designed so you can **verify**, not just trust, how your data is handled. Full technical diagrams and module flows are documented in [**ARCHITECTURE.md**](ARCHITECTURE.md).

### What FileNest NEVER Does
- **No Network Calls:** FileNest does not connect to the internet, check external telemetry endpoints, or sync data to any server.
- **No Tracking or Telemetry:** Zero crash reporters, zero usage analytics, zero advertising IDs.
- **No Plaintext Secrets on Disk:** Your vault password, PIN, and Recovery Key are never written to disk or logs.

### Cryptographic Design (Vaults)
| Layer | Implementation | Purpose |
| :--- | :--- | :--- |
| **Key Derivation** | **Argon2id** (unique per-vault random salt) | Memory-hard resistance against brute-force and GPU cracking. |
| **Key Wrapping** | Random **256-bit DEK** wrapped in independent key slots | Allows changing passwords or using the Recovery Key without re-encrypting every file. |
| **Emergency Access** | **160-bit Offline Recovery Key** | 100% offline spare key shown once on creation; optional atomic `.txt` export (explicitly blocked from saving inside a vault directory). |
| **File Encryption** | **AES-256-GCM** in **1 MiB chunks** with **AAD** | Authenticated streaming encryption that detects tampering, chunk reordering, or truncation. |
| **Metadata Privacy** | Encrypted `index.fnvault` + randomized `blobs/<uuid>.fnvault` | Hides original filenames, extensions, and directory trees from anyone inspecting the folder. |
| **Memory & Temp Hygiene** | **`zeroize`** RAM clearing + `0700`/`0600` session temp cleanup | Wipes decrypted keys from RAM and truncates/deletes any opened temp files upon lock or exit. |

### Exact Local Files Stored by FileNest
| Location / File | Contents |
| :--- | :--- |
| App config directory → `state.json` | UI preferences (language, theme, accent color, auto-lock timeout) and registered vault paths. |
| App config directory → `history.json` | Persistent Undo log for Smart Folder Organizer and Batch File Renamer operations. |
| Inside your vault folder → `filenest-vault.json` | Portable cryptographic header (salt, Argon2id parameters, wrapped DEK key slots — no plaintext secrets). |
| Inside your vault folder → `index.fnvault` | AES-256-GCM encrypted catalog mapping original filenames and folders to encrypted blobs. |
| Inside your vault folder → `blobs/<uuid>.fnvault` | AES-256-GCM encrypted file payloads. |

> **Important:** When backing up or moving a vault to a USB drive, always copy the **entire vault folder** (`filenest-vault.json`, `index.fnvault`, and `blobs/` together). Never delete or manually rename files inside a vault folder.

### Verifiable Builds & Automated Tests
- Every release installer is compiled directly from public source via [GitHub Actions](.github/workflows/release.yml) with SHA-256 checksums published alongside each release asset.
- Every push to `main` is verified by [CI](.github/workflows/ci.yml) (`tsc`, `vite build`, `cargo clippy --all-targets -- -D warnings`, and **22 automated Rust unit tests**).

---

## Download & Install

Grab the latest pre-built installer from the [**Releases Page**](https://github.com/abatirahman/FileNest/releases/latest):

| Platform | Installer | Size | Notes |
| :--- | :--- | :---: | :--- |
| **Windows (x64)** | `FileNest_1.0.0_x64-setup.exe` | ~2.8 MB | Recommended standard Windows installer |
| **Windows (x64)** | `FileNest_1.0.0_x64_en-US.msi` | ~3.9 MB | Enterprise / MSI installer |
| **Debian / Ubuntu / Kali** | `FileNest_1.0.0_amd64.deb` | ~5.3 MB | Install with `sudo apt install ./FileNest_1.0.0_amd64.deb` |
| **Fedora / RHEL** | `FileNest-1.0.0-1.x86_64.rpm` | ~5.3 MB | Install with `sudo dnf install ./FileNest-1.0.0-1.x86_64.rpm` |
| **Universal Linux** | `FileNest_1.0.0_amd64.AppImage` | ~79.7 MB | `chmod +x FileNest_1.0.0_amd64.AppImage && ./FileNest_1.0.0_amd64.AppImage` |

---

## Build from Source

### Prerequisites
- [Node.js](https://nodejs.org/) (v20+)
- [Rust](https://rustup.rs/) (stable toolchain)
- [Tauri v2 system prerequisites](https://v2.tauri.app/start/prerequisites/)

### Commands
```bash
git clone [https://github.com/abatirahman/FileNest.git](https://github.com/abatirahman/FileNest.git)
cd FileNest
npm install

# Run in development mode
npm run tauri dev

# Run frontend typecheck + production build
npm run build

# Run Rust linter & unit tests (22 tests)
cd src-tauri && cargo clippy --all-targets -- -D warnings && cargo test
```

---

## Feedback & Bug Reports

Found a bug, edge case, or have an idea to make FileNest better? Open an issue on [**GitHub Issues**](https://github.com/abatirahman/FileNest/issues) — every report helps keep FileNest fast, safe, and reliable.

## License

Released under the [**MIT License**](LICENSE).
