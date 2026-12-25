//! 用一场会的转写重放实时纪要（文字会发给配置里的大模型）：
//! cargo run --example live_minutes -- <transcript.json> <输出目录> [最多几分钟]
//! 按「每 45 秒一次」切，不真的等；打印每次的耗时和字数，不打印内容。
use tingo_engine::{config, i18n, live_minutes as lm, summarize, transcript::Transcript};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let tr = Transcript::load(std::path::Path::new(&a[1])).unwrap();
    let out = std::path::Path::new(&a[2]);
    let limit = a.get(3).map_or(u64::MAX, |m| m.parse::<u64>().unwrap() * 60_000);
    let cfg = config::load(&config::default_path());
    eprintln!("模型 {}", cfg.llm.model);
    let mut notes = lm::Notes::default();
    let (mut sent, mut got, mut calls, mut failed, mut slow) = (0, 0, 0, 0, 0f64);
    let began = std::time::Instant::now();
    let lines: Vec<_> = tr.sentences.iter().filter(|s| s.start_ms < limit).collect();
    let mut i = 0;
    let mut failures = 0;
    while i < lines.len() {
        let end = lines[i].start_ms + 45_000;
        let due = lines[i..].iter().take_while(|s| s.start_ms < end).count();
        let sizes: Vec<usize> = lines[i..i + due].iter().map(|s| s.text.chars().count()).collect();
        let take = lm::batch_len(&sizes, failures);
        let part = &lines[i..i + take];
        let clock = |ms: u64| format!("{:02}:{:02}", ms / 60_000, ms / 1000 % 60);
        let text: Vec<String> = part.iter().map(|s| format!("[{}] 说话人{}：{}", clock(s.start_ms), s.speaker + 1, s.text)).collect();
        let batch = lm::Batch { text: &text.join("\n"), from_ms: part[0].start_ms, upto_ms: part[take - 1].start_ms };
        let lang = i18n::Lang::Zh;
        let t = std::time::Instant::now();
        let mut ask = |p: &str| {
            calls += 1;
            sent += p.chars().count();
            let r = summarize::chat(&cfg.llm, "你是会议记录员，正在开会的同时整理一份给参会的人扫一眼的实时纪要。只输出要求的格式，不要任何解释。", p, false, |_| {}, |_| {});
            got += r.as_ref().map_or(0, |r| r.chars().count());
            r
        };
        let r = lm::update_with(&mut ask, &notes, &batch, &cfg.hotwords, lang);
        let s = t.elapsed().as_secs_f64();
        slow = slow.max(s);
        match r {
            Ok(n) => {
                notes = n;
                i += take;
                failures = 0;
            }
            Err(e) => {
                failed += 1;
                failures += 1;
                eprintln!("失败：{e}");
                if failures > 4 {
                    break;
                }
            }
        }
        eprintln!("{} {s:.1}s 聊过 {} 决定 {} 待办 {} 共 {} 字", clock(batch.upto_ms), notes.past.len(), notes.decisions.len(), notes.todos.len(), notes.markdown(lang).chars().count());
        std::fs::write(out.join("live.md"), notes.markdown(lang)).unwrap();
        std::fs::write(out.join("live.json"), serde_json::to_string(&notes).unwrap()).unwrap();
    }
    let n = calls.max(1);
    eprintln!("调用 {calls} 次，失败 {failed}，发出 {sent} 字，收到 {got} 字，平均 {:.1}s，最慢 {slow:.1}s", began.elapsed().as_secs_f64() / f64::from(n));
}
