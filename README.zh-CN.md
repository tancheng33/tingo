<p align="center"><img src="brand/tingo-icon.svg" width="120" alt="Tingo"></p>

<h1 align="center">Tingo 听过</h1>

<p align="center"><b>开过的会，都听过。</b><br>适用于 Windows 和 Mac 的开源 AI 会议纪要工具。录音默认在本地转成文字，点击纪要中的时间戳就能回听原话。</p>

<p align="center">
  <a href="https://github.com/tancheng33/tingo/releases/latest"><img src="https://img.shields.io/badge/%E4%B8%8B%E8%BD%BD-Windows%20%7C%20macOS-1f4bff" alt="下载 Windows 和 macOS 版"></a>
  <img src="https://img.shields.io/badge/license-MIT-34c6f4" alt="MIT">
  <a href="https://tancheng33.github.io/tingo/"><img src="https://img.shields.io/badge/%E4%B8%BB%E9%A1%B5-tancheng33.github.io%2Ftingo-555" alt="主页"></a>
  <a href="README.md"><img src="https://img.shields.io/badge/README-English-555" alt="English"></a>
</p>

<p align="center">
  <b><a href="https://tancheng33.github.io/tingo/#download">下载 Windows 或 Mac 版</a></b> ·
  <a href="https://tancheng33.github.io/tingo/guides/free-meeting-notes.html#sample">免安装试听两分钟</a> ·
  <a href="https://tancheng33.github.io/tingo/guides/transcription-benchmark.html">三款语音模型实测</a>
</p>

<p align="center">
  <a href="https://tancheng33.github.io/tingo/assets/tingo.mp4">
    <img src="docs/assets/tingo-film.jpg" width="880" alt="一个提议，两种声音，三版方案。点击播放 Tingo 宣传片。"><br>
    <b>▶ 播放 20 秒宣传片《开过的会，都听过。》</b>
  </a>
</p>

录下腾讯会议、飞书、Zoom 里的声音和你自己的麦克风，默认在你的电脑上转成文字、分清谁说了什么，再交给你自己选的大模型整理成纪要：议题、决议、带负责人和截止日期的待办、风险，讨论了"为什么"时还会画一张**每个分支都绑着原话的鱼骨图**。

<p align="center"><img src="docs/screenshots/zh/demo.gif" width="880" alt="演示：跨会议搜索、点回原话、鱼骨图展开引用、看着纪要一节一节写出来"></p>

- **录音默认不出本机**：识别、区分说话人都在本地完成，不上传录音。纪要可以用 DeepSeek、通义千问这类接口，也可以用本地 Ollama，全程断网。在线识别需要你主动开启，开启后每句话的音频片段会发给你选择的服务，详见[识别模型可以换](#识别模型可以换)。
- **中英文可以混着说**，桌面版默认使用 X-ASR zh-en，开会时夹杂英文术语也不用切换语言。纪要会把「下周三」「月底」按会议日期换算成具体日子。
- **结论有出处**：纪要里每一条都带时间戳，点一下跳回录音那一秒；鱼骨图会统计每个分支引用了多少原文，一句都对不上的直接标出来，一眼看出谁在说空话。
- **界面、纪要和导出都支持中英文**，中文会议也能直接出英文纪要。
- **桌面安装包约 13 MB**，识别模型在首次使用时单独下载。无需安装 Python 和 ffmpeg。

如果你在找 **Otter.ai、Granola、Fireflies、飞书妙记、通义听悟、讯飞听见** 的本地、开源、免费替代，或者想要一个**默认不上传录音的 AI 会议记录工具**，Tingo 就是为这个做的。

> [查看两分钟示例会议的纪要](src/tingo/sample/纪要.md) · [查看转写原文](src/tingo/sample/transcript.json)。示例和截图均使用虚构数据。

[下载最新版](https://github.com/tancheng33/tingo/releases/latest) · 每个版本改了什么见 [Releases](https://github.com/tancheng33/tingo/releases)。

[试听两分钟示例，点时间戳核对纪要](https://tancheng33.github.io/tingo/guides/free-meeting-notes.html) · [本地录音转文字](https://tancheng33.github.io/tingo/guides/offline-transcription.html) · [飞书妙记开源替代](https://tancheng33.github.io/tingo/guides/feishu-minutes-alternative.html)

## 功能

### 原因分析鱼骨图：一眼看出哪条是空话

会上讨论了"为什么"——转化率为什么掉了、项目为什么延期——纪要里就会多一张鱼骨图。每个分支都绑着它依据的原话，点开能看到是谁在几分几秒说的，点时间戳跳回去听。

每个分支会统计引用了几段、多少字的原文：大模型给的时间戳在转写里对不上的，标成**无原文依据**（红色）；引用太少的标成**依据很少**（橙色）。会上有人凭感觉下的结论，在图上一眼就能看出来。

<p align="center"><img src="docs/screenshots/zh/fishbone.png" width="820" alt="鱼骨图：每个分支绑着原话"></p>

鱼骨图可以一键导出成 [Excalidraw](https://excalidraw.com) 画板，接着改、拿去汇报：

<p align="center"><img src="docs/screenshots/zh/excalidraw.png" width="720" alt="导出到 Excalidraw 的鱼骨图"></p>

### 边开会边出纪要

录音时每两分钟把新说的话交给大模型，录音页的「实时纪要」里随时能看到一份速记版：一句话总结、议题、决议、待办和风险，点时间戳跳回实时转写里的那句。前面的议题定下来就不再改，长会议也更新得快；结束录音后照常用整场转写写一份正式纪要。不需要的话在 设置 → 大模型 里关掉。

### 不用等：录完就能开下一场

结束录音后，转写和纪要在后台进行，首页马上可以开下一场会。侧边栏能看到每个任务进行到哪一步；点进会议，能看着大模型一节一节写纪要。写纪要默认不让模型深度思考，一小时的会几十秒就写好；想让负责人、截止日期更准，可以在 设置 → 大模型 里打开「深度思考」。

<p align="center"><img src="docs/screenshots/zh/home.png" width="49%" alt="首页：后台任务"> <img src="docs/screenshots/zh/generating.png" width="49%" alt="纪要生成过程"></p>

### 闪退也不丢：录音和实时转写边录边存

录音时原始音轨（`system.wav`、`mic.wav`）持续写入磁盘；每识别出一句、以及整场重新聚类修正说话人后，实时转写都会落盘到会议目录的 `.live-transcript.json`。如果 Tingo 闪退或被强制结束，下次启动会自动把残留音频恢复成 `录音.wav`、把已识别出的文字恢复成 `transcript.json` / `转写.md`，并把会议标记为中断；最多只丢强制结束瞬间正在识别的那一句。之后可以打开会议点「开始转写」把恢复出的整段录音重新转写，或点「接着录」再录一段并自动接成一场。

### 搜得到会上说过的每一句话

在会议列表里搜关键词，会把所有会议的转写都翻一遍，列出命中的原话，点一句就跳到那场会的那一秒。纪要末尾的「人名与术语」会列出正确写法和误听写法（比如「历史工单」被听成「历史中单」），搜索时两种写法都能找到。勾选想保留的词，点「加入所选热词」，也可以直接点「全部加入热词」。只会保存正确写法，已有热词会自动跳过。

### 谁说了什么

边录边转：录音时就在识别，结束后几秒出完整转写。按声纹区分说话人；不想一个个改名，可以让 AI 根据"王总你看呢"这类称呼和自我介绍猜出谁是谁，每个名字都附上依据。猜名时显示状态和实时耗时；保留已填写的名字，确认后保存，也可选择保存并重新生成纪要。

点时间戳就能跳到原录音回听，播放时当前发言会高亮。

如果一句话记错了人，打开 **转写**，点这段话旁的 **标记说话人**。逐句试听后，勾选要修改的片段，选一个已有的名字或新增说话人。如果同一个人被识别成了两位，也可以把两人的全部发言合并到一个名字下。保存会更新转写，已有纪要可按需重新生成。

**跨会议声纹记忆（桌面版 v0.8.0 起）** 默认关闭。先回听并核对发言归属，征得本人同意后，在「改名与声纹」填写姓名、勾选「记住声音」并确认。每人至少需要 4 秒清晰发言。首次保存会开启匹配。新录音或导入文件转写完成后，声纹只提供候选姓名。请回听核对，在「改名与声纹」点选姓名并保存，才会写入转写。已有纪要需重新生成才会反映这次改名。录音嘈杂、发言太短或多人声音相近时可能认不出或认错，请在分享纪要前核对。

声纹保存在本机配置目录的 `voices-v1.json`，与会议文件分开。「设置 → 声纹记忆」可以暂停匹配或单独忘记声音。删除会议不会删除声纹，忘记声音也不会改写历史会议。若使用在线大模型，转写中的姓名会随文字发送给该服务。

**全场纠错（桌面版 v0.8.0 起）** 在「转写」选中错词后点「纠错」，或打开「全场纠错」输入原词和正确写法。逐句精确查找，区分大小写。根据说话人、时间和上下文勾选要改的地方，按需加入热词、重新生成纪要。「撤销上次纠错」可逐次还原转写，已加热词和已有纪要单独保留。原文片段随纠错记录保存在 `transcript.json`，分享时请使用导出功能。

桌面端录音时关窗，录音会在后台继续。点 Mac 程序坞或 Windows 任务栏里的 Tingo 就能回来。退出应用会停止录音。会议软件退出、或者连续 10 分钟没人说话（可以调），录音会自动结束并截掉末尾的空白。

<p align="center"><img src="docs/screenshots/zh/transcript.png" width="820" alt="转写：区分说话人"></p>

### 导出与分享

- **PDF**：A4 排版，保留鱼骨图的问题、分支和说明，适合直接分享。
- **Word**：可以接着改的 .docx，发给领导最常用的格式。
- **SRT 字幕**：带说话人的逐句字幕，可以配进会议录屏。
- **Obsidian**：一场会一篇笔记，日期、时长、参会人写在属性里，鱼骨图存成 Excalidraw 画板嵌在笔记里；可以设成生成纪要后自动存。
- **飞书 / 钉钉 / 企业微信**：贴一个群机器人的 webhook，一键推送到群里。
- **Markdown**：复制粘贴到任何地方。

导出的鱼骨图不附带引用原话、引用统计和引用时间戳；PDF、Word 也不附带「人名与术语」。这些信息仍保留在应用内，方便核对和搜索。

<p align="center"><img src="docs/screenshots/zh/pdf.png" width="820" alt="导出 A4 PDF"></p>

### 纪要历史版本

重新生成成功或编辑保存时，旧纪要会自动保留。点击「历史版本」，在左侧选择保存时间，右侧查看内容；生成失败不会覆盖原来的纪要。

历史版本也支持 PDF、Word、存到 Obsidian、复制 Markdown 和推送到群。导出文件带版本标识，不会覆盖当前版；SRT 使用整场会议的转写，不随纪要版本变化。可单独删除不需要的旧版，确认删除后无法恢复，不影响当前纪要。

历史从启用此功能后开始保留，无法找回此前已覆盖的内容。

### 会议多了也好管

- **标签和归档**：按项目、会议类型打标签，会议列表按标签筛选；开完的会归档收起，搜索时照样能找到。
- **批量操作**：在会议列表里多选，一次加标签、归档或删除。
- **改标题**：随手改成好记的名字，不影响会议文件夹。
- **接着录、合并会议**。桌面端重启时会尝试恢复中断前已写入的音轨。点「接着录」，计时器会计入已知的前段时长，录完自动接成一场。分开录的几段也可以在会议列表里多选合并。
- **删除可恢复**：删除会议、只删录音都是移到废纸篓，后悔了还能拿回来。
- **管理空间**：设置里能看到录音占了多少、哪几场会最占地方；可以一键删掉 N 天前（或只删已归档）会议的录音，转写和纪要都保留。

### 识别模型可以换

新安装的桌面版在中文和英文界面下都默认使用 **X-ASR zh-en**，能识别中文、英文和中英混说，自动添加标点并处理英文大小写。如果你在设置里选过模型，升级时会保留这个选择。

可以在 **设置 → 识别模型** 下载和切换其他本地模型。纯中文会议可选占用内存较少的 Paraformer-large，纯英文会议可选 Parakeet。需要识别日语、韩语或粤语时可选 SenseVoice。想让识别模型直接使用人名、项目代号等热词，可选 Fun-ASR-Nano。

macOS 26 及以上还可以选 **Apple Speech**，用系统自带的语音识别：先把会议语言设成「中文」或「英文」，再点「检查／安装」准备系统语言模型。模型由 macOS 下载和管理，音频同样在本机识别；说话人区分仍由 Tingo 的声纹模型完成。系统不支持时会说明原因，随时可以切回原来的引擎。

#### 在线识别（第三方）

本地模型下方还有「在线识别（第三方）」。默认仍用本机模型，不切换的话识别完全在本机完成。

- **怎么工作**：VAD 切出的每句话，音频片段会上传到你配置的服务，由它返回文字；VAD 切句、每句时间戳、声纹和说话人聚类仍在本机完成。在线模型自带标点，但不提供逐句时间戳和说话人，这些由 Tingo 在本地生成。
- **不用下大模型**：首次使用只需下载 VAD 和声纹基础模型（约 30 MB），不需要下载约 644 MB 的本地识别模型。
- **支持的服务**：任何 OpenAI 兼容的 `POST {base_url}/audio/transcriptions`（multipart：`file` + `model`，Bearer 鉴权）。预设「硅基流动 SiliconFlow」：Base URL `https://api.siliconflow.cn/v1`，默认模型 `Qwen/Qwen3-ASR-1.7B`，也可以填 `TeleAI/TeleSpeechASR`、`FunAudioLLM/SenseVoiceSmall` 或任意模型名；「自定义（OpenAI 兼容）」可以填其他服务。接口地址必须使用 `https://`；只有本机回环地址（`localhost` / `127.0.0.1`）允许 `http://`。
- **速度和费用**：实测 Qwen/Qwen3-ASR-1.7B 识别 53 秒中文会议录音，约 1.3 秒返回带标点的文字，约 ¥0.00022/秒（约 ¥0.79/小时）。
- **测试与切回**：设置里的「测试连接」会发一小段内置语音样例（不会发用户录音）验证地址、Key 和模型。目前在线识别仅在桌面版（Rust 引擎）可用，命令行 Python 版暂未接入（配置字段会保留，不会丢）。想换回本地，点在线识别卡片上的「切回本机识别」（或本地模型上的「使用」）即可，在线配置会保留，下一次转写生效。

<p align="center"><img src="docs/screenshots/zh/online-recognition.png" width="620" alt="设置：在线识别（第三方）"></p>
<p align="center"><img src="docs/screenshots/zh/online-recording.png" width="820" alt="录音页：在线识别音频上传提示"></p>

<p align="center"><img src="docs/screenshots/zh/settings.png" width="820" alt="设置：识别模型"></p>

## 安装

### 桌面 App（推荐）

在 [GitHub Releases](https://github.com/tancheng33/tingo/releases/latest) 的 Assets 中选择安装包。

| 平台 | 系统要求 | 安装方式 |
| --- | --- | --- |
| Windows | Windows 10 1809 或更高版本、Windows 11，均需 x64 | 运行 `Tingo_x.y.z_x64-setup.exe`。安装包尚未做代码签名，SmartScreen 可能会提示。详见 [Windows 版说明](app/WINDOWS.md) |
| Mac | Apple 芯片，macOS 13 及以上。录系统声音需要 macOS 15 及以上 | 打开 `Tingo_x.y.z_aarch64.dmg`，把 Tingo 拖入「应用程序」。官方 Mac 版已签名并通过 Apple 公证 |

首次打开时，新手引导会下载 X-ASR zh-en、语音检测和声纹模型。国内镜像约 645 MB，Hugging Face 和 GitHub 官方源约 644 MB。下载中断可以续传，下载完成后即可离线转写。

新手引导还会让你试录 3 秒确认权限，接入大模型，再看一场内置的示例会议。

第一次录音时，macOS 会请求「麦克风」和「屏幕与系统录音」权限（录对方的声音要用到后者），允许即可。

有新版本时，侧边栏的版本号旁边会亮起提示（侧边栏收起时显示在「设置」图标上）。点击下载，签名校验通过后选「重启并更新」，会议、历史版本和配置都保留。Mac 用户也可以下载新的 DMG 拖进「应用程序」替换。

### 命令行

命令行版基于 Python（FunASR），适合放进脚本、批量处理录音。需要 Python 3.11+ 和 ffmpeg：

```bash
brew install ffmpeg
uv tool install git+https://github.com/tancheng33/tingo      # 或 pipx install git+…
tingo doctor                                                 # 检查环境
```

```bash
tingo record -t 周会 -w "林舟,注册转化"     # 录音（系统声音 + 麦克风），Ctrl+C 结束，自动出纪要
tingo run ~/Downloads/项目评审.mp4          # 处理已有的录音或录屏
tingo summarize ~/Documents/Tingo/2026-10-28_1400_复盘 -s "林舟,陈默"   # 改说话人名字后重新生成纪要
tingo push ~/Documents/Tingo/2026-10-28_1400_复盘                       # 推送到群
tingo ui                                                     # 打开图形界面
```

每场会议一个文件夹，默认在 `~/Documents/Tingo/`，桌面 App 和命令行共用。桌面版可在 **设置 → 存储** 选择其他目录，保存后立即生效，无需重启。默认将录音、转写、纪要及历史版本复制到新的空文件夹，显示进度并校验文件，原目录保留；也可以只切换目录，之后切回查看旧会议。正在录音或处理会议时不能切换。识别模型的位置不变。

目录结构：

```
2026-10-28_1400_注册转化复盘/
├── 录音.m4a          # 16 kHz 单声道，1 小时约 30 MB
├── 转写.md
├── transcript.json   # 结构化转写
└── 纪要.md
```

## 配置大模型

转写不需要大模型，生成纪要需要。任何 OpenAI 兼容接口都可以，在设置里点选，带连接测试：

| 选择 | 说明 |
|---|---|
| DeepSeek、通义千问（百炼） | 填 API Key 即可。实测 76 分钟的会，DeepSeek V4 Flash 约 50 秒出纪要 |
| 本机中转（Magpie、CC Switch） | 打开后自动探测，一键选用，模型从列表里挑 |
| 本地 Ollama | 全程不出本机，不需要 Key。本地模型上下文较短，长会议会自动分段提炼再合并 |
| 自定义 | 任意 OpenAI 兼容地址，或 Anthropic（Claude）接口 |

有的模型只接受固定的温度（比如 Kimi 只认 1），Tingo 会自动处理；也可以在设置里调「温度」。

配置文件在 `~/.config/tingo/config.toml`，也可以用环境变量 `TINGO_LLM_BASE_URL`、`TINGO_LLM_API_KEY`、`TINGO_LLM_MODEL`。

识别模型的配置也在这个文件里（说明见上文「在线识别（第三方）」）：

```toml
[asr]
language = "zh"
engine = "cloud"    # local（默认，本机模型）| cloud（第三方在线识别）

[asr.cloud]
base_url = "https://api.siliconflow.cn/v1"
api_key = "sk-..."
model = "Qwen/Qwen3-ASR-1.7B"
```

也可以用环境变量 `TINGO_ASR_ENGINE`、`TINGO_ASR_BASE_URL`、`TINGO_ASR_MODEL`、`TINGO_ASR_API_KEY`。

## 隐私

- 录音和转写默认只在你的电脑上，识别模型在本地运行。
- 如果你主动选择在线识别，每句话的音频片段会上传到你配置的服务；生成纪要时，转写文字仍按原有规则发给所配置的大模型。
- 生成纪要时，**转写文字**会发给你配置的大模型接口；用本地 Ollama 的话这一步也不出本机。
- 可以手动将纪要推送到群聊，也可以设置自动保存到指定的 Obsidian 仓库。
- App 内的服务只监听 127.0.0.1，不对外开放。没有任何统计和上报。

## 工作原理

```
录音 ─┬─ 系统声音（系统原生录制）─┐
      └─ 麦克风 ──────────────────────┴─ 16 kHz 单声道，边录边按停顿切段
                                              │
          VAD 切分 → 识别（桌面版默认 X-ASR zh-en）→ 按需补标点 → CAM++ 声纹
                                              │
                    谱聚类区分说话人（全场一次，说话人编号前后一致）
                                              │
          大模型写纪要（长会议分段提炼再合并；日期按会议日换算；术语表纠正同音字）
                                              │
               鱼骨图的每个引用对照转写核实 → 纪要.md → PDF / Obsidian / 群
```

几个细节：

- **桌面版**采用 Tauri 外壳和 Rust 核心库，通过 sherpa-onnx 在本机运行 X-ASR zh-en。声纹聚类从 Python 版移植，与之逐秒对比 93.6% 一致。另见[早期 8 套识别引擎对比](spike/sherpa/RESULTS.md)。
- **外放回声**：开着扬声器开会时，麦克风会把对方的声音再录一遍。Tingo 在系统声音有人说话时压低麦克风，只在对方安静时用麦克风；双方同时说话时本地一侧会被盖掉，**戴耳机效果最好**。
- **元信息不交给模型**：纪要里的日期、时长、参会人由程序填写，模型只写内容，避免编造。
- **推理模型**：DeepSeek-R1、Qwen3 等的思考过程会被过滤，不进纪要。

## 选型和使用场景

用同一段录音复核数字、任务和负责人，再按设备与共享要求选择工具。

- [Tingo、Meetily、Otter、飞书妙记和通义听悟怎么选？](https://tancheng33.github.io/tingo/guides/meeting-tools.html)
- [腾讯会议和 Zoom 怎么录双方声音、整理会议纪要？](https://tancheng33.github.io/tingo/guides/record-online-meetings.html)
- [客户访谈怎么整理？从说话人校对到可核实的结论](https://tancheng33.github.io/tingo/guides/interview-notes.html)
- [如何把会议纪要存入 Obsidian，保留决议和鱼骨图](https://tancheng33.github.io/tingo/guides/obsidian-meetings.html)
- [两分钟中文会议录音转文字实测，三种本地模型对比](https://tancheng33.github.io/tingo/guides/transcription-benchmark.html)

## 常见问题

**怎么把腾讯会议、飞书、Zoom 的会议录下来并转成文字？**
打开 Tingo 点录音，它会同时录下系统声音（对方的声音）和你的麦克风，不用装 BlackHole 之类的虚拟声卡。会议软件自己导出的录音、录屏（m4a、mp4、mp3、wav 等）也可以直接拖进窗口。

**电脑没有麦克风也能录吗？**
能。没检测到麦克风时，麦克风开关会置灰，Tingo 只录系统声音——有扬声器的台式机同样能录到会议软件里的声音。既没有播放设备也没有麦克风的机器无法录音。

**会议录音会上传吗？**
默认不会。Tingo 在本机转写和区分说话人；只有你主动开启在线识别后，每句话的音频片段才会发给你选择的服务。提前下载好语音模型和本地 Ollama 模型后，可以断网转写并生成纪要。

**能自动生成会议纪要和待办吗？**
能。纪要按一句话总结、议题、决议、待办（负责人、截止时间）、风险整理，每条带时间戳，点一下跳回录音原话。"下周三"这类说法会换算成具体日期。

**支持哪些大模型？**
任何 OpenAI 兼容接口（DeepSeek、通义千问、OpenAI、Gemini、Kimi、智谱、本地 Ollama 等）和 Anthropic（Claude）接口。

**能区分不同的人说的话吗？**
能。Tingo 按声纹区分说话人。分错时可以在「转写」中试听、勾选片段并更正归属，也可以合并说话人。需要把更正反映到已有纪要中时，请重新生成纪要。

**英文会议能用吗？**
能。桌面版默认的 X-ASR zh-en 可以直接识别英文和中英混说，无需切换语言。界面和纪要都支持英文，中文会议也可以直接出英文纪要。

**Windows 能用吗？**
可以。Windows 桌面版通过 WASAPI 同时录制系统声音和麦克风，无需虚拟声卡，也可以直接导入已有录音。Windows N 版需要安装「媒体功能包」才能压缩录音和导入音视频。

## 已知限制

- Mac 桌面版仅支持 Apple 芯片，录系统声音需要 macOS 15 及以上。Linux 命令行版只能录麦克风。
- 多人抢话、声音相近时说话人可能分错。可以在「转写」里按句更正归属，再重新生成纪要。
- 外放时的回声处理是"让路"而不是真正的回声消除，换人处偶尔有一两个字识别错。
- 在线识别需要能连上你配置的服务；录音中途服务不可用时，可以切回本机模型后重新转写已恢复的录音。

## 路线图

- [ ] 真正的回声消除（AEC），外放也能达到耳机的效果
- [ ] 菜单栏快捷录音，会议软件启动时提醒
- [ ] 导出到飞书文档 / 钉钉文档

## 参与开发

```bash
git clone https://github.com/tancheng33/tingo && cd tingo

# 命令行 / Python 后端
uv sync
uv run pytest -m "not slow"          # 不下载模型的单元测试

# 界面（TypeScript + Vite），构建产物输出到 src/tingo/web，桌面版和 `tingo ui` 共用
cd app && pnpm install
pnpm dev                             # 浏览器打开 http://localhost:1420，接口转给 8765 端口的后端

# 桌面版（Tauri + Rust）
pnpm tauri dev                       # 开发窗口
pnpm tauri build                     # 打包 .app / .dmg
cd engine && cargo test              # Rust 核心库测试
cargo run --release --example serve -- <模型目录> <录音组件> 8765   # 只起后端，配合 pnpm dev
```

官方发布使用 `cd app && npm run release:mac`，之后提交公证并附加票据。完整步骤见 [macOS 正式发布流程](app/scripts/README.md)；普通源码构建无需发布证书。

欢迎提 Issue 和 PR。

## 致谢

- [X-ASR zh-en](https://huggingface.co/GilgameshWind/X-ASR-zh-en) 提供中英双语识别模型
- [FunASR](https://github.com/modelscope/FunASR)：语音识别、VAD、标点、说话人模型
- [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx)：桌面版的本地推理
- [Tauri](https://tauri.app)、[Excalidraw](https://excalidraw.com)
- [Meetily](https://github.com/Zackriya-Solutions/meetily)、[Hyprnote](https://github.com/fastrepl/anarlog)：本地会议助手的思路

## 改名说明

项目早期叫 jiyao（纪要）。改名后旧的命令 `jiyao`、环境变量 `JIYAO_*`、配置目录 `~/.config/jiyao/`、会议目录 `~/Documents/jiyao/` 都继续可用，不用搬数据。

## 许可

[MIT](LICENSE)
