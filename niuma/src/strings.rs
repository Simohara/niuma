//! Fixed interface copy. Holiday names and user-entered wishes remain data.

use crate::salary::Date;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Language {
    #[default]
    Zh,
    Ja,
    En,
}

impl Language {
    pub fn parse(code: &str) -> Option<Self> {
        match code {
            "zh" => Some(Self::Zh),
            "ja" => Some(Self::Ja),
            "en" => Some(Self::En),
            _ => None,
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::Zh => "zh",
            Self::Ja => "ja",
            Self::En => "en",
        }
    }

    pub const fn from_windows_ui_language(langid: u16) -> Self {
        match langid & 0x03ff {
            0x04 => Self::Zh,
            0x11 => Self::Ja,
            _ => Self::En,
        }
    }

    pub fn text(self, id: &str) -> &'static str {
        let index = match self {
            Self::Zh => 0,
            Self::Ja => 1,
            Self::En => 2,
        };
        STRINGS
            .iter()
            .find(|(key, _)| *key == id)
            .unwrap_or_else(|| panic!("unknown string id: {id}"))
            .1[index]
    }

    pub fn format(self, id: &str, args: &[(&str, String)]) -> String {
        let mut text = self.text(id).to_string();
        for (key, value) in args {
            text = text.replace(&format!("{{{key}}}"), value);
        }
        text
    }

    pub fn daychips(self) -> [&'static str; 7] {
        let mut days = self.text("set.daychips").split('/');
        std::array::from_fn(|_| days.next().unwrap_or_default())
    }

    pub fn date(self, date: Date) -> String {
        let weekday = self
            .text("date.weekdays")
            .split('/')
            .nth(usize::from(date.weekday()))
            .unwrap_or_default();
        self.format(
            "date.line",
            &[
                ("year", date.year.to_string()),
                ("month", format!("{:02}", date.month)),
                ("day", format!("{:02}", date.day)),
                ("weekday", weekday.to_string()),
            ],
        )
    }

    pub fn remaining(self, seconds: u64) -> String {
        self.format(
            "wish.remaining",
            &[
                ("h", (seconds / 3600).to_string()),
                ("m", (seconds % 3600 / 60).to_string()),
                ("s", (seconds % 60).to_string()),
            ],
        )
    }
}

pub const STRINGS: &[(&str, [&str; 3])] = &[
    ("punct.dot", ["·", "·", "·"]),
    ("chip.working", ["搬砖中", "稼働中", "At it"]),
    ("chip.lunch", ["回血中", "昼休み", "Lunch"]),
    ("chip.before", ["未开工", "出勤前", "Not in"]),
    ("chip.after", ["已收工", "退勤済", "Done"]),
    ("chip.off", ["躺平中", "休日", "Off"]),
    ("app.name", ["牛马鼓励器", "社畜応援機", "Cope Clock"]),
    ("btn.expand", ["展开", "開く", "Open"]),
    ("btn.collapse", ["收起", "たたむ", "Mini"]),
    (
        "date.weekdays",
        [
            "周日/周一/周二/周三/周四/周五/周六",
            "日/月/火/水/木/金/土",
            "Sun/Mon/Tue/Wed/Thu/Fri/Sat",
        ],
    ),
    ("rest.dayoff", ["休息日", "休日", "Day off"]),
    ("rest.tail", ["别回消息", "寝てよし", "Be human"]),
    ("wish.empty", ["给自己画个饼", "人参を吊るす", "Dangle a carrot"]),
    ("wish.done", ["饼居然吃上了", "やっと買える", "Carrot eaten"]),
    (
        "wish.remaining",
        ["{h} 小时 {m} 分 {s} 秒", "{h}時間{m}分{s}秒", "{h}h {m}m {s}s"],
    ),
    ("month.label", ["本月窝囊费", "今月の稼ぎ", "This month"]),
    ("tip.to_work", ["自由还剩", "始業まで", "Freedom left"]),
    ("tip.to_off", ["还得熬", "定時まで", "To freedom"]),
    (
        "tip.lunch",
        ["午休 {start}–{end}", "昼休み {start}–{end}", "Lunch {start}–{end}"],
    ),
    ("tip.saved", ["已攒 ¥{amount}", "貯金 ¥{amount}", "Saved ¥{amount}"]),
    (
        "tip.month",
        [
            "排班日按满勤算，没上的已扣掉",
            "出勤日は満額、休んだ日は除外",
            "Workdays count in full, absences don't",
        ],
    ),
    ("tip.hourly", ["时薪", "時給", "Hourly"]),
    ("tip.daily", ["一天身价", "日給", "Day rate"]),
    ("hol.updating", ["更新中…", "更新中…", "Syncing"]),
    ("hol.updated", ["假期表已更新", "祝日を更新済", "Synced"]),
    ("hol.failed", ["假期表更新失败", "祝日の更新失敗", "Sync failed"]),
    (
        "hol.soon",
        ["再熬 {days} 天放{name}", "{name}まであと{days}日", "{name} in {days}d"],
    ),
    ("hol.stale", ["点此更新假期表", "祝日を更新する", "Get holidays"]),
    (
        "ask.one",
        [
            "上个工作日没开我，上班了吗？",
            "前の出勤日、働いた？",
            "Last workday: did you work?",
        ],
    ),
    (
        "ask.many",
        [
            "{count} 个工作日没开我，上了几天？",
            "未起動の出勤日が{count}日。何日働いた？",
            "{count} workdays missed. How many worked?",
        ],
    ),
    ("ask.no", ["没上", "休み", "No"]),
    ("ask.yes", ["上了", "出勤", "Yes"]),
    ("ask.none", ["都没上", "全休", "None"]),
    ("ask.ok", ["确定", "確定", "OK"]),
    ("ask.count_suffix", ["天上了", "日出勤", "worked"]),
    ("set.salary", ["月薪", "月給", "Salary"]),
    ("set.paydays", ["计薪天数", "所定日数", "Pay days"]),
    ("set.attended", ["本月已出勤", "今月の出勤", "Worked"]),
    ("set.hours", ["上下班", "勤務時間", "Hours"]),
    ("set.lunch", ["午休", "昼休み", "Lunch"]),
    ("set.workdays", ["工作日", "出勤日", "Workdays"]),
    ("set.altweeks", ["大小周", "隔週土曜", "Alt. Sat"]),
    ("set.wish", ["饼", "人参", "Carrot"]),
    ("set.autostart", ["开机自启", "自動起動", "Startup"]),
    ("unit.yuan", ["元", "円", "¥"]),
    ("unit.days_month", ["天/月", "日/月", "d/mo"]),
    ("unit.days", ["天", "日", "d"]),
    (
        "set.daychips",
        ["一/二/三/四/五/六/日", "月/火/水/木/金/土/日", "M/T/W/T/F/S/S"],
    ),
    ("btn.save", ["保存", "保存", "Save"]),
    ("btn.cancel", ["取消", "取消", "Cancel"]),
    ("btn.next", ["下一步", "次へ", "Next"]),
    ("pre.per_second", ["每秒", "毎秒", "/sec"]),
    ("pre.month", ["本月已挣", "今月分", "Earned"]),
    ("pre.hours", ["{h} 小时", "{h}時間", "{h} h"]),
    ("pre.week", ["每周 {n} 天", "週{n}日", "{n} d/wk"]),
    ("pre.bigweek", ["大周 {n} 天", "長い週 {n}日", "Long {n}d"]),
    ("pre.smallweek", ["小周 {n} 天", "短い週 {n}日", "Short {n}d"]),
    ("pre.nowish", ["饼还没画", "人参なし", "No carrot"]),
    ("pre.days_to", ["大约再熬 {n} 天", "あと約{n}日", "~{n} workdays"]),
    (
        "err.attended",
        ["出勤天数填 0 到 31", "出勤日数は0から31", "Days worked: 0 to 31"],
    ),
    (
        "err.salary_nan",
        ["月薪得是个数字", "月給は数字で", "Salary must be a number"],
    ),
    (
        "err.paydays_nan",
        ["计薪天数得是个数字", "所定日数は数字で", "Pay days: numbers only"],
    ),
    (
        "err.wish_nan",
        ["饼的价钱得是个数字", "人参の値段は数字で", "Price must be a number"],
    ),
    (
        "err.time",
        ["时间写成 9:00 这样", "時刻は 9:00 の形で", "Write times like 9:00"],
    ),
    (
        "err.wish_zero",
        [
            "饼不白给，价钱要大于 0",
            "人参の値段は0より上で",
            "Price must be above 0",
        ],
    ),
    (
        "err.pay_range",
        [
            "计薪天数要大于 0，月薪别太离谱",
            "日数は1以上、月給は現実的に",
            "Days > 0, salary within reason",
        ],
    ),
    (
        "err.hours_order",
        [
            "还没上班就下班，想得美",
            "出勤前に退勤はできません",
            "Leave after you arrive",
        ],
    ),
    (
        "err.lunch_range",
        ["午休得在上班时间里", "昼休みは勤務時間内に", "Lunch during work hours"],
    ),
    ("guide.1", ["每月多少窝囊费", "まずは給料の話", "Your price tag"]),
    (
        "guide.2",
        ["几点上工，几点放人", "拘束は何時から何時", "Hours of captivity"],
    ),
    ("guide.3", ["哪几天归公司", "出勤する曜日", "Days they get"]),
    (
        "guide.4",
        [
            "画个饼吧，不画也行",
            "何のために働く？空欄でも可",
            "A carrot? Optional.",
        ],
    ),
    ("tour.1", ["今天的窝囊费", "今日の稼ぎ", "Today's haul"]),
    ("tour.2", ["还得熬这么久", "定時まであと", "Until freedom"]),
    ("tour.3", ["点一下「展开」", "「開く」を押す", "Click “Open”"]),
    ("tour.4", ["今天熬到哪了", "本日の消化率", "Today's grind"]),
    ("tour.5", ["这个月的窝囊费", "今月の稼ぎ", "Month's haul"]),
    ("tour.6", ["给自己画个饼", "人参を吊るす", "Dangle a carrot"]),
    ("tour.7", ["该填你的了", "次はあなたの番", "Now yours"]),
    ("tour.skip", ["跳过", "省略", "Skip"]),
    ("tour.sample_wish", ["颈椎按摩仪", "腰にいい椅子", "Better chair"]),
    ("tray.show", ["显示", "表示", "Show"]),
    ("tray.update", ["更新假期表", "祝日を更新", "Sync holidays"]),
    ("tray.quit", ["退出", "終了", "Quit"]),
    (
        "dlg.save_failed",
        ["设置没存上", "設定を保存できません", "Couldn't save settings"],
    ),
    (
        "dlg.autostart_failed",
        ["开机自启没改成", "自動起動を変更できません", "Couldn't change startup"],
    ),
    (
        "date.line",
        [
            "{year}.{month}.{day} {weekday}",
            "{year}.{month}.{day} {weekday}",
            "{year}.{month}.{day} {weekday}",
        ],
    ),
    ("card.speed", ["↑ ¥{rate}/s", "↑ ¥{rate}/s", "↑ ¥{rate}/s"]),
    ("card.hours", ["{hours}h", "{hours}h", "{hours}h"]),
    // Ticket 31: overtime, the day's changes and the unpaid state, in the copy document's final wording.
    ("chip.overtime", ["加班中", "残業中", "OT pay"]),
    ("chip.unpaid", ["做慈善", "サビ残", "Unpaid"]),
    (
        "tip.month_unpaid",
        [
            "本月白干 {h} 小时 {m} 分",
            "今月のサビ残 {h}時間{m}分",
            "Unpaid this month: {h}h {m}m",
        ],
    ),
    ("ot.ask", ["还在搬砖？", "まだ仕事？", "Still at it?"]),
    ("ot.off", ["下班了", "退勤", "Done"]),
    ("ot.unpaid", ["白干", "サビ残", "Unpaid"]),
    ("ot.paid", ["有加班费", "残業代", "Paid"]),
    ("ot.paid_last", ["加班费 ×{m}", "残業代 ×{m}", "Paid ×{m}"]),
    ("act.rest_today", ["今天休息", "本日休み", "Day off"]),
    ("act.leave_now", ["提前跑路", "もう帰る", "Off now"]),
    ("act.restore", ["刚点错了", "今のなし", "Misclick"]),
    ("act.change_pay", ["换计法", "計算変更", "Change pay"]),
    (
        "swap.ask",
        ["明天调休，得上吗", "明日は振替出勤。出る？", "Make-up day tmrw, work?"],
    ),
    ("swap.yes", ["上", "出る", "Yes"]),
    ("swap.no", ["不上", "休む", "No"]),
    ("angry.today", ["今天白干", "本日サビ残", "For free"]),
    ("angry.given", ["捐给老板", "献上", "Donated"]),
    ("angry.month", ["本月白干", "今月サビ残", "This month"]),
    ("dur.hm", ["{h} 小时 {m} 分", "{h}時間{m}分", "{h}h {m}m"]),
    ("set.calendar", ["日历", "祝日", "Holidays"]),
    ("cal.cn", ["中国", "中国", "China"]),
    ("cal.jp", ["日本", "日本", "Japan"]),
    ("cal.none", ["不用", "なし", "None"]),
    ("set.language", ["语言", "言語", "Language"]),
];

/// The three languages by their own names, the same whatever the interface language: zh, ja, en.
pub const LANGUAGE_NAMES: [&str; 3] = ["中文", "日本語", "English"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_three_values_and_no_wave_dash() {
        let mut keys = std::collections::BTreeSet::new();
        for (key, values) in STRINGS {
            assert!(keys.insert(key), "duplicate id: {key}");
            for language in [Language::Zh, Language::Ja, Language::En] {
                assert!(!language.text(key).is_empty(), "empty id: {key}");
            }
            assert!(values.iter().all(|value| !value.contains('\u{301c}')));
        }
    }

    #[test]
    fn language_codes_and_windows_primary_language() {
        assert_eq!(Language::default(), Language::Zh);
        for language in [Language::Zh, Language::Ja, Language::En] {
            assert_eq!(Language::parse(language.code()), Some(language));
        }
        assert_eq!(Language::parse("fr"), None);
        for langid in [0x0804, 0x0404, 0x0c04] {
            assert_eq!(Language::from_windows_ui_language(langid), Language::Zh);
        }
        assert_eq!(Language::from_windows_ui_language(0x0411), Language::Ja);
        assert_eq!(Language::from_windows_ui_language(0x0409), Language::En);
        assert_eq!(Language::from_windows_ui_language(0x040c), Language::En);
    }
}
