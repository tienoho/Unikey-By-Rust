//! Bảng mã đầu ra: Unicode, TCVN3 (ABC) và VNI Windows.
//!
//! Với bảng mã cũ, mỗi "ký tự" gửi ra là một ký tự Latin-1 (0x80..0xFF); ứng dụng hiển thị
//! đúng nhờ phông tương ứng (.VnTime, VNI-Times...). Vì VNI Windows dùng 2 ký tự cho một
//! chữ có dấu, mọi phép đếm Backspace phải tính theo số ký tự đã mã hoá (xem [`Charset::encode`]).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Charset {
    #[default]
    Unicode,
    Tcvn3,
    VniWindows,
}

impl Charset {
    pub const ALL: [Charset; 3] = [Charset::Unicode, Charset::Tcvn3, Charset::VniWindows];

    pub fn label(self) -> &'static str {
        match self {
            Charset::Unicode => "Unicode",
            Charset::Tcvn3 => "TCVN3",
            Charset::VniWindows => "VNI Win",
        }
    }

    /// Mã hoá một chuỗi Unicode thành dãy ký tự thực sự gửi ra màn hình.
    pub fn encode(self, s: &str) -> Vec<char> {
        let mut out = Vec::with_capacity(s.len());
        for c in s.chars() {
            match self {
                Charset::Unicode => out.push(c),
                Charset::Tcvn3 => out.push(tcvn3_char(c)),
                Charset::VniWindows => vni_push(c, &mut out),
            }
        }
        out
    }
}

// ----------------------------------------------------------------- TCVN3

/// Chữ thường có dấu/mũ, theo đúng thứ tự của `TCVN3_BYTES`.
const TCVN3_LOWER: &str = "àảãáạăằẳẵắặâầẩẫấậđèẻẽéẹêềểễếệìỉĩíịòỏõóọôồổỗốộơờởỡớợùủũúụưừửữứựỳỷỹýỵ";

const TCVN3_BYTES: [u8; 67] = [
    0xB5, 0xB6, 0xB7, 0xB8, 0xB9, // à ả ã á ạ
    0xA8, 0xBB, 0xBC, 0xBD, 0xBE, 0xC6, // ă ằ ẳ ẵ ắ ặ
    0xA9, 0xC7, 0xC8, 0xC9, 0xCA, 0xCB, // â ầ ẩ ẫ ấ ậ
    0xAE, // đ
    0xCC, 0xCE, 0xCF, 0xD0, 0xD1, // è ẻ ẽ é ẹ
    0xAA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, // ê ề ể ễ ế ệ
    0xD7, 0xD8, 0xDC, 0xDD, 0xDE, // ì ỉ ĩ í ị
    0xDF, 0xE1, 0xE2, 0xE3, 0xE4, // ò ỏ õ ó ọ
    0xAB, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, // ô ồ ổ ỗ ố ộ
    0xAC, 0xEA, 0xEB, 0xEC, 0xED, 0xEE, // ơ ờ ở ỡ ớ ợ
    0xEF, 0xF1, 0xF2, 0xF3, 0xF4, // ù ủ ũ ú ụ
    0xAD, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, // ư ừ ử ữ ứ ự
    0xFA, 0xFB, 0xFC, 0xFD, 0xFE, // ỳ ỷ ỹ ý ỵ
];

/// Chữ hoa có dấu mũ/móc/gạch ngang riêng trong TCVN3.
fn tcvn3_upper_base(c: char) -> Option<u8> {
    Some(match c {
        'Ă' => 0xA1,
        'Â' => 0xA2,
        'Ê' => 0xA3,
        'Ô' => 0xA4,
        'Ơ' => 0xA5,
        'Ư' => 0xA6,
        'Đ' => 0xA7,
        _ => return None,
    })
}

fn tcvn3_char(c: char) -> char {
    if c.is_ascii() {
        return c;
    }
    if let Some(b) = tcvn3_upper_base(c) {
        return char::from(b);
    }
    // Chữ hoa có thanh dùng mã của chữ thường (hiển thị bằng phông .VnTimeH).
    let lower = c.to_lowercase().next().unwrap_or(c);
    match TCVN3_LOWER.chars().position(|x| x == lower) {
        Some(i) => char::from(TCVN3_BYTES[i]),
        None => c,
    }
}

// ------------------------------------------------------------ VNI Windows

/// Họ nguyên âm: 6 dạng theo thanh (không dấu, sắc, huyền, hỏi, ngã, nặng).
const FAMILIES: [(&str, Fam); 12] = [
    ("aáàảãạ", Fam::Plain('a')),
    ("âấầẩẫậ", Fam::Hat('a')),
    ("ăắằẳẵặ", Fam::Breve),
    ("eéèẻẽẹ", Fam::Plain('e')),
    ("êếềểễệ", Fam::Hat('e')),
    ("iíìỉĩị", Fam::I),
    ("oóòỏõọ", Fam::Plain('o')),
    ("ôốồổỗộ", Fam::Hat('o')),
    ("ơớờởỡợ", Fam::Horn(0xF4)),
    ("uúùủũụ", Fam::Plain('u')),
    ("ưứừửữự", Fam::Horn(0xF6)),
    ("yýỳỷỹỵ", Fam::Plain('y')),
];

#[derive(Clone, Copy)]
enum Fam {
    Plain(char),
    Hat(char),
    Breve,
    I,
    Horn(u8),
}

/// Byte dấu thanh (chữ thường): sắc, huyền, hỏi, ngã, nặng.
const TONE: [u8; 5] = [0xF9, 0xF8, 0xFB, 0xF5, 0xEF];
/// Dấu mũ (â ê ô): không thanh, sắc, huyền, hỏi, ngã, nặng.
const HAT: [u8; 6] = [0xE2, 0xE1, 0xE0, 0xE5, 0xE3, 0xE4];
/// Dấu trăng (ă).
const BREVE: [u8; 6] = [0xEA, 0xE9, 0xE8, 0xFA, 0xFC, 0xEB];
/// Họ i: mỗi chữ có thanh là một byte riêng (í ì ỉ ĩ ị).
const I_TONED: [u8; 5] = [0xED, 0xEC, 0xE6, 0xF3, 0xF2];

fn latin1(b: u8, upper: bool) -> char {
    // chữ hoa của byte dấu = byte chữ thường - 0x20 (Latin-1: ù -> Ù ...)
    char::from(if upper { b - 0x20 } else { b })
}

fn vni_push(c: char, out: &mut Vec<char>) {
    if c.is_ascii() {
        out.push(c);
        return;
    }
    let upper = c.is_uppercase();
    let lower = c.to_lowercase().next().unwrap_or(c);
    if lower == 'đ' {
        out.push(latin1(0xF1, upper));
        return;
    }
    let base = |ch: char| if upper { ch.to_ascii_uppercase() } else { ch };
    for (letters, fam) in FAMILIES {
        let Some(idx) = letters.chars().position(|x| x == lower) else {
            continue;
        };
        match fam {
            Fam::Plain(b) => {
                out.push(base(b));
                if idx > 0 {
                    out.push(latin1(TONE[idx - 1], upper));
                }
            }
            Fam::Hat(b) => {
                out.push(base(b));
                out.push(latin1(HAT[idx], upper));
            }
            Fam::Breve => {
                out.push(base('a'));
                out.push(latin1(BREVE[idx], upper));
            }
            Fam::I => {
                if idx == 0 {
                    out.push(base('i'));
                } else {
                    out.push(latin1(I_TONED[idx - 1], upper));
                }
            }
            Fam::Horn(code) => {
                out.push(latin1(code, upper));
                if idx > 0 {
                    out.push(latin1(TONE[idx - 1], upper));
                }
            }
        }
        return;
    }
    out.push(c);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn enc(cs: Charset, s: &str) -> String {
        cs.encode(s).into_iter().collect()
    }

    #[test]
    fn unicode_is_identity() {
        assert_eq!(enc(Charset::Unicode, "Việt Nam"), "Việt Nam");
    }

    #[test]
    fn tcvn3_tables_are_consistent() {
        assert_eq!(TCVN3_LOWER.chars().count(), TCVN3_BYTES.len());
        let set: HashSet<u8> = TCVN3_BYTES.iter().copied().collect();
        assert_eq!(set.len(), TCVN3_BYTES.len(), "mã bị trùng");
        assert!(TCVN3_BYTES.iter().all(|&b| b >= 0xA8));
    }

    #[test]
    fn tcvn3_known_strings() {
        let t = |s| enc(Charset::Tcvn3, s);
        assert_eq!(t("Việt Nam"), "ViÖt Nam");
        assert_eq!(t("tiếng"), "tiÕng");
        assert_eq!(t("người"), "ng\u{AD}êi");
        assert_eq!(t("được"), "\u{AE}\u{AD}îc");
        assert_eq!(t("của"), "cña");
        assert_eq!(t("không"), "kh«ng");
        assert_eq!(t("chính phủ"), "chÝnh phñ");
        assert_eq!(t("ở đâu"), "ë ®©u");
        assert_eq!(t("học"), "häc");
        assert_eq!(t("ngày"), "ngµy");
        // chữ hoa: Ă Â Ê Ô Ơ Ư Đ có mã riêng; chữ hoa có thanh dùng mã chữ thường
        assert_eq!(t("ĂÂÊÔƠƯĐ"), "\u{A1}\u{A2}\u{A3}\u{A4}\u{A5}\u{A6}\u{A7}");
        assert_eq!(t("Ệ"), t("ệ"));
    }

    #[test]
    fn tcvn3_is_one_unit_per_letter() {
        for c in TCVN3_LOWER.chars() {
            assert_eq!(Charset::Tcvn3.encode(&c.to_string()).len(), 1);
        }
    }

    #[test]
    fn vni_known_strings() {
        let v = |s| enc(Charset::VniWindows, s);
        assert_eq!(v("Việt Nam"), "Vieät Nam");
        assert_eq!(v("tiếng"), "tieáng");
        assert_eq!(v("người"), "ngöôøi");
        assert_eq!(v("đi"), "ñi");
        assert_eq!(v("hỏi"), "hoûi");
        assert_eq!(v("ngã"), "ngaõ");
        assert_eq!(v("học"), "hoïc");
        assert_eq!(v("nặng"), "naëng");
        assert_eq!(
            v("Cộng hòa xã hội chủ nghĩa"),
            "Coäng hoøa xaõ hoäi chuû nghóa"
        );
        assert_eq!(v("ĐƯỢC"), "ÑÖÔÏC");
        assert_eq!(v("Á À"), "AÙ AØ");
    }

    #[test]
    fn vni_all_letters_distinct_and_latin1() {
        let mut seen: HashSet<Vec<char>> = HashSet::new();
        for (letters, _) in FAMILIES {
            for c in letters.chars() {
                for ch in [c, c.to_uppercase().next().unwrap()] {
                    let e = Charset::VniWindows.encode(&ch.to_string());
                    assert!(e.iter().all(|&x| (x as u32) < 0x100), "{ch}: {e:?}");
                    assert!(seen.insert(e.clone()), "trùng mã: {ch} -> {e:?}");
                }
            }
        }
        for ch in ['đ', 'Đ'] {
            assert!(seen.insert(Charset::VniWindows.encode(&ch.to_string())));
        }
    }

    #[test]
    fn serde_names() {
        assert_eq!(
            serde_json::to_string(&Charset::VniWindows).unwrap(),
            "\"vni_windows\""
        );
        assert_eq!(
            serde_json::from_str::<Charset>("\"tcvn3\"").unwrap(),
            Charset::Tcvn3
        );
    }
}
