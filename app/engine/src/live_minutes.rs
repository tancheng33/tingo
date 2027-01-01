//! 实时纪要：开会时扫一眼就知道「正在聊什么、聊过什么、定了什么」，不是正式纪要的草稿。
//!
//! - 正在聊：当前话题，一句结论加几条要点，约 45 秒更新一次；
//! - 已经聊过：每个话题一行（标题、时间、结论），要点收起来。话题多了就把相邻、相近的合并；
//! - 决定和待办：只放明确说定的事。
//!
//! 模型每次只写当前话题，决定和待办只报新增和改动，其余由程序保管：
//! 回复短、更新快，旧内容不会被模型漏抄，界面也只动变了的地方。
//! （以前让模型每次重写决议、待办、风险并「保留已有的」，78 分钟的会写出 2.2 万字，比正式纪要还长。）
//! 会议结束后照常用整场转写写正式纪要。

use chrono::Datelike;
use serde::Serialize;

use crate::config::LlmConfig;
use crate::i18n::Lang;
use crate::summarize;

/// 两次更新至少隔这么久（秒）
const INTERVAL_S: f64 = 45.0;
/// 本机的大模型和语音识别抢算力，隔久一点
const LOCAL_INTERVAL_S: f64 = 120.0;
/// 一直失败时最多隔这么久（秒）再试
const MAX_RETRY_S: f64 = 360.0;
/// 第一次整理前至少要说了这么多字，太少写不出东西
pub const FIRST_CHARS: usize = 200;
/// 开录这么久（秒）后，第一次整理也不必等够 FIRST_CHARS
pub const FIRST_WAIT_S: f64 = 90.0;
/// 之后每次至少有这么多新字才更新
pub const MIN_NEW_CHARS: usize = 80;
/// 一次最多交给模型这么多字；攒多了分几次，失败重试时也不会越发越长
const MAX_BATCH_CHARS: usize = 6000;
const MIN_BATCH_CHARS: usize = 1500;
/// 当前话题最多留几条要点
const MAX_POINTS: usize = 5;

/// 离上次更新多久后再更新。`failures` 是连续失败次数，`took_s` 是上次等模型用了多久
pub fn wait_s(failures: u32, took_s: f64, local: bool) -> f64 {
    let base = if local { LOCAL_INTERVAL_S } else { INTERVAL_S };
    if failures > 0 {
        return (base * f64::from(1u32 << (failures - 1).min(4))).min(MAX_RETRY_S);
    }
    // 模型慢就少更新几次，别让它一直在跑
    base.max(took_s * 2.0)
}

/// 这次交给模型前几句：不超过上限，至少一句。连续失败时每次减半，太长写不完的也能写成
pub fn batch_len(chars: &[usize], failures: u32) -> usize {
    let max = (MAX_BATCH_CHARS >> failures.min(4)).max(MIN_BATCH_CHARS);
    let mut sum = 0;
    let n = chars.iter().take_while(|&&c| { sum += c; sum <= max }).count();
    n.max(1).min(chars.len())
}

/// 「已经聊过」最多几个话题：一小时内 8 个，之后每小时多 3 个，最多 14 个
fn past_limit(upto_ms: u64) -> usize {
    (8 + 3 * (upto_ms / 3_600_000) as usize).min(14)
}

const SYSTEM_ZH: &str = "你是会议记录员，正在开会的同时整理一份给参会的人扫一眼的实时纪要。只输出要求的格式，不要任何解释。";
const SYSTEM_EN: &str = "You are a minute-taker keeping live notes that people in the meeting can take in at a glance. Output only the requested format, with no explanations.";

const PROMPT_ZH: &str = "会议还在进行。{today}
之前聊过的话题（已经记好，不要再写）：
{past}

正在聊的话题：
{now}

已经记下的决定：
{decisions}

已经记下的待办：
{todos}

之后新说的话：
{lines}

请按下面的格式输出：
## 正在聊
### 话题名 [开始时间]
结论：一句话说清这个话题聊到哪了、倾向是什么（不超过 40 字）
- 要点（不超过 30 字）[12:07]
## 决定
- 新：内容 [12:07]
## 待办
- 新：事项｜负责人｜截止 [12:07]

要求：
1. 正在聊：先接着写上面那个「正在聊的话题」，开始时间不变，把新内容揉进去重写，只留最重要的 2～4 条要点，不是每句话一条。话题是一段几分钟到十几分钟的讨论：追问、举例、细节都算同一个话题；只有明显换了一件事，才在它后面另起一个 ###，开始时间写换话题的那一刻。最后一个 ### 是现在正在聊的。寒暄、找座位、调设备这类杂事不单独成话题；还没进正题时才照实写一个。
2. 话题名要具体（「报价单什么时候发」，不是「业务讨论」）；结论写内容本身，不写「大家讨论了……」。
3. 决定：会上新拍板的事：选了哪个方案、定了什么时间、改了什么规则（「先做安卓版」「周报改成双周报」）。一场会通常只有几条到十几条，大多数时候这次没有新的。传达文件、重申常规要求（「注意保密」「抓紧推进」）、提议、个人看法、还在商量的都不算；谁要去做什么写进待办，不要在决定里再写一遍。和已记下的说的是同一件事，就改那一条，不要另加。已经记下的不要重复；要改写「- D2：改后的内容 [时间]」，被推翻了写「- D2：删除」；没有新增和改动就写「无」。
4. 待办：有人答应去做、被交代去做，或者说定了会后要去做的具体的事（「回头我把合同发你」），写法同上（改用编号「T2」）；日常职责和泛泛的「要加强」不算。负责人只写转写里说出来的名字，不知道就写「未定」，不要写「说话人1」；没说截止就写「未定」。
5. 不同对象的决定、不同人各自承担的任务或分期交付的任务，逐条新增。只有明确变更或取消原事项时才用原编号。
6. 只依据转写，不编造；听错的专有名词按上下文改正。{glossary}";

const PROMPT_EN: &str = "The meeting is still going. {today}
Topics already covered (saved, don't write them again):
{past}

The topic being discussed:
{now}

Decisions noted so far:
{decisions}

Action items noted so far:
{todos}

What has been said since:
{lines}

Output exactly this format:
## Now
### Topic name [start time]
Gist: one sentence on where this topic stands and which way it is leaning (at most 25 words)
- Point (at most 18 words) [12:07]
## Decisions
- New: content [12:07]
## Action Items
- New: task | owner | due [12:07]

Rules:
1. Now: first continue the topic being discussed above, keeping its start time; rewrite it with the new content folded in, keeping only the 2-4 most important points, not one per remark. A topic is a stretch of several minutes: follow-up questions, examples and details belong to the same topic. Only when the discussion clearly moves to something else, add another ### after it, starting at the moment it changed. The last ### is what is being discussed right now. Small talk, seating and equipment set-up are not topics of their own, unless the meeting hasn't got going yet.
2. Topic names are specific (\"When the quote goes out\", not \"Business discussion\"); the gist states the substance, not \"they discussed...\".
3. Decisions: what this meeting newly settled: which option, what date, what rule changed (\"Android first\", \"reports go fortnightly\"). A whole meeting usually has a few to a dozen; most updates have none. Relayed documents, reminders of routine requirements (\"keep it confidential\"), proposals, personal views and anything still being weighed don't count; what someone will do goes in the action items only. If it is about the same thing as a noted decision, change that one instead of adding another. Don't repeat noted ones; to change one write \"- D2: new content [time]\", if it was overturned write \"- D2: delete\"; write \"None\" when there is nothing new or changed.
4. Action items: specific things someone agreed to do, was told to do, or that were settled as follow-ups (\"I'll send you the contract\"), written the same way (numbered \"T2\"); routine duties and vague \"we should do better\" don't count. Owner is a name said in the transcript, otherwise \"TBD\", never \"Speaker 1\"; due is \"TBD\" if not said.
5. Add separate entries for different target groups, individual assignments and distinct delivery dates. Use an existing number only to revise or cancel that item.
6. Use only the transcript and make nothing up. Fix misheard proper nouns from context.{glossary}

Write in English.";

const MERGE_ZH: &str = "下面是一场会议按时间顺序聊过的 {n} 个话题。分得有点碎，请把相邻、说的是同一件事的合并，合并到 {max} 个左右，不要并得更少。

{list}

每行输出一个合并后的话题，格式：
起始编号-结束编号｜话题名｜结论

要求：编号从 1 到 {n} 连续、不重叠、不遗漏；只能合并相邻的，不相干的不要硬凑，合并后一个话题不超过 15 分钟；没合并的写成「3-3｜…」，照抄；话题名具体，结论一句话不超过 40 字，保留最重要的结果；不要编造。";

const MERGE_EN: &str = "These are the {n} topics a meeting covered, in order. They are a little fragmented: merge neighbouring ones about the same thing, down to about {max}, not fewer.

{list}

Output one merged topic per line:
first number-last number | topic name | gist

Rules: numbers run from 1 to {n} with no overlap and no gap; only merge neighbours, never force unrelated ones together, and keep a merged topic under 15 minutes; an unmerged topic is written \"3-3 | ...\" unchanged; names are specific, the gist is one sentence of at most 25 words keeping the most important outcome; make nothing up. Write in English.";

/// 一条要点、决定
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Item {
    /// 界面靠它认出是不是同一条，只动变了的
    pub id: u32,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ms: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Todo {
    pub id: u32,
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub owner: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub due: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ms: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Topic {
    pub id: u32,
    pub title: String,
    pub start_ms: u64,
    pub gist: String,
    pub points: Vec<Item>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Notes {
    pub now: Option<Topic>,
    pub past: Vec<Topic>,
    pub decisions: Vec<Item>,
    pub todos: Vec<Todo>,
    #[serde(skip)]
    last_id: u32,
    /// 上次问过合并之后有几个话题；再多出来才问，免得没并成时每次更新都白问一遍
    #[serde(skip)]
    merge_asked_at: usize,
}

/// 新说的话：排好的文字，和它从第几毫秒到第几毫秒
pub struct Batch<'a> {
    pub text: &'a str,
    pub from_ms: u64,
    pub upto_ms: u64,
}

fn clock(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

/// 「12:07」「1:02:03」→ 毫秒
fn parse_clock(t: &str) -> Option<u64> {
    let p: Vec<u64> = t.trim().split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    match p[..] {
        [m, s] => Some((m * 60 + s) * 1000),
        [h, m, s] => Some((h * 3600 + m * 60 + s) * 1000),
        _ => None,
    }
}

/// 取出文字里的时间戳：去掉所有 [12:07]，返回剩下的字和第一个时间
fn take_time(t: &str) -> (String, Option<u64>) {
    let (mut out, mut ms, mut rest) = (String::new(), None, t);
    while let Some(a) = rest.find('[') {
        let Some(b) = rest[a..].find(']').map(|b| a + b) else { break };
        let inner = rest[a + 1..b].split(['-', '–', '~', ',', '，', '、']).next().unwrap_or("");
        match parse_clock(inner) {
            Some(x) => {
                ms = ms.or(Some(x));
                out.push_str(&rest[..a]);
            }
            None => out.push_str(&rest[..=b]),
        }
        rest = &rest[b + 1..];
    }
    out.push_str(rest);
    (out.replace("**", "").trim().to_string(), ms)
}

/// 「标签：内容」里的内容；标签不对返回 None
fn after_label<'a>(t: &'a str, labels: &[&str]) -> Option<&'a str> {
    let t = t.trim_start_matches("**");
    let label = labels.iter().find(|l| t.get(..l.len()).is_some_and(|h| h.eq_ignore_ascii_case(l)))?;
    let rest = t[label.len()..].trim_start_matches("**").trim_start();
    rest.strip_prefix('：').or_else(|| rest.strip_prefix(':')).map(|r| r.trim_start_matches("**").trim())
}

fn is_none(t: &str) -> bool {
    matches!(t.trim().trim_end_matches(['。', '.']).to_lowercase().as_str(), "" | "无" | "暂无" | "none" | "n/a")
}

/// 没说定的负责人、截止留空，界面不显示
fn known(t: &str) -> String {
    let t = t.trim();
    let l = t.to_lowercase();
    if is_none(t) || matches!(l.as_str(), "未定" | "待定" | "未知" | "不明" | "tbd" | "-") || l.starts_with("说话人") || l.starts_with("speaker") {
        String::new()
    } else {
        t.to_string()
    }
}

/// 只有跟踪话题和要点的界面标识时才允许近似匹配。
fn similar(a: &str, b: &str) -> bool {
    let grams = |t: &str| {
        let c: Vec<char> = t.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
        let mut g: Vec<(char, char)> = c.windows(2).map(|w| (w[0], w[1])).collect();
        g.sort_unstable();
        g.dedup();
        g
    };
    let (a, b) = (grams(a), grams(b));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let both = a.iter().filter(|x| b.binary_search(x).is_ok()).count();
    2 * both * 100 >= 75 * (a.len() + b.len())
}

/// 新增决定和待办只忽略句末句号。保留组名、否定词、小数点和其他有意义的差异。
fn entry_text(text: &str) -> &str {
    text.trim_end_matches(['。', '.']).trim_end()
}

/// 模型这次写的一个话题，还没和手上的对上号
#[derive(Default)]
struct Written {
    title: String,
    start: Option<u64>,
    gist: String,
    points: Vec<(String, Option<u64>)>,
}

/// 决定、待办的一行：新增、改第几条、删第几条
enum Change<'a> {
    New(&'a str),
    Edit(usize, &'a str),
    Delete(usize),
}

/// 「D2：内容」→ (2, 内容)
fn numbered(t: &str, letter: char) -> Option<(usize, &str)> {
    let t = t.trim_start_matches("**");
    let r = t.strip_prefix(letter).or_else(|| t.strip_prefix(letter.to_ascii_lowercase()))?;
    let digits = r.len() - r.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let body = r[digits..].trim_start_matches('*').trim_start();
    let body = body.strip_prefix(['：', ':'])?.trim_start_matches(['*', ' ']).trim();
    Some((r[..digits].parse().ok()?, body))
}

fn change(line: &str, letter: char) -> Option<Change<'_>> {
    let t = line.trim().strip_prefix(['-', '*'])?.trim();
    if is_none(t) {
        return None;
    }
    if let Some(r) = after_label(t, &["新增", "新", "New"]) {
        // 「新：T2：内容」：是新增，顺手编的号不要
        let r = numbered(r, letter).map_or(r, |(_, body)| body);
        return (!is_none(r)).then_some(Change::New(r));
    }
    if let Some((n, body)) = numbered(t, letter) {
        let word = take_time(body).0.to_lowercase();
        return match word.trim_end_matches(['。', '.']) {
            "删除" | "delete" | "deleted" => Some(Change::Delete(n)),
            "" => None,
            _ => Some(Change::Edit(n, body)),
        };
    }
    Some(Change::New(t))
}

fn todo_parts(body: &str) -> (String, String, String, Option<u64>) {
    let (t, ms) = take_time(body);
    let mut p = t.split(['｜', '|']).map(str::trim);
    let text = p.next().unwrap_or("").to_string();
    let owner = known(p.next().unwrap_or(""));
    let due = known(p.next().unwrap_or(""));
    (text, owner, due, ms)
}

impl Notes {
    pub fn is_empty(&self) -> bool {
        self.now.is_none()
    }

    fn id(&mut self) -> u32 {
        self.last_id += 1;
        self.last_id
    }

    /// 存进会议文件夹的整份文字
    pub fn markdown(&self, lang: Lang) -> String {
        let ts = |ms: Option<u64>| ms.map(|m| format!(" [{}]", clock(m))).unwrap_or_default();
        let topic = |t: &Topic| {
            let points: String = t.points.iter().map(|p| format!("- {}{}\n", p.text, ts(p.ms))).collect();
            format!("### {} [{}]\n{}\n{points}", t.title, clock(t.start_ms), t.gist)
        };
        let none = lang.pick("无\n", "None\n").to_string();
        let list = |v: Vec<String>| if v.is_empty() { none.clone() } else { v.concat() };
        let todo = |t: &Todo| {
            let who: Vec<&str> = [t.owner.as_str(), t.due.as_str()].into_iter().filter(|x| !x.is_empty()).collect();
            let who = if who.is_empty() { String::new() } else { lang.pick("（{}）", " ({})").replace("{}", &who.join(lang.pick("，", ", "))) };
            format!("- {}{who}{}\n", t.text, ts(t.ms))
        };
        format!(
            "## {}\n{}\n## {}\n{}\n## {}\n{}\n## {}\n{}",
            lang.pick("正在聊", "Now"),
            list(self.now.iter().map(topic).collect()),
            lang.pick("已经聊过", "Covered so far"),
            list(self.past.iter().map(topic).collect()),
            lang.pick("决定", "Decisions"),
            list(self.decisions.iter().map(|d| format!("- {}{}\n", d.text, ts(d.ms))).collect()),
            lang.pick("待办", "Action Items"),
            list(self.todos.iter().map(todo).collect()),
        )
    }
}

/// 用模型的回复更新纪要；没写出当前话题时返回 None，原纪要不动
pub fn apply(notes: &Notes, reply: &str, batch: &Batch) -> Option<Notes> {
    let reply = summarize::strip_think(reply, false).replace("\r\n", "\n");
    let mut next = notes.clone();
    // 模型编出来的、比会议还晚的时间不要
    let real = |ms: Option<u64>| ms.filter(|&m| m <= batch.upto_ms + 60_000);
    let mut section = 0;
    let mut topics: Vec<Written> = Vec::new();
    let (mut decisions, mut todos) = (Vec::new(), Vec::new());
    for line in reply.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(h) = line.strip_prefix("### ") {
            if section == 1 {
                let (title, ms) = take_time(h);
                let title = title.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches(['.', '、', '．']).trim();
                topics.push(Written { title: if title.is_empty() { h.trim().into() } else { title.into() }, start: real(ms), ..Default::default() });
            }
        } else if let Some(h) = line.strip_prefix("## ") {
            let h = h.trim().to_lowercase();
            section = [["正在聊", "now"], ["决定", "decision"], ["待办", "action"]].iter().position(|n| n.iter().any(|n| h.starts_with(n))).map_or(0, |i| i + 1);
        } else if section == 1 {
            let Some(t) = topics.last_mut() else { continue };
            if let Some(p) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
                if let Some(g) = after_label(p, &["结论", "Gist"]) {
                    t.gist = take_time(g).0;
                } else if !is_none(p) {
                    let (text, ms) = take_time(p);
                    t.points.push((text, real(ms)));
                }
            } else if let Some(g) = after_label(line, &["结论", "Gist"]) {
                t.gist = take_time(g).0;
            }
        } else if section == 2 {
            decisions.extend(change(line, 'D'));
        } else if section == 3 {
            todos.extend(change(line, 'T'));
        }
    }
    topics.retain(|t| !t.gist.is_empty() || !t.points.is_empty());
    if topics.is_empty() {
        return None;
    }

    for (i, Written { title, start, gist, points }) in topics.into_iter().enumerate() {
        let prev = next.now.take();
        // 第一个是接着写的那个话题；模型漏了它、直接写新话题时（开始时间落在新说的话里），旧的照样留下
        let same_topic = i == 0 && prev.as_ref().is_some_and(|p| start.is_none_or(|s| s < batch.from_ms || s <= p.start_ms) || similar(&title, &p.title));
        let (id, start_ms, old) = match prev {
            Some(p) if same_topic => (p.id, p.start_ms, p.points),
            prev => {
                let after = prev.as_ref().map_or(0, |p| p.start_ms);
                next.past.extend(prev);
                (next.id(), start.unwrap_or(batch.from_ms).max(after), Vec::new())
            }
        };
        let skip = points.len().saturating_sub(MAX_POINTS);
        let points = points
            .into_iter()
            .skip(skip)
            .map(|(text, ms)| {
                let known = old.iter().find(|o| o.text == text || (ms.is_some() && o.ms == ms && similar(&o.text, &text)));
                Item { id: known.map_or_else(|| next.id(), |o| o.id), text, ms }
            })
            .collect();
        next.now = Some(Topic { id, title, start_ms, gist, points });
    }

    // 编号对应这批之前的列表。先处理所有改动和删除，再用最终内容判断新增项是否重复。
    let mut gone = Vec::new();
    let mut added = Vec::new();
    for c in decisions {
        match c {
            Change::Delete(n) => gone.extend(notes.decisions.get(n.wrapping_sub(1)).map(|d| d.id)),
            Change::Edit(n, body) if (1..=notes.decisions.len()).contains(&n) => {
                let (text, ms) = take_time(body);
                let d = &mut next.decisions[n - 1];
                (d.text, d.ms) = (text, real(ms).or(d.ms));
            }
            Change::Edit(_, body) | Change::New(body) => added.push(body),
        }
    }
    next.decisions.retain(|d| !gone.contains(&d.id));
    for body in added.drain(..) {
        let (text, ms) = take_time(body);
        if !text.is_empty() && !next.decisions.iter().any(|d| entry_text(&d.text) == entry_text(&text)) {
            let id = next.id();
            next.decisions.push(Item { id, text, ms: real(ms) });
        }
    }

    gone.clear();
    for c in todos {
        match c {
            Change::Delete(n) => gone.extend(notes.todos.get(n.wrapping_sub(1)).map(|t| t.id)),
            Change::Edit(n, body) if (1..=notes.todos.len()).contains(&n) => {
                let (text, owner, due, ms) = todo_parts(body);
                if !text.is_empty() {
                    let t = &mut next.todos[n - 1];
                    *t = Todo { id: t.id, text, owner, due, ms: real(ms).or(t.ms) };
                }
            }
            Change::Edit(_, body) | Change::New(body) => added.push(body),
        }
    }
    next.todos.retain(|t| !gone.contains(&t.id));
    for body in added {
        let (text, owner, due, ms) = todo_parts(body);
        let duplicate = |t: &Todo| t.owner == owner && t.due == due && entry_text(&t.text) == entry_text(&text);
        if !text.is_empty() && !next.todos.iter().any(duplicate) {
            let id = next.id();
            next.todos.push(Todo { id, text, owner, due, ms: real(ms) });
        }
    }
    Some(next)
}

/// 合并后的话题最多这么长；再长就是把不相干的凑在一起了
const MAX_MERGED_MS: u64 = 15 * 60_000;

/// 按模型说的「1-3｜话题｜结论」合并聊过的话题，`end_ms` 是最后一个话题的结束时间。
/// 合并后的要点就是原来各话题的结论，点开不会是一长串。编号不连续、有遗漏或没变少就不动
fn merge(past: &[Topic], reply: &str, end_ms: u64) -> Option<Vec<Topic>> {
    let reply = summarize::strip_think(reply, false);
    let mut out: Vec<Topic> = Vec::new();
    let mut next = 1;
    for line in reply.lines().map(|l| l.trim().trim_start_matches("- ")).filter(|l| !l.is_empty()) {
        let p: Vec<&str> = line.split(['｜', '|']).map(str::trim).filter(|x| !x.is_empty()).collect();
        let [range, title, gist] = p[..] else { continue };
        let (a, b) = range.split_once(['-', '–', '~']).unwrap_or((range, range));
        let (a, b): (usize, usize) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
        if a != next || b < a || b > past.len() {
            return None;
        }
        next = b + 1;
        let group = &past[a - 1..b];
        let end = past.get(b).map_or(end_ms, |t| t.start_ms);
        if a == b || end.saturating_sub(group[0].start_ms) > MAX_MERGED_MS {
            out.extend_from_slice(group);
        } else {
            let point = |t: &Topic| Item { id: t.id, text: format!("{}：{}", t.title, t.gist), ms: Some(t.start_ms) };
            out.push(Topic {
                id: group[0].id,
                title: take_time(title).0,
                start_ms: group[0].start_ms,
                gist: take_time(gist).0,
                points: group.iter().map(point).collect(),
            });
        }
    }
    (next == past.len() + 1 && out.len() < past.len()).then_some(out)
}

fn today(lang: Lang) -> String {
    let d = chrono::Local::now().date_naive();
    match lang {
        Lang::Zh => {
            let w = ["一", "二", "三", "四", "五", "六", "日"][d.weekday().num_days_from_monday() as usize];
            format!("今天是 {}（星期{w}）。", d.format("%Y-%m-%d"))
        }
        Lang::En => format!("Today is {}.", d.format("%A, %Y-%m-%d")),
    }
}

/// 给模型的提示词。`lines` 是新说的话，一行一段「[分:秒] 说话人：内容」
pub fn prompt(notes: &Notes, lines: &str, hotwords: &[String], lang: Lang) -> String {
    let none = lang.pick("（无）", "(none)").to_string();
    let list = |v: Vec<String>| if v.is_empty() { none.clone() } else { v.join("\n") };
    let words: Vec<&str> = hotwords.iter().map(|w| w.trim()).filter(|w| !w.is_empty()).collect();
    let glossary = if words.is_empty() {
        String::new()
    } else {
        match lang {
            Lang::Zh => format!("\n专有名词的正确写法：{}。", words.join("、")),
            Lang::En => format!("\nCorrect spellings of proper nouns: {}.", words.join(", ")),
        }
    };
    let now = notes.now.iter().map(|t| {
        let points: String = t.points.iter().map(|p| format!("\n- {}{}", p.text, p.ms.map(|m| format!(" [{}]", clock(m))).unwrap_or_default())).collect();
        format!("### {} [{}]\n{}{}{points}", t.title, clock(t.start_ms), lang.pick("结论：", "Gist: "), t.gist)
    });
    let or_tbd = |x: &str| if x.is_empty() { lang.pick("未定", "TBD").to_string() } else { x.to_string() };
    // 转写放最后填：里面就算出现 {glossary} 这样的字也不会被替换
    lang.pick(PROMPT_ZH, PROMPT_EN)
        .replace("{today}", &today(lang))
        .replace("{past}", &list(notes.past.iter().map(|t| format!("- [{}] {}", clock(t.start_ms), t.title)).collect()))
        .replace("{now}", &list(now.collect()))
        .replace("{decisions}", &list(notes.decisions.iter().enumerate().map(|(i, d)| format!("D{}{}{}", i + 1, lang.pick("：", ": "), d.text)).collect()))
        .replace("{todos}", &list(notes.todos.iter().enumerate().map(|(i, t)| format!("T{}{}{}｜{}｜{}", i + 1, lang.pick("：", ": "), t.text, or_tbd(&t.owner), or_tbd(&t.due))).collect()))
        .replace("{glossary}", &glossary)
        .replace("{lines}", lines)
}

fn merge_prompt(past: &[Topic], max: usize, lang: Lang) -> String {
    let list: Vec<String> = past.iter().enumerate().map(|(i, t)| format!("{}｜[{}] {}｜{}", i + 1, clock(t.start_ms), t.title, t.gist)).collect();
    lang.pick(MERGE_ZH, MERGE_EN).replace("{n}", &past.len().to_string()).replace("{max}", &max.to_string()).replace("{list}", &list.join("\n"))
}

/// 把新说的话交给模型，返回更新后的纪要
pub fn update(cfg: &LlmConfig, notes: &Notes, batch: &Batch, hotwords: &[String], lang: Lang) -> Result<Notes, String> {
    let local = summarize::is_ollama(cfg);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(if local { 300 } else { 120 });
    let mut ask = |p: &str| summarize::live_chat(cfg, lang.pick(SYSTEM_ZH, SYSTEM_EN), p, local, deadline);
    update_with(&mut ask, notes, batch, hotwords, lang)
}

/// `ask` 把提示词发给模型、拿回复
pub fn update_with(ask: &mut dyn FnMut(&str) -> Result<String, String>, notes: &Notes, batch: &Batch, hotwords: &[String], lang: Lang) -> Result<Notes, String> {
    let reply = ask(&prompt(notes, batch.text, hotwords, lang))?;
    let mut next = apply(notes, &reply, batch).ok_or_else(|| {
        crate::i18n::tr("大模型这次回的格式不对", "The model's reply wasn't in the expected format").to_string()
    })?;
    let limit = past_limit(batch.upto_ms);
    let end_ms = next.now.as_ref().map_or(batch.upto_ms, |t| t.start_ms);
    if next.past.len() > limit && next.past.len() > next.merge_asked_at {
        // 一次多并两个，免得每来一个新话题就合并一次。没并成不算失败，这次的更新照样要
        if let Some(past) = ask(&merge_prompt(&next.past, limit - 2, lang)).ok().and_then(|r| merge(&next.past, &r, end_ms)) {
            next.past = past;
        }
        next.merge_asked_at = next.past.len();
    }
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: Batch = Batch { text: "[05:00] 说话人1：下周三前发报价。", from_ms: 300_000, upto_ms: 400_000 };

    fn first() -> Notes {
        let r = "## 正在聊\n### 报价单什么时候发 [00:10]\n结论：倾向下周三前发\n- 客户催了两次 [01:00]\n- 价格还要核一遍 [02:00]\n## 决定\n- 新：下周三前发报价 [02:10]\n## 待办\n- 新：核对价格｜小王｜周二 [02:20]\n- 新：约客户｜说话人2｜未定 [02:30]";
        apply(&Notes::default(), r, &Batch { text: "", from_ms: 0, upto_ms: 180_000 }).unwrap()
    }

    #[test]
    fn the_first_reply_fills_every_part() {
        let n = first();
        let now = n.now.as_ref().unwrap();
        assert_eq!((now.title.as_str(), now.start_ms, now.gist.as_str(), now.points.len()), ("报价单什么时候发", 10_000, "倾向下周三前发", 2));
        assert_eq!((n.decisions[0].text.as_str(), n.decisions[0].ms), ("下周三前发报价", Some(130_000)));
        assert_eq!((n.todos[0].owner.as_str(), n.todos[0].due.as_str()), ("小王", "周二"));
        assert_eq!((n.todos[1].owner.as_str(), n.todos[1].due.as_str()), ("", ""), "说话人编号会变，不当负责人");
        let md = n.markdown(Lang::Zh);
        assert!(md.contains("### 报价单什么时候发 [00:10]") && md.contains("- 核对价格（小王，周二） [02:20]") && md.contains("## 已经聊过\n无"), "{md}");
    }

    #[test]
    fn continuing_a_topic_keeps_its_id_and_untouched_items() {
        let n = first();
        let m = apply(&n, "## 正在聊\n### 报价单发送时间 [00:10]\n结论：定了周三\n- 客户催了两次 [01:00]\n- 周三上午发 [05:00]\n## 决定\n无\n## 待办\n无", &B).unwrap();
        let (a, b) = (n.now.as_ref().unwrap(), m.now.as_ref().unwrap());
        assert_eq!((a.id, a.points[0].id, m.past.len()), (b.id, b.points[0].id, 0));
        assert_ne!(a.points[1].id, b.points[1].id);
        assert_eq!((&m.decisions, &m.todos), (&n.decisions, &n.todos), "模型没提的决定和待办原样留着");
    }

    #[test]
    fn a_new_topic_moves_the_old_one_to_the_past() {
        let n = first();
        let both = "## 正在聊\n### 报价单什么时候发 [00:10]\n结论：定了周三\n- 周三上午发 [05:00]\n### 部署放哪里 [05:40]\n结论：还没定\n- 考虑机房 [05:50]";
        let m = apply(&n, both, &B).unwrap();
        assert_eq!((m.past.len(), m.past[0].gist.as_str(), m.now.as_ref().unwrap().title.as_str()), (1, "定了周三", "部署放哪里"));
        // 模型漏写了原来的话题，直接写新的：原来的照样留下
        let only = "## 正在聊\n### 部署放哪里 [05:40]\n结论：还没定\n- 考虑机房 [05:50]";
        let m = apply(&n, only, &B).unwrap();
        assert_eq!((m.past.len(), m.past[0].gist.as_str(), m.now.unwrap().start_ms), (1, "倾向下周三前发", 340_000));
    }

    #[test]
    fn decisions_and_todos_are_edited_by_number() {
        let n = first();
        let head = "## 正在聊\n### 报价单什么时候发 [00:10]\n结论：改到周五\n";
        let m = apply(&n, &format!("{head}## 决定\n- D1：改到周五前发报价 [05:00]\n- 新：改到周五前发报价\n- D9：另找一家供应商 [99:00]\n## 待办\n- **T1**：删除\n- T2：约客户见面｜小李｜周四\n- 新：T3：订会议室｜未定｜未定\n- 新：T3 芯片选型｜未定｜未定"), &B).unwrap();
        assert_eq!(m.decisions.len(), 2, "重复的不再加，编号不对的当新增：{:?}", m.decisions);
        assert_eq!((m.decisions[0].id, m.decisions[0].text.as_str()), (n.decisions[0].id, "改到周五前发报价"));
        assert_eq!(m.decisions[1].ms, None, "比会议还晚的时间是编的");
        assert_eq!(m.todos[0].owner, "小李");
        assert_eq!(m.todos[1..].iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["订会议室", "T3 芯片选型"], "新增里的编号去掉，像编号的词留着");
    }

    #[test]
    fn separate_assignments_keep_their_owners_and_deadlines() {
        let start = "## 正在聊\n### 本周安排 [05:00]\n结论：各自跟进\n## 待办\n";
        let first = apply(&Notes::default(), &format!("{start}- 新：提交周报｜小张｜周五 [05:01]\n- 新：提交周报｜小王｜周五 [05:02]"), &B).unwrap();
        assert_eq!(first.todos.iter().map(|t| t.owner.as_str()).collect::<Vec<_>>(), ["小张", "小王"]);
        let next = apply(&first, &format!("{start}- 新：提交周报｜小王｜周五 [05:11]\n- 新：提交周报｜小王｜下周五 [05:12]"), &B).unwrap();
        assert_eq!(&next.todos[..2], &first.todos);
        assert_eq!(next.todos.len(), 3);
        assert_eq!(next.todos[2].due, "下周五");
        let edited = apply(&next, &format!("{start}- T2：提交周报｜小陈｜周四 [05:15]"), &B).unwrap();
        assert_eq!(edited.todos.len(), 3);
        assert_eq!(edited.todos[1].id, first.todos[1].id);
        assert_eq!(edited.todos[1].owner, "小陈");
    }

    #[test]
    fn a_small_word_or_number_can_change_a_decision() {
        let reply = "## 正在聊\n### 灰度安排 [05:00]\n结论：分组开放\n## 决定\n\
            - 新：本周五开放一组用户的新功能权限 [05:01]\n\
            - 新：本周五开放二组用户的新功能权限 [05:02]\n\
            - 新：本周五开放一组用户的新功能权限。 [05:03]";
        let n = apply(&Notes::default(), reply, &B).unwrap();
        assert_eq!(n.decisions.len(), 2);
        assert!(n.decisions[1].text.contains("二组"));
        let reply = "## Now\n### Rollout [05:00]\nGist: Confirmed settings\n## Decisions\n\
            - New: Enable automatic updates for managed devices\n\
            - New: Do not enable automatic updates for managed devices\n\
            - New: Set the limit to 1.5 GB\n- New: Set the limit to 15 GB\n\
            ## Action Items\n- New: Verify group 1 | Amy | Friday\n- New: Verify group 2 | Amy | Friday";
        let n = apply(&Notes::default(), reply, &B).unwrap();
        assert_eq!((n.decisions.len(), n.todos.len()), (4, 2));
    }

    #[test]
    fn compare_additions_after_numbered_changes_even_when_they_come_first() {
        let reply = "## 正在聊\n### 报价 [00:10]\n结论：确认\n\
            ## 决定\n- 新：下周三前发报价 [05:00]\n- D1：删除\n\
            ## 待办\n- 新：核对价格｜小王｜周二\n- T1：核对价格｜小李｜周二\n- T2：｜未定｜未定";
        let prev = first();
        let n = apply(&prev, reply, &B).unwrap();
        assert_eq!(n.decisions.len(), 1);
        assert_eq!(n.decisions[0].ms, Some(300_000));
        assert_eq!(n.todos.iter().map(|t| t.owner.as_str()).collect::<Vec<_>>(), ["小李", "", "小王"]);
        assert_eq!(n.todos[1], prev.todos[1]);
    }

    #[test]
    fn a_malformed_reply_keeps_the_notes() {
        for bad in ["好的，我来整理。", "## 正在聊\n### 定价", "## 决定\n- 新：涨价", ""] {
            assert!(apply(&first(), bad, &B).is_none(), "{bad}");
        }
    }

    #[test]
    fn neighbouring_topics_are_merged_into_short_ones() {
        let t = |i: u32| Topic { id: i, title: format!("话题{i}"), start_ms: u64::from(i) * 60_000, gist: "好".into(), points: vec![Item { id: 100 + i, text: format!("要点{i}"), ms: None }] };
        let past: Vec<Topic> = (1..=4).map(t).collect();
        let m = merge(&past, "<think>想想</think>1-1｜改了名｜改了\n2-4｜合并后｜都定了", 300_000).unwrap();
        assert_eq!((m.len(), m[0].title.as_str(), m[1].id, m[1].points.len()), (2, "话题1", 2, 3));
        assert_eq!((m[1].points[1].text.as_str(), m[1].points[1].ms), ("话题3：好", Some(180_000)));
        // 凑成一大块的不要，别的照样合并
        let long: Vec<Topic> = past.iter().cloned().map(|t| Topic { start_ms: t.start_ms * 10, ..t }).collect();
        assert!(merge(&long, "1-1｜a｜b\n2-4｜合并后｜都定了", 3_000_000).is_none());
        assert_eq!(merge(&long, "1-1｜a｜b\n2-3｜凑的｜b\n4-4｜a｜b", 3_000_000), None);
        assert_eq!(merge(&past, "1-2｜a｜b\n3-4｜凑的｜b", 9_000_000).unwrap().len(), 3);
        for bad in ["1-2｜a｜b", "1-2｜a｜b\n4-4｜c｜d", "1-3｜a｜b\n3-4｜c｜d", "1-9｜a｜b", "1-1｜a｜b\n2-2｜a｜b\n3-3｜a｜b\n4-4｜a｜b", "好的"] {
            assert!(merge(&past, bad, 300_000).is_none(), "{bad}");
        }

        // 合并没成也不丢这次的更新，而且同样多的话题不再反复问
        let notes = Notes { past: (1..=9).map(t).collect(), now: Some(t(10)), last_id: 200, ..Default::default() };
        let mut asked = 0;
        let mut ask = |p: &str| {
            asked += 1;
            Ok(if p.contains("分得有点碎") { "不会".into() } else { "## 正在聊\n### 话题10 [10:00]\n结论：新结论".to_string() })
        };
        let n = update_with(&mut ask, &notes, &Batch { text: "", from_ms: 700_000, upto_ms: 800_000 }, &[], Lang::Zh).unwrap();
        assert_eq!((n.past.len(), n.now.as_ref().unwrap().gist.as_str()), (9, "新结论"));
        update_with(&mut ask, &n, &Batch { text: "", from_ms: 800_000, upto_ms: 900_000 }, &[], Lang::Zh).unwrap();
        assert_eq!(asked, 3);
    }

    #[test]
    fn failures_back_off_and_shrink_the_batch() {
        assert_eq!((wait_s(0, 5.0, false), wait_s(0, 40.0, false), wait_s(0, 5.0, true)), (45.0, 80.0, 120.0));
        assert_eq!([1, 2, 3, 4, 9].map(|f| wait_s(f, 5.0, false)), [45.0, 90.0, 180.0, 360.0, 360.0]);
        let lines = [1000; 100];
        assert_eq!([0, 1, 2, 9].map(|f| batch_len(&lines, f)), [6, 3, 1, 1]);
        assert_eq!((batch_len(&[9000, 10], 0), batch_len(&[10, 10], 0), batch_len(&[], 0)), (1, 2, 0));
    }

    #[test]
    fn english_replies_and_prompts_work() {
        let r = "<think>hm</think>## Now\n### Pricing [00:10]\n**Gist:** Leaning to ship Friday\n- Client asked twice [01:00]\n## Decisions\n- New: Ship by Friday [02:00]\n## Action Items\n- New: Send quote | Amy | Friday [02:10]";
        let n = apply(&Notes::default(), r, &B).unwrap();
        assert_eq!((n.now.as_ref().unwrap().gist.as_str(), n.todos[0].owner.as_str()), ("Leaning to ship Friday", "Amy"));
        let p = prompt(&n, "{glossary}", &["Tingo".into()], Lang::En);
        assert!(p.contains("D1: Ship by Friday") && p.contains("T1: Send quote｜Amy｜Friday") && p.contains("proper nouns: Tingo") && p.contains("{glossary}"));
        assert!(n.markdown(Lang::En).contains("- Send quote (Amy, Friday) [02:10]"));
    }

    #[test]
    fn the_past_goes_to_the_model_as_titles_only() {
        let mut n = first();
        n.past.push(Topic { title: "接口对接".into(), gist: "已经定稿的结论".into(), ..Default::default() });
        let p = prompt(&n, B.text, &["星河科技".into()], Lang::Zh);
        assert!(p.contains("- [00:00] 接口对接") && !p.contains("已经定稿的结论") && p.contains("D1：下周三前发报价") && p.contains("专有名词的正确写法：星河科技"));
    }
}
