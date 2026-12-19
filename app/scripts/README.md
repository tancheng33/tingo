# Tingo 发布流程 / Release workflow

日常开发走短分支和 PR。合并到 `main` 前保持分支最新，解决所有评审讨论，并等待 `test`、`app`、`windows` 三项通过。独立维护时无需第二人审批。

在项目根目录执行下面的命令。需要 Python 3.11+、Git 和已登录的 GitHub CLI。脚本在临时目录获取 `tancheng33/tingo` 的 `main`，不会提交当前工作区的修改。两个阶段都不会发布正式版。

## 1. 准备版本 PR

```sh
python3 app/scripts/release.py check
python3 app/scripts/release.py prepare 0.7.0 --dry-run
python3 app/scripts/release.py prepare 0.7.0
```

版本号用不带 v 的三段数字。前两条命令只在本机检查，第三条从远端主分支创建版本分支，更新 Python、前端、Rust 和 Tauri 的 9 个文件，创建或复用同名里程碑并提交版本 PR。已有标签或 Release 时会停止。

用 `bug` 和 `enhancement` 区分反馈类型。功能合并后，把对应 Issue 放进计划发布的里程碑，标上 `pending-release`。完整解决问题的 PR 可以用 `Closes #编号`，仍需跟进的用 `Refs #编号`。合并版本 PR 后，等待 **main 上该提交的 CI** 全部通过。

## 2. 在签名 Mac 上创建草稿

首次准备请先完成下方的签名、公证和更新密钥配置。使用 Apple 芯片 Mac，安装项目的 Rust 工具链、Node 22 和 package.json 指定的 pnpm。只需运行以下两条命令中的一条。

```sh
python3 app/scripts/release.py draft --notes /path/to/bilingual-notes.md
# 或使用 GitHub 自动生成的更新说明
python3 app/scripts/release.py draft
```

脚本从同一提交的 CI 下载 Windows 安装包，在本机构建并公证 macOS 应用，生成更新签名、清单和校验文件，运行两个更新验证测试。上传前再次核对主分支与 CI，最后检查 GitHub 草稿的目标提交及 7 个文件的 SHA-256。若中途失败，先检查 Releases 中有无不完整草稿，勿直接发布或覆盖。

## 3. 手动验收并发布

- [ ] 从草稿下载 DMG 和 EXE，在各自平台上检查安装、启动、录音和转写，确认应用内版本正确。
- [ ] 核对更新说明、两个平台的下载链接和签名。应用内说明取自 `latest.json`，应在打包前定稿。
- [ ] 确认草稿验证成功后，在 GitHub 人工发布为 Latest。检查已发布清单和从上一版升级的效果。

正式版发布后，`release-milestone.yml` 按标签匹配里程碑，清除其中条目的 `pending-release` 标签。没有未完成条目时自动关闭里程碑，否则保留供维护者复核。预发布版不触发此操作。

---

# macOS release signing

The normal Tauri config uses ad-hoc signing for local development. Official builds use `tauri.release.conf.json` and the Developer ID Application identity installed in the login keychain. `build.rs` signs the embedded recorder with the same identity and hardened runtime.

From `app/`:

```sh
npm run release:mac
```

Once per Mac, store notarization credentials interactively (never commit a password or private key):

```sh
xcrun notarytool store-credentials tingo-notary --apple-id YOUR_APPLE_ID --team-id 9YJL5M4BY8
```

Enter an Apple Account app-specific password at the secure prompt. Then notarize the generated DMG:

```sh
bash scripts/notarize-macos.sh src-tauri/target/release/bundle/dmg/Tingo_0.5.0_aarch64.dmg
```

Use the actual version's filename. The script waits for acceptance, staples the ticket, checks Gatekeeper, and prints the final checksum. Generate release checksums **after** stapling. A signed build alone is not a notarized release. Keep signing assets and credentials outside the repository.

## In-app updates (v0.5.2+)

The desktop shell uses the official Tauri updater. It downloads and verifies a version-bound signature, keeps the package in memory until the user selects **Restart and update**, and checks the engine is idle before installation. Closing the app before installation discards the in-memory package; it can be downloaded again. No updater installation commands are exposed through the local HTTP service.

The private updater key is stored outside this repository at `~/.config/tingo-signing/updater.key` (mode 0600). Back it up securely: existing apps trust its public key in `tauri.conf.json`. Never replace the key on routine releases. `TAURI_SIGNING_PRIVATE_KEY` may override the **file path** and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` the password. Ordinary development builds do not require the key; official builds do.

After `npm run release:mac` and DMG notarization, run:

```sh
python3 scripts/prepare-update.py --notes /path/to/release-notes.md
```

This requires accepted Apple notarization. It staples the app, recreates `Tingo.app.tar.gz` from the stapled app, signs it with `--app-version`, and writes `latest.json` plus checksums.

The same run signs the Windows installer and adds it to `latest.json` as `windows-x86_64`, so build it first with `pnpm release:windows` (same version), or pass the CI artifact with `--windows-installer /path/Tingo_<version>_x64-setup.exe`. The script stops if the installer is missing or named for another version; `--skip-windows` publishes a macOS-only release, which Windows apps treat as no update. The NSIS installer itself is the Windows update package; the app runs it in passive mode and it relaunches Tingo.

Upload the DMG, archive, Windows installer, both `.sig` files, `latest.json` and `checksums.txt` to the same version's **draft** GitHub release, then publish as latest. The app checks `https://github.com/tancheng33/tingo/releases/latest/download/latest.json`; do not mark a release latest before all assets are uploaded.

To validate a finalized artifact without touching the installed app:

```sh
TINGO_UPDATE_TEST_ARCHIVE=/absolute/path/Tingo.app.tar.gz \
TINGO_UPDATE_TEST_MANIFEST=/absolute/path/latest.json \
cargo +1.95.0 test --manifest-path src-tauri/Cargo.toml --lib signed_archive_install_and_tamper_rejection -- --ignored
```

The test rejects altered bytes and a mismatched version, installs into a temporary fixture, and checks both the resulting Apple signature and stapled ticket.

For the Windows entry (runs on macOS; it verifies but does not install):

```sh
TINGO_UPDATE_TEST_INSTALLER=/absolute/path/Tingo_<version>_x64-setup.exe \
TINGO_UPDATE_TEST_MANIFEST=/absolute/path/latest.json \
cargo +1.95.0 test --manifest-path src-tauri/Cargo.toml --lib signed_windows_installer_verifies_and_rejects_tampering -- --ignored
```

A production update refuses to install while any engine task or directory switch is active. Updates to a protected Applications folder may require macOS administrator authorization; cancellations are reported and the app stays open.
