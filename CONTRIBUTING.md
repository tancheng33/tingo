# 参与 Tingo 开发

[English](#contributing-to-tingo) · [开发环境](README.zh-CN.md#参与开发) · [本地检查](#checks)

欢迎用中文或英文提交 Issue 和 PR。**一个 PR 解决一个独立问题，能单独构建、验证和回退。** 如果维护者想合并其中一项、推迟另一项，或者将来只需回退其中一项，请拆成不同的 PR。

## 动手前

- 先搜[已有 Issue](https://github.com/tancheng33/tingo/issues) 和[进行中的 PR](https://github.com/tancheng33/tingo/pulls)。小修复、补测试、改文档可以直接提 PR。
- 大型功能、跨模块重构，以及改变数据存储、联网或权限的功能，先开[功能建议](https://github.com/tancheng33/tingo/issues/new?template=feature.yml)或在相关 Issue 里讨论。写清使用场景、预期行为、影响平台和拆分计划。已有需求时，直接在原帖讨论方案。
- [报告问题](https://github.com/tancheng33/tingo/issues/new?template=bug.yml)时请提供版本、平台、复现步骤、预期和实际结果。音频问题请注明输入设备、音源和识别模型。用[示例会议](src/tingo/sample/)或虚构数据复现，公开内容中请隐去会议原文、个人信息和密钥。

## 怎样拆分 PR

从最新的 `main` 建短分支。每个 commit 聚焦一件事，说明为什么改。评审看整个 PR 的差异，把几个独立功能分成多个 commit 放在同一个 PR 里，仍然需要拆分。

| 场景 | 建议做法 |
| --- | --- |
| 修复录音中断后丢失转写 | 修复、复现测试和相关说明放在同一个 PR。无麦克风时的降级逻辑另提。 |
| 增加本地识别模型 | 可以先提交引擎与配置，再提交选择界面与用户说明。每一步都应能单独构建、测试和回退。 |
| 功能依赖重构 | 先合并不改变行为的重构。后续 PR 链接前置 PR，写明合并顺序。无关格式化、依赖升级另提。 |

预计手写改动超过 **500 行**（新增与删除相加，含测试，不计生成文件和锁文件）时，建议先讨论拆分。这个数字是参考线。紧密耦合的改动可以一起提交，请解释原因和阅读顺序。保留必要的测试与文档。

## 录音、联网和密钥

涉及录音、声纹、网络请求、凭据或存储迁移的 PR，**请在描述里单列隐私与数据影响**，供维护者专项审查。录音、转写和声纹识别只在本机进行，目前不接受上传录音的功能，包括在线语音识别。

- 列出读取、保存、发送的数据，说明接收方、触发时机、保留位置和删除方式。新增向第三方发送会议数据的功能默认关闭，用户明确启用后才可发送。
- 说明切换模式对正在进行的任务有何影响。测试本地模式、取消或断网、重试与降级，确认本地任务不会静默改用云服务。
- 切换服务地址时，防止把原服务的密钥发给新服务。验证临时环境变量不会因保存无关设置而写入磁盘。使用模拟服务和假密钥，勿在日志、截图、测试文件或前端响应中暴露密钥。
- 涉及配置或会议格式时，用旧版样本验证读取、保存和回退。共享配置要检查桌面端和 Python 端能否保留彼此的字段。

## 提交与评审

1. 按[下方命令](#checks)检查受影响的部分。修复缺陷时尽量附上修复前失败、修复后通过的回归测试。文档改动请预览渲染效果并核对链接。外部链接应直接帮助用户完成 Tingo 任务，请披露利益关系。单纯的产品推广不予收录。
2. 按 [PR 模板](.github/pull_request_template.md)说明改动范围、验证步骤、实际结果及未测项。界面变化请提供脱敏截图并检查中英文。完整解决用 `Closes #123`，部分实现或前置工作用 `Refs #123`。需要提前讨论时可以开 Draft PR。
3. 合并前同步最新 `main`，解决评审讨论，等待 `test`、`app`、`windows` 全部通过。维护者可以要求拆分后再审。版本号和安装包由维护者按[发布流程](app/scripts/README.md)单独处理。

## Contributing to Tingo

[中文](#参与-tingo-开发) · [Development setup](README.md#development) · [Local checks](#checks)

Issues and PRs are welcome in English or Chinese. **Each PR should solve one problem and be independently buildable, testable and reversible.** If a reviewer could accept one part and defer another, or revert them separately, split the PR.

### Before you start

- Search [issues](https://github.com/tancheng33/tingo/issues) and [open PRs](https://github.com/tancheng33/tingo/pulls). Small fixes, tests and documentation changes can go straight to a PR.
- Discuss large features, cross-module refactors and changes to storage, networking or permissions in an existing issue or a [feature request](https://github.com/tancheng33/tingo/issues/new?template=feature.yml) first. Describe the use case, expected behavior, platforms and proposed breakdown.
- In a [bug report](https://github.com/tancheng33/tingo/issues/new?template=bug.yml), include the version, platform, steps, expected result and actual result. For audio issues, include devices, sources and speech model. Use the [sample meeting](src/tingo/sample/) or fictional data. Keep real meeting content, personal details and credentials out of public reports.

### Scope and size

Branch from the latest `main`. Keep commits focused and explain why the change is needed. Reviewers assess the whole PR, even when independent features have separate commits.

| Scenario | Suggested split |
| --- | --- |
| Recover transcripts after an interrupted recording | Include the fix, regression test and relevant docs together. Handle missing microphones separately. |
| Add a local speech model | The engine and configuration can land first. Follow with controls and user guidance. Each step should build, pass tests and be reversible on its own. |
| A feature depends on a refactor | Land the behavior-preserving refactor first. Link prerequisites and state the merge order. Keep unrelated formatting and dependency upgrades separate. |

Above **500 handwritten lines** of additions plus deletions, including tests but excluding generated files and lockfiles, discuss a split early. This is a guideline. For tightly coupled changes, explain why they belong together and where to start reviewing. Keep the tests and documentation.

### Privacy and data review

For changes touching recordings, voice profiles, networking, credentials or migrations, **include a dedicated privacy and data section** for maintainers to review. Recording, transcription and voice matching stay on the device. We currently do not accept features that upload audio, including online speech recognition.

- Describe what is read, stored and sent, where it goes, when it moves and how users can delete it. New transfers of meeting data to third parties must be off by default and require explicit opt-in.
- Explain how switching modes affects active jobs. Test local mode, cancellation or connection loss, retries and fallbacks. A local job must never switch silently to a cloud service.
- Keep credentials scoped to the intended service when endpoints change. Check that saving unrelated preferences leaves temporary environment overrides off disk. Use mock services and dummy keys. Keep secrets out of logs, screenshots, fixtures and frontend responses.
- Test reading, saving and rolling back older meeting or configuration files. For shared configuration, check that the desktop and Python apps preserve each other's fields.

### Submission and review

1. Run the relevant [checks](#checks). For bug fixes, include a regression test that fails before the fix and passes afterward where possible. Preview documentation and check links. External links should help users complete a Tingo task. Disclose affiliations. We decline promotion-only submissions.
2. Follow the [PR template](.github/pull_request_template.md). Describe scope, verification steps, results and gaps. For UI changes, include redacted screenshots and check both languages. Use `Closes #123` for a full fix and `Refs #123` for partial or preparatory work. Open a draft for early feedback.
3. Before merging, update against `main`, resolve review discussions and wait for `test`, `app` and `windows` to pass. Maintainers may request a split. Maintainers handle version bumps and installers through the [release workflow](app/scripts/README.md).

## Checks

从仓库根目录按需运行各组命令。完整环境与平台检查见 [CI 配置](.github/workflows/ci.yml)。

Run the relevant groups from the repository root. See the [CI workflow](.github/workflows/ci.yml) for platform-specific steps.

**Python** · Python 3.11+, uv, FFmpeg

```sh
uv sync --locked
uv run python app/scripts/release.py check
uv run ruff check src tests app/scripts/release.py
uv run ruff format --check src tests app/scripts/release.py
uv run pytest -m "not slow"
```

**界面 / UI** · Node.js 22, pnpm (see [packageManager](app/package.json))

```sh
cd app
pnpm install --frozen-lockfile
pnpm build
git status --short -- ../src/tingo/web
cd ..
```

界面源码和重新生成的 `src/tingo/web/` 一起提交，包括新增和删除的资源。提交后重新构建，确认该目录没有差异。

Commit UI source and regenerated `src/tingo/web/` together, including added and removed assets. Rebuild after committing and check that the directory stays clean.

**桌面端 / Desktop** · Rust via rustup

```sh
cd app/src-tauri
cargo clippy -- -D warnings
cd ../engine
cargo test --release --lib
cd ../..
```
