# Where emulator updates come from, and how EmuDeck fetches them (#24)

Researched 2026-12-09. Sources: EmuDeck backend at commit `d181675e` (2026-11-26, the user's
checkout in `~/.config/EmuDeck/backend`, same code as github.com/dragoonDorise/EmuDeck), live
release APIs queried on 2026-12-09, and the user's `~/.local/share/emucfg/emu-update.sh` (read only).
I worked out which build is installed by hashing each installed binary and comparing the hash
with the `digest` field that GitHub publishes for each release asset.

## What emu-update.sh does today

- Runs at most once every 7 days (`--force` skips the wait). It does nothing if an emulator or ES-DE is running.
- Backs up config files and `.desktop` entries to `~/games/emudeck/update-backups/<ts>` and keeps the last 8 backups.
- Runs `flatpak update`. Then it pulls EmuDeck's backend with `git pull` and calls EmuDeck's
  `<Emu>_install false` in a subshell for Cemu, ES-DE, Azahar, DuckStation, PCSX2, RPCS3 and Vita3K.
  It treats an emulator as updated when the binary's sha256 changed.
- Re-applies the user's settings with `install.sh --configure` and restores the backed-up `.desktop` files.
- Skips shadPS4: the SDL core in `~/Applications/shadps4-core` is updated by hand. Ryujinx is not
  in its list, and Ryubing is not installed right now (no `~/Applications/publish`).
- It replaces binaries in place. No old build is kept, so the only way back is a config backup.
  Its comment "RPCS3 returns 1 when it is up to date" describes code that EmuDeck has since commented out (see RPCS3 below).

## EmuDeck's shared machinery

- `emusFolder` is `$appFolder`, which is `~/Applications` (`vars.sh`).
- `getReleaseURLGH repo fileType contains startsWith notContains` (`functions/helperFunctions.sh:424`):
  - It calls `GET https://api.github.com/repos/<repo>/releases` (the first page of 30, without a token) and
    returns the **first asset across all releases** whose name matches.
  - **Pre-releases are not filtered out.** In practice EmuDeck installs whichever release was
    published last, nightly or stable.
  - `getLatestReleaseURLGH` (`/releases/latest`, stable only) exists, but none of these emulators use it.
- `installEmuAI` (`functions/installEmuAI.sh`):
  - Calls `safeDownload` to `~/Applications/<fileName>.AppImage`, then runs `chmod +x`.
  - Redeploys the launcher script (`tools/launchers/<name>.sh`, also copied to `roms/emulators`)
    and rewrites `~/.local/share/applications/<name>.desktop`.
- `safeDownload` (`helperFunctions.sh:858`):
  - Runs `curl --fail -L` to `<out>.temp` and checks the sha256 only if the caller passes one. **No
    emulator in scope passes one.**
  - Then `mv <out>.temp <out>` overwrites the old file. The old build is not kept.
- `installEmuBI` (`functions/installEmuBI.sh`) does the same for non-AppImage archives.
  The caller extracts the archive afterwards.

## Per emulator

| Emulator | Release source, API | Channel EmuDeck actually gets | Asset picked (x64) | Install path | Old build kept |
|---|---|---|---|---|---|
| Cemu | GitHub `cemu-project/Cemu` | First release in `/releases`. Cemu publishes only stable releases there, latest v2.6 (2025-02-06). Installed = v2.6 (digest match) | name ends `.AppImage` → `Cemu-2.6-x86_64.AppImage` | `~/Applications/Cemu.AppImage` | no |
| Azahar | GitHub `azahar-emu/azahar` | First release in `/releases`, **rc pre-releases included** (`2127.1-rc1` was first on 2026-11-27). Installed = 2127.1 stable | ends `AppImage` → `azahar.AppImage` (one per release) | `~/Applications/azahar.AppImage` (`Azahar_emuPath`) | no |
| PCSX2 | GitHub `PCSX2/pcsx2` | First release in `/releases`, which is **almost always a nightly pre-release**. Installed = **v2.9.219 nightly** (digest match). Latest stable is v2.8.2 (2026-09-04) | ends `Qt.AppImage` → `pcsx2-v2.9.x-linux-appimage-x64-Qt.AppImage` | `~/Applications/pcsx2-Qt.AppImage` | no |
| DuckStation | GitHub `stenzek/duckstation` | Two rolling tags, `latest` (stable) and `preview` (pre-release), both re-published. EmuDeck gets whichever was published last. Installed = `latest` of 2026-12-06 (digest match); on 2026-12-09 `preview` is first | contains `x64.`, ends `AppImage` → `DuckStation-x64.AppImage` (excludes the SSE2 build) | `~/Applications/DuckStation.AppImage` | no |
| Ryubing | Forgejo `git.ryujinx.app`, `GET /api/v1/repos/Ryubing/Canary/releases/latest` | Canary (1.4.6, 2026-12-09; Canary releases are not flagged pre-release). Stable lives at `projects/Ryubing` (1.4.0, 2026-11-30); EmuDeck does not use it | regex `linux_x64\.tar\.gz$` → `ryujinx-canary-<v>-linux_x64.tar.gz`. Also published: `.tar.xz` and `x64.AppImage` | runs `tar -x` into `~/Applications`, which yields `~/Applications/publish/Ryujinx` | no. It extracts over the old `publish/` and never cleans it, so stale files from the old build can stay |
| RPCS3 | GitHub `RPCS3/rpcs3-binaries-linux` + RPCS3's own update API `https://update.rpcs3.net/?api=v3&os_type=linux&os_arch=x64` | **Pinned**: `RPCS3_install` downloads the fixed URL `build-ffc50905…/rpcs3-v0.0.42-19759-ffc50905_linux64.AppImage` (2026-08-16). The update API call is commented out. Installed = that build (digest match). Latest is 0.0.44-20699 (2026-12-09), so EmuDeck never updates RPCS3 now | the fixed URL | `~/Applications/rpcs3.AppImage` | no. The download repeats each run and gives the same bytes |
| shadPS4 | Qt launcher: GitHub `shadps4-emu/shadps4-qtlauncher`. SDL core: GitHub `shadps4-emu/shadPS4` | EmuDeck installs **only the Qt launcher**: `.[0]` of `/releases`, all of which are pre-releases. It never installs the SDL core. The user's core = v.0.21.0 stable (2026-10-30). I verified that by extracting the release zip and hashing the AppImage inside. The newest core release is a pre-release from 2026-12-08 | launcher: `*linux-qt*.zip`, unzipped and renamed to `Shadps4-qt.AppImage`. Core: `shadps4-linux-sdl-<v>.zip`, which holds just `Shadps4-sdl.AppImage` | launcher `~/Applications/Shadps4-qt.AppImage`; core by hand at `~/Applications/shadps4-core/Shadps4-sdl.AppImage` | no |

## Verification available

- **GitHub asset digests.** The release API returns `"digest": "sha256:<hex>"` for each asset. This
  holds for every asset of the current Azahar, PCSX2, DuckStation and shadPS4 releases, Cemu 2.6 and
  RPCS3 builds since 2025. Older assets have no digest (for example Cemu ≤ 2.5 and RPCS3 builds from 2020–2022).
  - The digest only proves the file wasn't corrupted in transit, against what GitHub stored. It is not a
    publisher signature.
  - The same digest tells which release an installed file came from. That worked for Cemu, Azahar,
    DuckStation, PCSX2 and RPCS3.
  - For zip-wrapped assets (shadPS4), the digest covers the zip, not the AppImage inside it.
- **RPCS3 update API.** It returns `latest_build.version`, `datetime`, `linux.download`, `size` and
  `checksum` (an uppercase sha256 hex). This is the same data RPCS3's own updater uses.
- **Ryubing (Forgejo).** Asset JSON has only `name`, `size`, `download_count` and the URL: no digest and no
  checksum file in the release. Ryubing can only be checked by `size`, plus TLS.
- **Signatures.** I saw no `.sig`, `.asc` or minisign files among any of these releases' assets.
  I did not check for embedded AppImage signatures.

## GitHub API rate limits

- Without a token: **60 requests/hour per IP** (`/rate_limit` showed `"limit":60`). With a token: 5,000/hour.
  Source: <https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api>.
- One check across the 6 GitHub-hosted emulators costs about 6 calls, so unauthenticated is enough for one
  run. A Steam Deck behind a shared or CGNAT IP can still hit the limit. emukeep should:
  - read `GITHUB_TOKEN` when it is set;
  - send `If-None-Match` with the stored ETag, because GitHub documents that a 304 does not count against
    the primary limit for authorized requests (see
    <https://docs.github.com/en/rest/using-the-rest-api/best-practices-for-using-the-rest-api>);
  - handle a 403/429 by reading `x-ratelimit-reset`.
- `/releases` pages can be large. PCSX2's `per_page=100` response is several MB of JSON. Use
  `per_page` small, or `/releases/latest` / `/releases/tags/<tag>` when emukeep wants stable.
- Asset downloads (`browser_download_url`, redirected to the asset CDN) don't count against the API limit.
- `git.ryujinx.app` and `update.rpcs3.net` are separate services with their own limits. No rate-limit
  headers were observed on them.

## What this means for emukeep

1. **The channel must be an explicit per-emulator setting.** EmuDeck gives a mixed set of channels without
   saying so:
   - nightly PCSX2;
   - flip-flopping DuckStation;
   - rc Azahar when an rc is newest;
   - Canary Ryubing;
   - an RPCS3 build pinned four months back.

   emukeep should record per emulator `stable | prerelease`. It should resolve stable through
   `/releases/latest` (GitHub), `projects/Ryubing` (Forgejo) or the RPCS3 update API.
2. **Fetch a candidate without touching the installed build.**
   - Download into an emukeep-owned dir, for example `~/.local/share/emukeep/candidates/<emu>/<version>/`.
   - Check the GitHub digest, the RPCS3 checksum, or the Ryubing size.
   - For zips and tarballs, extract inside that dir.
   - AppImages and the Ryubing `publish/Ryujinx` run from any path, so `check-update` can launch the
     candidate directly.
   - Promote it with a rename onto the install path. Keep the replaced file as `<name>.previous` for rollback.
3. **Identify the installed version by sha256 against release digests.** No AppImage needs to run.
   Store the resolved version in emukeep's state after each promotion, because rolling tags
   (DuckStation `latest`/`preview`) and zipped assets can't be identified afterwards.
4. **Don't call EmuDeck's `*_install` for downloads.** It overwrites in place and rewrites launchers and
   `.desktop` files. For RPCS3 it is a no-op. emukeep only needs EmuDeck's install paths, because ES-DE and
   the launchers point there.
