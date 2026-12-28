# Changelog

## [0.1.25] - 2026-12-28

### Fixed
- Enter and Next answer what is highlighted on Yes/No questions.
- Final screen no longer asks to remove the medium before rebooting.

## [0.1.24] - 2026-12-27

### Changed
- Progress names the package being built and no longer sits at 10%.
- Updated to libguix 0.2.

## [0.1.23] - 2026-12-24

### Fixed
- Nonguix and PantherX installs failed on a plain Guix ISO.
- Retrying after a failed channel update failed until reboot.
- `--ssh-key` was ignored; the key now lets the primary user log in.
- Nonguix installs lacked the Wi-Fi regulatory database.

## [0.1.22] - 2026-11-26

### Fixed
- MATE and LXQt installs booted without a login screen.
- LXQt logins started an empty session.

## [0.1.21] - 2026-11-23

### Added
- Summary lists the btrfs subvolumes; banner and log show the version.

### Changed
- Partitions are referenced by UUID, not by label or device path.
- The disk is released after every install, finished or failed.
- A failed install keeps your answers and restarts from partitioning.

### Fixed
- Second install on a machine with two disks did not boot.
- Btrfs over a former ext4 or xfs partition failed to format.
- Reinstalling in the same session failed with a parted error.
- Retrying a failed btrfs install failed on the existing swap file.
- A disk still in use now stops the install with a clear message.

## [0.1.20] - 2026-11-22

### Fixed
- Sway and i3 installs booted without a login screen.
- Installs built packages that bordeaux.guix.gnu.org already had.

## [0.1.19] - 2026-11-22

### Fixed
- Sway and i3 installs failed on a nonexistent service type.

## [0.1.18] - 2026-11-22

### Added
- Next-steps note after install, pointing to Software or the commands.

### Changed
- Nonguix installs reuse the running Guix instead of rebuilding it.
- Reconfiguring a nonguix install no longer fetches channels each time.

## [0.1.17] - 2026-09-05

### Added
- Btrfs installs get a flat subvolume layout: `@`, `@home`, `@gnu`, `@swap`.
- Btrfs mounts use `compress=zstd`.

### Changed
- Btrfs swap file moves to its own subvolume, so `/` stays snapshottable.

## [0.1.16] - 2026-09-05

### Added
- XFS as a root filesystem option, next to ext4 and btrfs.

## [0.1.15] - 2026-09-05

### Changed
- Dependency updates clearing four RUSTSEC advisories in the GUI build.

## [0.1.14] - 2026-07-23

### Added
- Unattended install mode driven by flags and environment secrets.

### Fixed
- GUI Shut down button now powers the machine off.
- Reboot/Shut down clicks are acknowledged with an in-progress status.

## [0.1.13] - 2026-07-22

### Added
- Nonguix installs bake the nonguix channel into the system, shown by `guix describe`.

### Changed
- CLI shows guix's live build output under a pinned status line with an elapsed clock.

### Fixed
- Install progress bar no longer freezes partway through the guix build.
- Failed installs show guix's real error and the log path, not just the exit code.

## [0.1.12] - 2026-07-01

### Added
- Release binaries now carry SLSA build provenance.
- Security policy (SECURITY.md) and OpenSSF Scorecard badge.

### Fixed
- Updated TLS stack, closing certificate-validation advisories in the config fetch.

## [0.1.11] - 2026-07-01

### Changed
- Panther desktop installs now include the graphical Guix frontend (guix-gui).

## [0.1.10] - 2026-06-28

### Fixed
- GUI writes the full session to the installer log, same as the CLI.
- Installer log opens at interview start, capturing wizard errors too.
- Failed guix builds now log and show the build-log tail on the error screen.
- About panel: corrected author email.

## [0.1.9] - 2026-06-09

### Fixed
- Wi-Fi no longer drops mid-install: the provisioning file now persists for the session instead of being deleted.

## [0.1.8] - 2026-06-09

### Added
- GUI About panel: version, authors, source, license, and credits.

### Fixed
- Online check probes substitute servers concurrently and fails fast on unreachable hosts, so a dead server no longer stalls the check.

## [0.1.7] - 2026-06-08

### Fixed
- Wi-Fi connect waits for the link to settle before checking the internet, so a freshly-connected network is no longer falsely reported offline.

### Changed
- Online check now probes the selected mode's substitute servers, not just bordeaux.

## [0.1.6] - 2026-06-07

### Added
- Network step shows a "(connected)" marker next to the network you're already on, and selecting it skips the passphrase prompt.
- The network list shows each Wi-Fi network once (deduplicated by name), so the same SSID seen by two adapters is no longer an ambiguous duplicate; the adapter is chosen automatically when you connect.

### Fixed
- Wi-Fi connect now confirms the *chosen* network actually connected and the internet is reachable, instead of trusting overall connman state. On machines with a second Wi-Fi adapter already online this previously reported a false "connected" while leaving you offline.

## [0.1.5] - 2026-06-06

### Added
- Network connection step (Ethernet/Wi-Fi via connmanctl) in both CLI and GUI installers; auto-skips when a substitute server is already reachable.
- Keyboard layout selection in the GUI installer (first step), applied live by relaunching the compositor; revisitable until passwords are entered.

## [0.1.4] - 2026-06-04

### Added
- "Shut down" button on the installation-complete screen.

## [0.1.3] - 2026-06-03

### Added
- Graphical installer (`guix-install-gui`), an iced frontend over the same logic.
- Live, structured progress for `guix pull` / `guix system init`, in both frontends.
- In-app `system.scm` editor in the GUI.

### Changed
- Project split into a Cargo workspace; the CLI builds with no GUI dependencies.
- LUKS passphrase entered during setup, fed to `cryptsetup` without a TTY prompt.

## [0.1.2] - 2026-05-10

### Added
- GitHub Actions workflow that builds a static `x86_64-unknown-linux-musl` binary on push, PR, and tag, and attaches it to a GitHub release on `v*` tags.
- README screenshot of the installation summary, plus a fresh terminal-motif logo.

### Changed
- README Usage now distinguishes the PantherX ISO (binary pre-installed) from plain Guix (download the static binary from a release).
- README documents `--username` and `--keyboard` flags that were missing from the table.

## [0.1.1] - 2026-05-10

### Fixed
- `cow-store` overlay failure ("filesystem on /mnt/tmp/guix-inst not supported as upperdir"): mounts now happen in the host mount namespace so shepherd (PID 1) sees `/mnt`.
- `swapon` failing on btrfs with `EINVAL`: btrfs swap files are now created with `btrfs filesystem mkswapfile` (NOCOW + contiguous extents).

### Added
- `.claude/skills/guix-install-test` — interactive testing assistant for cycling install scenarios in a QEMU VM.
- `udevadm settle` between partition/format and format/mount to avoid label-resolution races.
