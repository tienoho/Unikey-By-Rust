//! Engine gõ tiếng Việt (Telex / VNI).
//!
//! Engine giữ trạng thái của từ đang gõ. Mỗi phím được đưa vào [`Engine::process`];
//! kết quả cho biết nên để phím đi qua (`Pass`) hay thay bằng `backspaces` lần xoá
//! và chuỗi `text` (`Replace`). Chuỗi hiển thị luôn được tính lại từ trạng thái từ,
//! nên việc đặt dấu, hoàn tác (aaa -> aa) đều nhất quán.
//!
//! Kiểm tra chính tả: nếu từ đang gõ không thể là âm tiết tiếng Việt (ví dụ
//! `first`, `window`), engine chuyển sang chế độ "từ ngoại": khôi phục đúng các
//! phím đã gõ và không biến đổi gì thêm cho đến hết từ.

use crate::charset::Charset;
use serde::{Deserialize, Serialize};
use std::iter::once;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    Telex,
    Vni,
}

/// Tuỳ chọn của engine.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Options {
    /// Kiểm tra chính tả, khôi phục từ không phải tiếng Việt.
    pub spell_check: bool,
    /// Đặt dấu kiểu cũ (hòa, thùy) thay vì kiểu mới (hoà, thuỷ).
    pub old_tone: bool,
    /// Bảng mã đầu ra.
    pub charset: Charset,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            spell_check: true,
            old_tone: false,
            charset: Charset::Unicode,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Tone {
    #[default]
    None,
    Acute,
    Grave,
    Hook,
    Tilde,
    Dot,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mod {
    None,
    Hat,    // â ê ô
    Breve,  // ă
    Horn,   // ơ ư
    Stroke, // đ
}

#[derive(Clone, Copy, Debug)]
struct Letter {
    c: char, // chữ thường
    up: bool,
    m: Mod,
    w_made: bool, // 'ư' sinh ra từ phím w đứng một mình
}

#[derive(Clone, Copy, Debug)]
enum Action {
    Tone(Tone),
    Hat(Option<char>),
    W { horn: bool, breve: bool },
    Stroke,
}

fn action_for(c: char, method: Method) -> Option<Action> {
    match method {
        Method::Telex => match c {
            's' => Some(Action::Tone(Tone::Acute)),
            'f' => Some(Action::Tone(Tone::Grave)),
            'r' => Some(Action::Tone(Tone::Hook)),
            'x' => Some(Action::Tone(Tone::Tilde)),
            'j' => Some(Action::Tone(Tone::Dot)),
            'z' => Some(Action::Tone(Tone::None)),
            'a' | 'e' | 'o' => Some(Action::Hat(Some(c))),
            'd' => Some(Action::Stroke),
            'w' => Some(Action::W {
                horn: true,
                breve: true,
            }),
            _ => None,
        },
        Method::Vni => match c {
            '1' => Some(Action::Tone(Tone::Acute)),
            '2' => Some(Action::Tone(Tone::Grave)),
            '3' => Some(Action::Tone(Tone::Hook)),
            '4' => Some(Action::Tone(Tone::Tilde)),
            '5' => Some(Action::Tone(Tone::Dot)),
            '0' => Some(Action::Tone(Tone::None)),
            '6' => Some(Action::Hat(None)),
            '7' => Some(Action::W {
                horn: true,
                breve: false,
            }),
            '8' => Some(Action::W {
                horn: false,
                breve: true,
            }),
            '9' => Some(Action::Stroke),
            _ => None,
        },
    }
}

const VOWELS: &str = "aeiouy";

// ---- bảng kiểm tra âm tiết (theo chữ cái gốc, bỏ qua dấu phụ) ----

const INITIALS: &[&str] = &[
    "", "b", "c", "ch", "d", "đ", "g", "gh", "gi", "h", "k", "kh", "l", "m", "n", "ng", "ngh",
    "nh", "p", "ph", "q", "qu", "r", "s", "t", "th", "tr", "v", "x",
];

const NUCLEI: &[&str] = &[
    "a", "e", "i", "o", "u", "y", //
    "ai", "ao", "au", "ay", "eo", "eu", "ia", "ie", "iu", "oa", "oe", "oi", "oo", "ua", "ue", "ui",
    "uo", "uu", "uy", "ye", //
    "ieu", "oai", "oao", "oay", "oeo", "uai", "uay", "uoi", "uou", "uya", "uye", "uyu", "ueu",
    "yeu",
];

/// Nguyên âm kết thúc bằng bán nguyên âm: không thể có phụ âm cuối.
const OPEN_NUCLEI: &[&str] = &[
    "ai", "ao", "au", "ay", "eo", "eu", "iu", "oi", "ui", "uu", "ieu", "oai", "oao", "oay", "oeo",
    "uai", "uay", "uoi", "uou", "uya", "uyu", "ueu", "yeu",
];

const FINALS: &[&str] = &["", "c", "ch", "m", "n", "ng", "nh", "p", "t"];

fn last_run(flags: &[bool]) -> Option<(usize, usize)> {
    let e = flags.iter().rposition(|&f| f)? + 1;
    let mut s = e - 1;
    while s > 0 && flags[s - 1] {
        s -= 1;
    }
    Some((s, e))
}

fn compose(l: &Letter, tone: Tone) -> char {
    let forms = match (l.c, l.m) {
        ('d', Mod::Stroke) => return if l.up { 'Đ' } else { 'đ' },
        ('a', Mod::Breve) => "ăắằẳẵặ",
        ('a', Mod::Hat) => "âấầẩẫậ",
        ('a', _) => "aáàảãạ",
        ('e', Mod::Hat) => "êếềểễệ",
        ('e', _) => "eéèẻẽẹ",
        ('i', _) => "iíìỉĩị",
        ('o', Mod::Hat) => "ôốồổỗộ",
        ('o', Mod::Horn) => "ơớờởỡợ",
        ('o', _) => "oóòỏõọ",
        ('u', Mod::Horn) => "ưứừửữự",
        ('u', _) => "uúùủũụ",
        ('y', _) => "yýỳỷỹỵ",
        _ => return if l.up { l.c.to_ascii_uppercase() } else { l.c },
    };
    let ch = forms.chars().nth(tone as usize).unwrap_or(l.c);
    if l.up {
        ch.to_uppercase().next().unwrap_or(ch)
    } else {
        ch
    }
}

#[derive(Clone, Default)]
struct Word {
    letters: Vec<Letter>,
    tone: Tone,
    /// Đã hoàn tác một dấu: các phím còn lại của từ là ký tự thường, không kiểm tra chính tả.
    undone: bool,
    /// Từ không phải tiếng Việt: hiển thị đúng các phím đã gõ.
    foreign: bool,
    /// Các phím đã gõ, dùng để khôi phục khi từ trở thành "ngoại".
    raw: Vec<char>,
    opts: Options,
}

impl Word {
    fn vowel_flags(&self) -> Vec<bool> {
        let n = self.letters.len();
        (0..n)
            .map(|i| {
                let c = self.letters[i].c;
                if !VOWELS.contains(c) {
                    return false;
                }
                // "qu": u là phụ âm
                if c == 'u' && i > 0 && self.letters[i - 1].c == 'q' {
                    return false;
                }
                // "gi" + nguyên âm: i là phụ âm
                if c == 'i'
                    && i > 0
                    && self.letters[i - 1].c == 'g'
                    && i + 1 < n
                    && VOWELS.contains(self.letters[i + 1].c)
                {
                    return false;
                }
                true
            })
            .collect()
    }

    /// Vị trí nguyên âm mang dấu thanh (kiểu mới: oà, uý).
    fn tone_pos(&self, flags: &[bool]) -> Option<usize> {
        let (s, e) = last_run(flags)?;
        // nguyên âm có dấu phụ (â ê ô ă ơ ư) được ưu tiên, lấy cái cuối (ươ -> ơ)
        if let Some(i) = (s..e)
            .rev()
            .find(|&i| matches!(self.letters[i].m, Mod::Hat | Mod::Breve | Mod::Horn))
        {
            return Some(i);
        }
        let len = e - s;
        let closed = e < self.letters.len();
        Some(match len {
            1 => s,
            2 => {
                let pair = (self.letters[s].c, self.letters[s + 1].c);
                let modern_second =
                    !self.opts.old_tone && matches!(pair, ('o', 'a') | ('o', 'e') | ('u', 'y'));
                if closed || modern_second {
                    s + 1
                } else {
                    s
                }
            }
            _ => s + 1,
        })
    }

    fn render(&self) -> String {
        if self.foreign {
            return self.raw.iter().collect();
        }
        let flags = self.vowel_flags();
        let pos = if self.tone != Tone::None {
            self.tone_pos(&flags)
        } else {
            None
        };
        self.letters
            .iter()
            .enumerate()
            .map(|(i, l)| {
                compose(
                    l,
                    if Some(i) == pos {
                        self.tone
                    } else {
                        Tone::None
                    },
                )
            })
            .collect()
    }

    fn base(&self, range: std::ops::Range<usize>) -> String {
        self.letters[range]
            .iter()
            .map(|l| {
                if l.c == 'd' && l.m == Mod::Stroke {
                    'đ'
                } else {
                    l.c
                }
            })
            .collect()
    }

    /// Từ hiện tại (có thể chưa đầy đủ) có thể là âm tiết tiếng Việt không?
    fn valid(&self) -> bool {
        if self.undone || !self.opts.spell_check {
            return true;
        }
        let flags = self.vowel_flags();
        let n = self.letters.len();
        let first_v = flags.iter().position(|&f| f);
        let init_end = first_v.unwrap_or(n);
        let initial = self.base(0..init_end);
        if !INITIALS.contains(&initial.as_str()) {
            return false;
        }
        let Some(v0) = first_v else { return true };
        if initial == "q" {
            return false; // q luôn đi với u
        }
        let mut v1 = v0;
        while v1 < n && flags[v1] {
            v1 += 1;
        }
        if flags[v1..].iter().any(|&f| f) {
            return false; // chỉ một cụm nguyên âm trong một âm tiết
        }
        let nucleus = self.base(v0..v1);
        if !NUCLEI.contains(&nucleus.as_str()) {
            return false;
        }
        let fin = self.base(v1..n);
        if !FINALS.contains(&fin.as_str()) {
            return false;
        }
        if !fin.is_empty() && OPEN_NUCLEI.contains(&nucleus.as_str()) {
            return false;
        }
        // âm tiết đóng bằng c, ch, p, t chỉ mang thanh sắc hoặc nặng
        if matches!(fin.as_str(), "c" | "ch" | "p" | "t")
            && !matches!(self.tone, Tone::None | Tone::Acute | Tone::Dot)
        {
            return false;
        }
        // quy tắc chính tả: c/k, g/gh, ng/ngh
        let v = nucleus.chars().next().unwrap_or('a');
        let front = matches!(v, 'e' | 'i');
        match initial.as_str() {
            "c" if matches!(v, 'e' | 'i' | 'y') => false,
            "k" if !matches!(v, 'e' | 'i' | 'y') => false,
            "gh" | "ngh" if !front => false,
            "g" if v == 'e' => false,
            "ng" if front => false,
            _ => true,
        }
    }

    /// "uơ" + chữ cái khác -> "ươ", "ưo" + chữ cái khác -> "ươ" (dược, ước).
    fn normalize(&mut self) {
        let flags = self.vowel_flags();
        let n = self.letters.len();
        for k in 0..n.saturating_sub(1) {
            if !(flags[k] && flags[k + 1] && k + 2 < n) {
                continue;
            }
            if self.letters[k].c != 'u' || self.letters[k + 1].c != 'o' {
                continue;
            }
            match (self.letters[k].m, self.letters[k + 1].m) {
                (Mod::None, Mod::Horn) => self.letters[k].m = Mod::Horn,
                (Mod::Horn, Mod::None) => self.letters[k + 1].m = Mod::Horn,
                _ => {}
            }
        }
    }

    fn push(&mut self, key: char) {
        self.letters.push(Letter {
            c: key.to_ascii_lowercase(),
            up: key.is_ascii_uppercase(),
            m: Mod::None,
            w_made: false,
        });
    }

    fn undo_push(&mut self, key: char) {
        self.push(key);
        self.undone = true;
    }

    /// Trả về false (và giữ nguyên trạng thái) nếu phím không thuộc về từ,
    /// ví dụ chữ số không phải dấu VNI.
    fn feed(&mut self, key: char, method: Method) -> bool {
        let alpha = key.is_ascii_alphabetic();
        if self.foreign {
            if alpha {
                self.raw.push(key);
            }
            return alpha;
        }
        let snapshot = self.clone();
        if !self.undone {
            if let Some(a) = action_for(key.to_ascii_lowercase(), method) {
                if self.apply(a, key, method) {
                    self.normalize();
                    if self.valid() {
                        self.raw.push(key);
                        return true;
                    }
                    // dấu này làm từ không hợp lệ: coi như ký tự thường
                    *self = snapshot.clone();
                }
            }
        }
        if !alpha {
            *self = snapshot;
            return false;
        }
        self.push(key);
        self.raw.push(key);
        self.normalize();
        if !self.valid() {
            self.foreign = true;
        }
        true
    }

    /// Xoá chữ cái cuối. Trả về false nếu từ đã rỗng.
    fn backspace(&mut self) -> bool {
        if self.foreign {
            self.raw.pop();
            return !self.raw.is_empty();
        }
        // xoá chính nguyên âm đang mang dấu thanh thì dấu cũng mất
        let flags = self.vowel_flags();
        let carrier = if self.tone != Tone::None {
            self.tone_pos(&flags)
        } else {
            None
        };
        self.letters.pop();
        if carrier == Some(self.letters.len()) || !self.vowel_flags().iter().any(|&f| f) {
            self.tone = Tone::None;
        }
        self.raw = self
            .letters
            .iter()
            .map(|l| if l.up { l.c.to_ascii_uppercase() } else { l.c })
            .collect();
        !self.letters.is_empty()
    }

    fn apply(&mut self, a: Action, key: char, method: Method) -> bool {
        match a {
            Action::Tone(t) => {
                if !self.vowel_flags().iter().any(|&f| f) {
                    return false;
                }
                if t == Tone::None {
                    if self.tone == Tone::None {
                        return false;
                    }
                    self.tone = Tone::None;
                    return true;
                }
                if self.tone == t {
                    self.tone = Tone::None;
                    self.undo_push(key);
                    return true;
                }
                self.tone = t;
                true
            }
            Action::Hat(target) => {
                let Some(i) = self.letters.iter().rposition(|l| match target {
                    Some(c) => l.c == c,
                    None => matches!(l.c, 'a' | 'e' | 'o'),
                }) else {
                    return false;
                };
                match self.letters[i].m {
                    Mod::Hat => {
                        self.letters[i].m = Mod::None;
                        self.undo_push(key);
                        true
                    }
                    Mod::None => {
                        self.letters[i].m = Mod::Hat;
                        true
                    }
                    _ if target.is_none() => {
                        self.letters[i].m = Mod::Hat;
                        true
                    }
                    _ => false,
                }
            }
            Action::Stroke => {
                let i = if method == Method::Telex {
                    match self.letters.len().checked_sub(1) {
                        Some(i) if self.letters[i].c == 'd' => i,
                        _ => return false,
                    }
                } else {
                    match self.letters.iter().rposition(|l| l.c == 'd') {
                        Some(i) => i,
                        None => return false,
                    }
                };
                match self.letters[i].m {
                    Mod::Stroke => {
                        self.letters[i].m = Mod::None;
                        self.undo_push(key);
                        true
                    }
                    Mod::None => {
                        self.letters[i].m = Mod::Stroke;
                        true
                    }
                    _ => false,
                }
            }
            Action::W { horn, breve } => {
                let flags = self.vowel_flags();
                let Some((s, e)) = last_run(&flags) else {
                    // Telex: w đứng một mình thành ư
                    if horn && breve {
                        self.letters.push(Letter {
                            c: 'u',
                            up: key.is_ascii_uppercase(),
                            m: Mod::Horn,
                            w_made: true,
                        });
                        return true;
                    }
                    return false;
                };
                // "uo" -> "ươ" (trừ khi cặp nằm cuối từ: thuở, huơ -> chỉ ơ)
                if horn && e - s >= 2 {
                    let at_end = e == self.letters.len();
                    let pair = (s..e - 1)
                        .find(|&k| self.letters[k].c == 'u' && self.letters[k + 1].c == 'o');
                    if let Some(k) = pair {
                        let ok = |m: Mod| m == Mod::None || m == Mod::Horn;
                        let (a, b) = (self.letters[k].m, self.letters[k + 1].m);
                        if ok(a) && ok(b) && !(at_end && k + 1 == e - 1) {
                            if a == Mod::Horn && b == Mod::Horn {
                                self.letters[k].m = Mod::None;
                                self.letters[k + 1].m = Mod::None;
                                self.undo_push(key);
                            } else {
                                self.letters[k].m = Mod::Horn;
                                self.letters[k + 1].m = Mod::Horn;
                            }
                            return true;
                        }
                    }
                }
                for i in (s..e).rev() {
                    let want = match self.letters[i].c {
                        'a' if breve => Mod::Breve,
                        'o' | 'u' if horn => Mod::Horn,
                        _ => continue,
                    };
                    let m = self.letters[i].m;
                    if m == want {
                        if self.letters[i].w_made {
                            self.letters.remove(i);
                        } else {
                            self.letters[i].m = Mod::None;
                        }
                        self.undo_push(key);
                        return true;
                    }
                    if m == Mod::None {
                        self.letters[i].m = want;
                        return true;
                    }
                }
                false
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum KeyResult {
    /// Để phím đi qua như bình thường.
    Pass,
    /// Nuốt phím, xoá `backspaces` ký tự rồi gõ `text`.
    Replace { backspaces: usize, text: String },
}

pub struct Engine {
    method: Method,
    options: Options,
    word: Word,
    shown: String,
}

impl Engine {
    pub fn new(method: Method) -> Self {
        Self {
            method,
            options: Options::default(),
            word: Word::default(),
            shown: String::new(),
        }
    }

    pub fn set_options(&mut self, options: Options) {
        self.options = options;
        self.reset();
    }

    pub fn method(&self) -> Method {
        self.method
    }

    pub fn set_method(&mut self, method: Method) {
        self.method = method;
        self.reset();
    }

    /// Phần của từ hiện đang hiển thị trên màn hình.
    pub fn shown(&self) -> &str {
        &self.shown
    }

    /// Kết thúc từ hiện tại (dấu cách, di chuyển con trỏ, đổi cửa sổ...).
    pub fn reset(&mut self) {
        self.word = Word {
            opts: self.options,
            ..Word::default()
        };
        self.shown.clear();
    }

    /// Mã hoá chuỗi Unicode theo bảng mã đang dùng (xem [`Charset::encode`]).
    pub fn encode_str(&self, s: &str) -> String {
        self.options.charset.encode(s).into_iter().collect()
    }

    /// Số ký tự mà từ đang gõ chiếm trên màn hình (khác số chữ với VNI Windows).
    pub fn screen_len(&self) -> usize {
        self.options.charset.encode(&self.shown).len()
    }

    /// Người dùng nhấn Backspace (ứng dụng xoá đúng một ký tự trên màn hình).
    pub fn backspace(&mut self) {
        // Chữ cuối chiếm nhiều ký tự (VNI Windows): Backspace chỉ xoá một nửa chữ,
        // không còn khớp với trạng thái của từ, nên bắt đầu từ mới.
        let multi = self
            .shown
            .chars()
            .last()
            .is_some_and(|c| self.options.charset.encode(&c.to_string()).len() > 1);
        if multi || self.shown.pop().is_none() || !self.word.backspace() {
            self.reset();
        }
    }

    /// `ch` là ký tự đã tính Shift/CapsLock (ví dụ 'A', 'a', '6').
    pub fn process(&mut self, ch: char) -> KeyResult {
        let digit_action =
            self.method == Method::Vni && ch.is_ascii_digit() && !self.word.letters.is_empty();
        if !(ch.is_ascii_alphabetic() || digit_action) {
            self.reset();
            return KeyResult::Pass;
        }
        let mut word = self.word.clone();
        if !word.feed(ch, self.method) {
            self.reset();
            return KeyResult::Pass;
        }
        let new = word.render();
        // So sánh theo ký tự thực sự hiện trên màn hình (đã mã hoá), không theo chữ Unicode.
        let charset = self.options.charset;
        let old = charset.encode(&self.shown);
        let newv = charset.encode(&new);
        let common = old.iter().zip(&newv).take_while(|(a, b)| a == b).count();
        let backspaces = old.len() - common;
        let text: String = newv[common..].iter().collect();
        self.word = word;
        self.shown = new;
        if backspaces == 0 && text.chars().eq(once(ch)) {
            KeyResult::Pass
        } else {
            KeyResult::Replace { backspaces, text }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mô phỏng màn hình: áp dụng kết quả của engine lên một chuỗi.
    struct Screen {
        e: Engine,
        text: String,
    }

    impl Screen {
        fn new(m: Method) -> Self {
            Self {
                e: Engine::new(m),
                text: String::new(),
            }
        }
        fn key(&mut self, ch: char) {
            match self.e.process(ch) {
                KeyResult::Pass => self.text.push(ch),
                KeyResult::Replace { backspaces, text } => {
                    for _ in 0..backspaces {
                        self.text.pop();
                    }
                    self.text.push_str(&text);
                }
            }
            self.check();
        }
        fn back(&mut self) {
            self.text.pop();
            self.e.backspace();
            self.check();
        }
        /// Bất biến: phần cuối màn hình luôn khớp với engine.shown().
        fn check(&self) {
            assert!(
                self.text.ends_with(&self.e.encode_str(self.e.shown())),
                "screen {:?} does not end with shown {:?}",
                self.text,
                self.e.shown()
            );
        }
    }

    fn type_str(m: Method, s: &str) -> String {
        let mut sc = Screen::new(m);
        for ch in s.chars() {
            sc.key(ch);
        }
        sc.text
    }
    fn telex(s: &str) -> String {
        type_str(Method::Telex, s)
    }
    fn vni(s: &str) -> String {
        type_str(Method::Vni, s)
    }

    #[test]
    fn telex_basic() {
        assert_eq!(telex("Vieetj"), "Việt");
        assert_eq!(telex("tieengs"), "tiếng");
        assert_eq!(telex("toans"), "toán");
        assert_eq!(telex("ddi"), "đi");
        assert_eq!(telex("DDuwowcj"), "Được");
        assert_eq!(telex("nguoiwf"), "người");
        assert_eq!(telex("thuyeenf"), "thuyền");
        assert_eq!(telex("xin chaof cacs banj"), "xin chào các bạn");
    }

    #[test]
    fn telex_sentence() {
        let cases = [
            (
                "Coongj hoaf xax hooij chur nghiax Vieetj Nam",
                "Cộng hoà xã hội chủ nghĩa Việt Nam",
            ),
            (
                "ddoocj laapj tuwj do hanhj phucs",
                "độc lập tự do hạnh phúc",
            ),
            ("khoong coos gawngs", "không cố gắng"),
            ("truwowngf ddaji hocj", "trường đại học"),
            ("nguwowif", "người"),
            ("quoocs gia", "quốc gia"),
            ("giuwowngf", "giường"),
            ("muwowif", "mười"),
            ("tuooir", "tuổi"),
            ("hoawcj", "hoặc"),
            ("khuyeenj", "khuyện"),
            ("yeeu", "yêu"),
            ("uoongs", "uống"),
            ("nghieengj", "nghiệng"),
            ("kys", "ký"),
            ("ghes", "ghé"),
            ("ngoaif", "ngoài"),
            ("khoer", "khoẻ"),
            ("quas", "quá"),
            ("giaos", "giáo"),
        ];
        for (input, want) in cases {
            assert_eq!(telex(input), want, "input {input:?}");
        }
    }

    #[test]
    fn telex_tone_placement() {
        assert_eq!(telex("hoaf"), "hoà");
        assert_eq!(telex("quys"), "quý");
        assert_eq!(telex("gias"), "giá");
        assert_eq!(telex("gif"), "gì");
        assert_eq!(telex("mias"), "mía");
        assert_eq!(telex("chuyeenj"), "chuyện");
        assert_eq!(telex("thuowr"), "thuở");
        assert_eq!(telex("duocwj"), "dược");
        assert_eq!(telex("dduowcj"), "được");
        assert_eq!(telex("uwowcs"), "ước");
        assert_eq!(telex("duwocj"), "dược");
    }

    #[test]
    fn telex_tone_can_move_and_change() {
        // đổi dấu giữa chừng và đặt dấu sau phụ âm cuối
        assert_eq!(telex("tois"), "tói");
        assert_eq!(telex("toisf"), "tòi");
        assert_eq!(telex("toanf"), "toàn");
        assert_eq!(telex("toasn"), "toán");
        assert_eq!(telex("hoasz"), "hoa");
    }

    #[test]
    fn telex_w_and_undo() {
        assert_eq!(telex("tw"), "tư");
        assert_eq!(telex("tww"), "tw");
        assert_eq!(telex("aaa"), "aa");
        assert_eq!(telex("ass"), "as");
        assert_eq!(telex("ddd"), "dd");
        assert_eq!(telex("aw"), "ă");
        assert_eq!(telex("ew"), "ew");
        // sau khi hoàn tác, từ còn lại được giữ nguyên
        assert_eq!(telex("tesst"), "test");
    }

    #[test]
    fn option_old_tone_style() {
        let mut s = Screen::new(Method::Telex);
        s.e.set_options(Options {
            old_tone: true,
            ..Options::default()
        });
        for c in "hoaf thuyr toans".chars() {
            s.key(c);
        }
        assert_eq!(s.text, "hòa thủy toán");
    }

    #[test]
    fn option_spell_check_off() {
        let mut s = Screen::new(Method::Telex);
        s.e.set_options(Options {
            spell_check: false,
            ..Options::default()
        });
        for c in "first".chars() {
            s.key(c);
        }
        // không khôi phục: f/r/s vẫn là phím dấu khi có nguyên âm
        assert_ne!(s.text, "first");
    }

    fn typed_in(cs: Charset, keys: &str) -> String {
        let mut s = Screen::new(Method::Telex);
        s.e.set_options(Options {
            charset: cs,
            ..Options::default()
        });
        for c in keys.chars() {
            s.key(c);
        }
        s.text
    }

    #[test]
    fn legacy_charsets_end_to_end() {
        assert_eq!(typed_in(Charset::Tcvn3, "Vieetj Nam"), "ViÖt Nam");
        assert_eq!(typed_in(Charset::Tcvn3, "nguoiwf"), "ng\u{AD}êi");
        assert_eq!(typed_in(Charset::Tcvn3, "dduowcj"), "\u{AE}\u{AD}îc");
        assert_eq!(typed_in(Charset::VniWindows, "Vieetj Nam"), "Vieät Nam");
        assert_eq!(typed_in(Charset::VniWindows, "nguoiwf"), "ngöôøi");
        assert_eq!(typed_in(Charset::VniWindows, "dduowcj"), "ñöôïc");
        assert_eq!(
            typed_in(Charset::VniWindows, "Coongj hoaf xax hooij chur nghiax"),
            "Coäng hoaø xaõ hoäi chuû nghóa"
        );
        // từ ngoại và chữ không dấu giữ nguyên ở mọi bảng mã
        for cs in Charset::ALL {
            assert_eq!(typed_in(cs, "first window "), "first window ");
        }
    }

    #[test]
    fn legacy_charset_backspace() {
        // TCVN3: một chữ = một ký tự -> Backspace sửa tiếp được
        let mut s = Screen::new(Method::Telex);
        s.e.set_options(Options {
            charset: Charset::Tcvn3,
            ..Options::default()
        });
        for c in "vieetj".chars() {
            s.key(c);
        }
        s.back();
        s.key('n');
        assert_eq!(s.text, "viÖn");
        // VNI Windows: chữ cuối chiếm 2 ký tự -> bắt đầu từ mới, không hỏng màn hình
        let mut v = Screen::new(Method::Telex);
        v.e.set_options(Options {
            charset: Charset::VniWindows,
            ..Options::default()
        });
        for c in "vieetj".chars() {
            v.key(c);
        }
        assert_eq!(v.text, "vieät");
        v.back(); // xoá "t": vẫn theo dõi được
        assert_eq!(v.text, "vieä");
        v.back(); // xoá nửa chữ "ệ" (byte dấu): bắt đầu từ mới
        assert_eq!(v.text, "vie");
        assert_eq!(v.e.shown(), "");
        v.key('n');
        assert_eq!(v.text, "vien");
    }

    #[test]
    fn telex_case() {
        assert_eq!(telex("Ddi"), "Đi");
        assert_eq!(telex("VIEETJ"), "VIỆT");
        assert_eq!(telex("DDuwowcj"), "Được");
    }

    #[test]
    fn vni_basic() {
        assert_eq!(vni("Vie6t5"), "Việt");
        assert_eq!(vni("Ngu7o7i2"), "Người");
        assert_eq!(vni("d9i"), "đi");
        assert_eq!(vni("a11"), "a1");
        assert_eq!(vni("toa1n"), "toán");
        assert_eq!(vni("2024"), "2024");
        assert_eq!(vni("tru7o7ng2"), "trường");
        assert_eq!(vni("du7o7c5"), "dược");
        assert_eq!(vni("hoa8c5"), "hoặc");
        // dấu không hợp lệ (huyền + c) -> chữ số được giữ nguyên
        assert_eq!(vni("hoc2"), "hoc2");
    }

    #[test]
    fn vni_letters_are_literal() {
        // trong VNI các chữ cái không có ý nghĩa đặc biệt
        assert_eq!(vni("sfrxj"), "sfrxj");
        assert_eq!(vni("aaa"), "aaa");
    }

    #[test]
    fn foreign_words_are_restored() {
        for w in [
            "first",
            "window",
            "Windows",
            "hello",
            "world",
            "program",
            "string",
            "github",
            "class",
            "struct",
            "Python",
            "JavaScript",
            "function",
            "const",
            "export",
            "install",
            "email",
            "Linux",
            "Facebook",
            "Google",
            "YouTube",
            "download",
            "xyz",
            "src",
        ] {
            assert_eq!(telex(w), w, "word {w:?}");
        }
    }

    #[test]
    fn spelling_rules() {
        // c/k, g/gh, ng/ngh
        assert_eq!(telex("ceef"), "ceef");
        assert_eq!(telex("kas"), "kas");
        assert_eq!(telex("nghes"), "nghé");
        assert_eq!(telex("ngis"), "ngis");
        // thanh huyền/hỏi/ngã không đi với c, ch, p, t cuối
        assert_eq!(telex("hocf"), "hocf");
        assert_eq!(telex("hocj"), "học");
        assert_eq!(telex("matf"), "matf");
        // chỉ một cụm nguyên âm
        assert_eq!(telex("banana"), "banana");
    }

    #[test]
    fn words_reset_on_space_and_punctuation() {
        assert_eq!(telex("as as"), "á á");
        assert_eq!(telex("as,as"), "á,á");
        assert_eq!(telex("as1as"), "á1á");
    }

    #[test]
    fn backspace_keeps_editing() {
        let mut s = Screen::new(Method::Telex);
        for c in "vieetj".chars() {
            s.key(c);
        }
        assert_eq!(s.text, "việt");
        s.back(); // xoá t
        assert_eq!(s.text, "việ");
        s.key('n');
        assert_eq!(s.text, "viện");
        s.back();
        s.back();
        assert_eq!(s.text, "vi");
        s.key('e');
        s.key('e');
        s.key('s');
        assert_eq!(s.text, "viế");
        // xoá hết rồi gõ từ mới
        for _ in 0..3 {
            s.back();
        }
        for c in "toois".chars() {
            s.key(c);
        }
        assert_eq!(s.text, "tối");
    }

    #[test]
    fn backspace_in_foreign_word() {
        let mut s = Screen::new(Method::Telex);
        for c in "first".chars() {
            s.key(c);
        }
        s.back();
        s.key('t');
        assert_eq!(s.text, "first");
    }

    #[test]
    fn backspace_moves_tone() {
        let mut s = Screen::new(Method::Telex);
        for c in "toanf".chars() {
            s.key(c);
        }
        assert_eq!(s.text, "toàn");
        s.back();
        assert_eq!(s.text, "toà");
        s.key('i');
        assert_eq!(s.text, "toài"); // dấu dời sang nguyên âm giữa của "oai"
    }

    /// Fuzz: không panic và màn hình luôn khớp engine với mọi chuỗi phím.
    #[test]
    fn fuzz_invariants() {
        let alphabet: Vec<char> = "abcdefghijklmnopqrstuvwxyzABDEWS0123456789 ,"
            .chars()
            .collect();
        let mut seed: u64 = 0x2545F4914F6CDD1D;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for method in [Method::Telex, Method::Vni] {
            for charset in Charset::ALL {
                for _ in 0..2000 {
                    let mut s = Screen::new(method);
                    s.e.set_options(Options {
                        charset,
                        ..Options::default()
                    });
                    for _ in 0..(next() % 24 + 1) {
                        let r = next();
                        if r % 11 == 0 {
                            s.back();
                        } else {
                            s.key(alphabet[(r >> 8) as usize % alphabet.len()]);
                        }
                    }
                }
            }
        }
    }
}
