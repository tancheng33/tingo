//! 自动结束录音用的检测：有没有人说话的电平门限、正在运行的会议软件。

use std::collections::BTreeSet;

/// 每隔这么多秒检查一次
pub const CHECK_S: u64 = 5;
/// 任一音轨最近 5 秒的电平（track_level 的 0～1 刻度）到这么多就算有人说话
/// 0.4 ≈ -40 dB：电平刻度是 -60 dB→0、-10 dB→1。设得太低（比如 0.04 ≈ -58 dB）时麦克风的底噪就超过了，永远判不出"没人说话"
pub const VOICE_LEVEL: f32 = 0.4;
/// 因为没人说话自动结束时，音轨保留到最后有声之后这么多秒
pub const KEEP_AFTER_S: f64 = 30.0;

/// 录音文件这么久没变长（又不是暂停着）就当录音停了：录音组件卡住、或者退出了没被发现
pub const STALL_S: f64 = 90.0;

/// 录音文件有没有在变长。录音组件退出或卡住后文件停在那里，文件最后几秒的音量也就一直是停下那一刻的：
/// 那时有人在说话的话，再拿它判断"有人说话"就会永远等不到"没人说话"，录音一直挂着（实测挂了 36 小时）。
#[derive(Default)]
pub struct Growth {
    last_audio_s: f64,
    last_change: f64,
}

impl Growth {
    /// 每次检查调一次：`audio_s` 是音轨现在的长度，`now` 是录音开始后过了多少秒。返回这段时间有没有写进新的声音
    pub fn observe(&mut self, audio_s: f64, now: f64) -> bool {
        if audio_s > self.last_audio_s + 0.1 {
            self.last_audio_s = audio_s;
            self.last_change = now;
            true
        } else {
            false
        }
    }

    /// 暂停着的时间不算停住
    pub fn hold(&mut self, now: f64) {
        self.last_change = now;
    }

    /// 已经多久没写进新的声音了
    pub fn stalled_for(&self, now: f64) -> f64 {
        (now - self.last_change).max(0.0)
    }
}

/// 会议软件的进程名（比较时忽略大小写；Windows 上不带 .exe）
pub const MEETING_APPS: [&str; 17] = [
    "zoom.us",
    "Zoom",
    "腾讯会议",
    "TencentMeeting",
    "WeMeetApp",
    "Lark",
    "Feishu",
    "飞书",
    "Microsoft Teams",
    "MSTeams",
    "ms-teams",
    "Teams",
    "DingTalk",
    "钉钉",
    "Webex",
    "CiscoCollabHost",
    "Slack",
];

/// 进程列表（`ps -axo comm=` 或整理过的 tasklist，一行一个）里出现的会议软件（小写的进程名）。
/// 每行取最后一段路径来比，Windows 的 .exe 后缀去掉再比。
pub fn meeting_apps_in(ps: &str) -> BTreeSet<String> {
    let wanted: Vec<String> = MEETING_APPS.iter().map(|a| a.to_lowercase()).collect();
    ps.lines()
        .filter_map(|l| {
            let name = l.trim().rsplit(['/', '\\']).next()?.trim().to_lowercase();
            let name = name.strip_suffix(".exe").map(str::to_string).unwrap_or(name);
            wanted.contains(&name).then_some(name)
        })
        .collect()
}

/// 本机正在运行的会议软件；列不出进程时返回空
pub fn running_meeting_apps() -> BTreeSet<String> {
    meeting_apps_in(&crate::platform::process_names())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_meeting_apps_by_last_path_segment() {
        let ps = "/sbin/launchd\n/Applications/zoom.us.app/Contents/MacOS/zoom.us\n/Applications/Microsoft Teams.app/Contents/MacOS/MSTeams\n/Applications/腾讯会议.app/Contents/MacOS/腾讯会议\n/Applications/Slack.app/Contents/Frameworks/Slack Helper (Renderer).app/Contents/MacOS/Slack Helper (Renderer)\n/usr/bin/zoom.usx\n  /Applications/Feishu.app/Contents/MacOS/FEISHU  \n";
        let got: Vec<String> = meeting_apps_in(ps).into_iter().collect();
        assert_eq!(got, vec!["feishu", "msteams", "zoom.us", "腾讯会议"]);
        assert!(meeting_apps_in("").is_empty());
    }

    #[test]
    fn growth_tells_a_live_recording_from_a_stopped_one() {
        let mut g = Growth::default();
        // 正常录音：每 5 秒多 5 秒
        assert!(g.observe(5.0, 5.0) && g.observe(10.0, 10.0));
        assert_eq!(g.stalled_for(10.0), 0.0);
        // 录音组件停了：文件不再变长，"有没有新声音"一直是否，停住的时间一直涨
        assert!(!g.observe(10.0, 15.0) && !g.observe(10.0, 100.0));
        assert!(g.stalled_for(100.0) >= STALL_S);
        // 暂停期间不算停住；恢复后接着长就又算在录
        g.hold(200.0);
        assert_eq!(g.stalled_for(200.0), 0.0);
        assert!(g.observe(15.0, 205.0));
        // 一开始录音组件迟迟不写：也会停住
        let fresh = Growth::default();
        assert!(fresh.stalled_for(STALL_S) >= STALL_S);
    }

    #[test]
    fn finds_windows_meeting_apps_without_exe_suffix() {
        let names = "System Idle Process\nexplorer.exe\nZoom.exe\nWeMeetApp.exe\nC:\\Program Files\\Feishu\\Feishu.exe\nms-teams.exe\nzoomit.exe";
        let got: Vec<String> = meeting_apps_in(names).into_iter().collect();
        assert_eq!(got, vec!["feishu", "ms-teams", "wemeetapp", "zoom"]);
    }
}
