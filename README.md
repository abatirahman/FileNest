# FileNest (`com.filenest.desktop`)

**FileNest** is a lightweight, 100% local desktop application for **Windows** (`.exe` / `.msi`) and **Linux** (`.deb` / `.rpm` / `.AppImage`) that brings three everyday file tools together in one cohesive, distraction-free interface:

1. **Smart Folder Organizer** (*Organize* / *Rapikan*)
2. **Batch File Renamer** (*Rename* / *Ganti Nama*)
3. **Portable Multi-Vault Encrypted File Locker** (*Vaults* / *Brankas*)

Zero cloud accounts, zero AI services, zero network calls, and zero telemetry.

---

## Core Modules

### 1. Smart Folder Organizer (`src-tauri/src/organize.rs`)
- **Grouping Modes:**
  - **By File Type:** Organizes files into `Images`, `Documents`, `Videos`, `Audio`, `Archives`, `Installers`, and `Others`.
  - **By Modified Date (`YYYY-MM`):** Groups files by last-modified year and month.
- **Mandatory Live Preview (`Before → After`):** Inspect every planned move, file count, and collision status before touching disk.
- **Collision Safety:** Choose between keeping both files (`report (1).pdf`) or skipping conflicting files.
- **Safety Exclusion Guard (`src-tauri/src/safety.rs`):** Automatically skips FileNest vault folders (detected via `filenest-vault.json`), `.git`, `node_modules`, dotfiles/hidden system folders, symbolic links, and refuses OS root/system directories.
- **1-Click Persistent Undo (`src-tauri/src/history.rs`):** Records every applied batch atomically in `history.json`, restoring moved files and removing empty folders created by that batch.

### 2. Batch File Renamer (`src-tauri/src/rename.rs`)
- **Stackable Plain-Language Rules (No Regex Required):**
  1. **Find & Replace** (with optional exact case matching).
  2. **Add Prefix / Suffix** (supports `{date}` token `YYYY-MM-DD`).
  3. **Auto Numbering** (configurable start number, zero-padding width `001`, start/end placement, and separator).
  4. **Letter Case & Space Cleanup** (`lowercase`, `UPPERCASE`, `Title Case`, spaces to `_` or `-`).
- **Extension Safety:** Preserves file extensions (`.pdf`, `.jpg`, `.docx`) by default.
- **Conflict Guard & 2-Phase Safe Execution:** Highlights duplicate or invalid names before applying. Executes renames in two phases (temporary UUID staging → final target) so Windows case-only renames (`photo.jpg` → `PHOTO.jpg`) and swap collisions never overwrite user data. Supports 1-click **Undo**.

### 3. Portable Multi-Vault File Locker (`src-tauri/src/vault.rs`)
- **Multiple Portable Vaults:** Create named vaults in the default app data directory or any custom folder (USB flash drive, external SSD, or synced folder). Use **Open Existing Vault** on any machine to import and unlock a portable vault folder.
- **Authenticated Key Wrapping:**
  - Generates a random 256-bit **Data Encryption Key (DEK)** per vault via OS CSPRNG (`OsRng`).
  - Wraps the DEK twice inside `filenest-vault.json` using **Argon2id** + random 128-bit salts + **AES-256-GCM** (bound to vault ID via AAD): once with the user's password/PIN, and once with a one-time 160-bit human-readable **Recovery Key**.
  - Rotating a password or recovering access via Recovery Key simply re-wraps the 256-bit DEK—instantaneous and zero file re-encryption.
- **Encrypted Filenames & Manifest:** Stored payloads use opaque `<uuid>.fnvault` filenames under `blobs/`. Original names, sizes, MIME types, and timestamps live strictly inside the AES-256-GCM encrypted `index.fnvault` manifest.
- **1 MiB Chunked Streaming Encryption:** Encrypts and decrypts arbitrarily large files in 1 MiB chunks with unique per-chunk nonces and per-chunk AAD (`magic || vault_id || blob_uuid || base_nonce || chunk_index || is_final`), preventing bit-flips, chunk reordering, cross-vault splicing, and silent truncation while maintaining a tiny RAM footprint.
- **Zero-Temp In-App Preview:** Previews images (`png`, `jpg`, `webp`, `gif`), plain text, and PDFs (offline canvas rendering) directly from decrypted memory buffers over Tauri IPC—never writes decrypted temporary files to `/tmp` or `%TEMP%`.
- **Auto-Lock & RAM Zeroization:** Uses `zeroize` (`Zeroizing<[u8; 32]>`) to wipe unlocked DEKs from RAM on manual **Lock**, app exit, or configurable inactivity timeout (default 5 minutes).

---

## Tech Stack & Design Standards

- **Backend:** Rust (Edition 2021) + Tauri v2 (`tauri-plugin-dialog`, `tauri-plugin-opener`, `argon2`, `aes-gcm`, `rand`, `zeroize`, `base64`, `walkdir`, `tokio`, `chrono`, `uuid`).
- **Frontend:** React 19 + TypeScript + Vite 6 + Tailwind CSS v4.
- **Bilingual UI (`en` & `id`):** Instant switching between English and Bahasa Indonesia persisted atomically in `state.json`.
- **Accessible & Responsive Shell:** Native OS window decorations (`960×640` default, `780×520` minimum), Dark/Light themes with custom accent color and silent automatic WCAG foreground contrast, solid opaque modals, GPU-only `transform`/`opacity` transitions, and full `@media (prefers-reduced-motion: reduce)` support.
- **Crash-Safe Atomic Persistence (`src-tauri/src/atomic.rs`):** Every write to `state.json`, `history.json`, `filenest-vault.json`, and `index.fnvault` uses sibling `.tmp` creation → `flush()` → `sync_all()` → atomic `rename()`.

---

## Local Development & Building

### Prerequisites
- **Rust:** Stable toolchain (`1.80+`)
- **Node.js:** `v20+` and `npm`
- **Linux System Libraries (Ubuntu / Debian):**
  ```bash
  sudo apt-get update
  sudo apt-get install -y \
    libwebkit2gtk-4.1-dev \
    libayatana-appindicator3-dev \
    librsvg2-dev \
    patchelf \
    rpm
  ```
- **Windows:** Microsoft Visual Studio C++ Build Tools & WebView2 Runtime (pre-installed on Windows 10/11).

### Commands

```bash
# Install frontend dependencies
npm install

# Run in desktop development mode
npm run tauri dev

# Typecheck & build frontend production assets
npm run build

# Run Rust unit, undo, and cryptographic tamper-detection tests
cargo test --manifest-path src-tauri/Cargo.toml

# Build native platform installers (.exe/.msi on Windows; .deb/.rpm/.AppImage on Linux)
npm run tauri build
```

---

## Automated Release Pipeline

`.github/workflows/release.yml` runs `npm run build` and `cargo test` before building release installers across `windows-latest` and `ubuntu-22.04` via `tauri-apps/tauri-action` whenever a `v*` tag is pushed (e.g. `git tag v1.0.0 && git push origin v1.0.0`) or triggered manually via `workflow_dispatch`.
