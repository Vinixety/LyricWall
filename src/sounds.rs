//! How words sound, roughly: enough to recognise them in a song. English follows rules
//! learned from a dictionary (assets/english.txt); other languages are closer to their
//! spelling and only need the short tables below.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// The sounds that src/ears.rs can tell apart. The order belongs to its weights.
pub const SOUNDS: [&str; 70] = [
    "a", "aɪ", "aʊ", "b", "d", "dʒ", "e", "ee", "eɪ", "eː", "f", "h", "i", "iː", "j", "k", "l", "m", "n", "o", "oʊ", "oː", "p", "r", "s", "ss", "t",
    "ts", "tʃ", "tː", "u", "uː", "v", "w", "x", "y", "z", "æ", "ç", "ð", "ŋ", "ɐ", "ɑː", "ɑːɹ", "ɑ̃", "ɔ", "ɔː", "ɔ̃", "ə", "ɚ", "ɛ", "ɛ̃", "ɜ", "ɜː",
    "ɡ", "ɣ", "ɪ", "ɲ", "ɹ", "ɾ", "ʁ", "ʃ", "ʊ", "ʊɹ", "ʌ", "ʒ", "ʝ", "β", "θ", " ",
];
/// The gap between two words.
pub const GAP: u8 = 69;
/// Any sound that is not worked out, such as the name of a number.
const ANY: u8 = 48;

struct Tongue {
    /// Words that only this language uses a lot.
    common: &'static str,
    /// `letters=sounds`. `>xy` = only before x or y, `<xy` = only after them, `>#` = at the
    /// end of the word, `<#` = at the start, `>*` = before anything but a vowel or a
    /// letter n or m. Longer entries first; anything else as in `PLAIN`.
    rules: &'static str,
}

const PLAIN: &str = "a=a á=a à=a â=a ã=ɐ ă=ə ä=ɛ å=o æ=æ b=b c=k ch=tʃ ç=s ć=tʃ č=tʃ d=d đ=dʒ ď=d dž=dʒ dj=dʒ e=e é=e è=ɛ ê=ɛ ë=ɛ ě=ɛ ę=ɛ̃ f=f g=ɡ \
    gj=dʒ ğ= h=h i=i í=i ì=i î=i ï=i ı=ə j=j k=k l=l ĺ=l ľ=l ł=w lj=l,j m=m n=n ñ=ɲ ń=ɲ ň=ɲ nj=ɲ o=o ó=o ò=o ô=o õ=o ö=ɜː ø=ɜː ő=ɜː œ=ɜː \
    p=p ph=f q=k qu=k,w r=ɾ ř=ʒ s=s ś=ʃ š=ʃ ș=ʃ ş=ʃ sh=ʃ ß=s t=t ț=ts ţ=ts ť=t th=t ts=ts u=u ú=u ù=u û=u ü=y ů=u ű=y v=v w=v x=k,s xh=dʒ y=i \
    y>aeou=j ý=i ÿ=i z=z ź=ʒ ż=ʒ ž=ʒ zh=ʒ ą=ɔ̃ \
    а=a б=b в=v г=ɡ д=d дж=dʒ е=ɛ ё=j,o ж=ʒ з=z и=i й=j к=k л=l м=m н=n о=ɔ п=p р=ɾ с=s т=t у=u ф=f х=x ц=ts ч=tʃ ш=ʃ щ=ʃ,t ъ=ə ь= ы=ɪ э=ɛ \
    ю=j,u я=j,a і=i ї=j,i є=j,ɛ ґ=ɡ ў=w ѓ=dʒ ќ=k љ=l,j њ=ɲ џ=dʒ ѕ=d,z ј=j ћ=tʃ ђ=dʒ \
    α=a ά=a αι=ɛ β=v γ=ɣ δ=ð ε=ɛ έ=ɛ ει=i ζ=z η=i ή=i θ=θ ι=i ί=i ϊ=i κ=k λ=l μ=m μπ=b ν=n ντ=d ξ=k,s ο=o ό=o οι=i ου=u ού=u π=p ρ=ɾ σ=s ς=s τ=t \
    υ=i ύ=i φ=f χ=x ψ=p,s ω=o ώ=o";

/// English has its own rules and comes first.
const TONGUES: [Tongue; 10] = [
    Tongue { common: "the you and i to me my it that we on your for of be don't i'm all with this what know just like oh when can", rules: "" },
    Tongue {
        common: "que de la el y no en mi te un tu los se lo una con por para yo las como más si es del ya me está todo quiero",
        rules: "ch=tʃ ll=ʝ rr=r r<#=r qu=k gu>eiéí=ɡ gü=ɡ,w c>eiéí=s g>eiéí=x j=x h= z=s v=b y>#=i y=ʝ hu>ea=w x=k,s ñ=ɲ",
    },
    Tongue {
        common: "que não de eu você é um uma meu com do pra da minha se mais tudo só muito nosso seu sou vai",
        rules: "nh=ɲ lh=l,j ch=ʃ rr=h r<#=h ss=s qu>ei=k qu=k,w gu>ei=ɡ c>eiéíê=s g>eiéíê=ʒ j=ʒ h= x=ʃ ão=ɐ,w ões=o,ɪ,s ê=e ô=o é=ɛ ó=ɔ s<aeiou>aeiou=z o>#=u e>#=i m>#= ",
    },
    Tongue {
        common: "je de la les le et que pas tu un une dans est c'est moi mon pour j'ai des qui sur toi ma ne plus on il en ce mais",
        rules: "eau=o eaux=o aux=o au=o ou=u où=u oû=u oi=w,a oî=w,a aî=ɛ ai=ɛ ei=ɛ eu=ɜː œu=ɜː œ=ɜː an>*=ɑ̃ am>*=ɑ̃ en>*=ɑ̃ em>*=ɑ̃ ent>#= ien=j,ɛ̃ ain>*=ɛ̃ ein>*=ɛ̃ \
                in>*=ɛ̃ im>*=ɛ̃ yn>*=ɛ̃ on>*=ɔ̃ om>*=ɔ̃ un>*=ɛ̃ oin=w,ɛ̃ ch=ʃ gn=ɲ ph=f th=t qu=k gu>eiéè=ɡ ç=s c>eiéèêy=s g>eiéèêy=ʒ ge>ao=ʒ j=ʒ u=y û=y r=ʁ h= \
                ill<aeou=j ill=i,j il<ae>#=j er>#=e ez>#=e et>#=ɛ es>#=ə e=ə s<aeiouéè>aeiouéè=z ss=s s>#= t>#= d>#= x>#= z>#= p>#= ts>#= ds>#= é=e è=ɛ ê=ɛ y=i w=w tion=s,j,ɔ̃ '=",
    },
    Tongue {
        common: "ich und die der du nicht das ist ein mir mich es wir zu wie auf den mit so was dich bin hab dir für wenn nur doch",
        rules: "sch=ʃ tsch=tʃ ch<aou=x ch=ç chs=k,s ck=k ei=aɪ ai=aɪ ie=iː ieh=iː eu=ɔ äu=ɔ au=aʊ tz=ts z=ts w=v v=f st<#=ʃ,t sp<#=ʃ,p s<#>aeiouäöü=z s<aeiou>aeiou=z ss=s ß=s ä=ɛ \
                ö=ɜː ü=y qu=k,v th=t ph=f ng=ŋ nk=ŋ,k e>#=ə er>#=ɜ en>#=ə,n ah=ɑː eh=eː ih=iː oh=oː uh=uː äh=ɛ öh=ɜː üh=y aa=ɑː ee=eː oo=oː h<aeiouäöü>aeiouäöü= ig>#=ɪ,ç i=ɪ e=ɛ o=ɔ u=ʊ r=ɾ j=j y=y \
                b>#=p d>#=t g>#=k",
    },
    Tongue {
        common: "che di la il non e un mi sono è per una ti con nel questo più del se come io ma lo sei al amore",
        rules: "chi=k,i che=k,e ch=k gh=ɡ sci>aou=ʃ sc>eiì=ʃ ci>aou=tʃ gi>aou=dʒ c>eièì=tʃ g>eièì=dʒ gli=l,j gn=ɲ z=ts zz=ts h= qu=k,w r=ɾ rr=r s<aeiou>aeiou=z u>aeio=w",
    },
    Tongue {
        common: "nie się w na i to jak że ja z jest mnie co tak mi już ty jej o po gdy",
        rules: "cz=tʃ sz=ʃ rz=ʒ ch=x h=x dz=d,z dź=dʒ dż=dʒ ci>aąeęouó=tʃ si>aąeęouó=ʃ zi>aąeęouó=ʒ ni>aąeęouó=ɲ c=ts ł=w w=v y=ɪ ó=u ą=ɔ̃ ę=ɛ̃ ą>#=ɔ̃ ę>#=ɛ ć=tʃ",
    },
    Tongue { common: "bir ve bu ben sen gibi ne için aşk beni seni yok var çok da de sana bana kalp her", rules: "c=dʒ ç=tʃ ş=ʃ ğ= ı=ə ö=ɜː ü=y j=ʒ y=j h=h" },
    // Croatian, Bosnian, Serbian, Slovene and their neighbours in Latin letters.
    Tongue {
        common: "je da ne u i se na sam mi ti što kao samo nisam za ja te od me si više nije bez kad srce moj",
        rules: "c=ts č=tʃ ć=tʃ dž=dʒ đ=dʒ lj=l,j nj=ɲ š=ʃ ž=ʒ h=x y=i ya=j,a yu=j,u sh=ʃ zh=ʒ ch=tʃ",
    },
    // Anything else, also Bulgarian and Russian in Latin letters.
    Tongue { common: "", rules: "ch=tʃ sh=ʃ zh=ʒ ts=ts kh=x sht=ʃ,t ck=k ng=ŋ,ɡ ya=j,a yu=j,u" },
];

/// A language, as a place in `TONGUES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lang(u8);

struct Rule {
    letters: Vec<char>,
    after: Option<Vec<char>>,
    before: Option<Vec<char>>,
    sounds: Vec<u8>,
}

struct English {
    sizes: Vec<(usize, usize)>,
    rules: HashMap<(String, char, String), Vec<u8>>,
    whole: HashMap<String, Vec<u8>>,
}

fn id(s: &str) -> u8 {
    SOUNDS.iter().position(|x| *x == s).unwrap_or(ANY as usize) as u8
}

/// The longest first, and those with a condition before those without.
fn rank(r: &Rule) -> std::cmp::Reverse<usize> {
    std::cmp::Reverse(r.letters.len() * 4 + r.after.is_some() as usize + r.before.is_some() as usize)
}

fn table(src: &str) -> Vec<Rule> {
    src.split_whitespace()
        .filter_map(|r| {
            let (l, s) = r.split_once('=')?;
            let (l, before) = l.split_once('>').map_or((l, None), |x| (x.0, Some(x.1.chars().collect())));
            let (l, after) = l.split_once('<').map_or((l, None), |x| (x.0, Some(x.1.chars().collect())));
            Some(Rule { letters: l.chars().collect(), after, before, sounds: s.split(',').filter(|s| !s.is_empty()).map(id).collect() })
        })
        .collect()
}

fn tables() -> &'static (English, Vec<Vec<Rule>>) {
    static T: OnceLock<(English, Vec<Vec<Rule>>)> = OnceLock::new();
    T.get_or_init(|| {
        let mut e = English { sizes: vec![], rules: HashMap::new(), whole: HashMap::new() };
        for l in include_str!("../assets/english.txt").lines().filter(|l| !l.starts_with('#') || l.contains('[')) {
            if let Some(s) = l.strip_prefix("sizes ") {
                e.sizes = s.split(' ').map(|p| ((p.as_bytes()[0] - b'0') as usize, (p.as_bytes()[1] - b'0') as usize)).collect();
            } else if let Some((k, v)) = l.split_once('=') {
                let v = v.split_whitespace().map(id).collect();
                match k.split_once('[').and_then(|(a, b)| Some((a, b.split_once(']')?))) {
                    Some((a, (c, b))) => e.rules.insert((a.into(), c.chars().next().unwrap_or(' '), b.into()), v),
                    None => e.whole.insert(k.into(), v),
                };
            }
        }
        (e, TONGUES
            .iter()
            .map(|t| {
                let mut own = table(t.rules);
                let done: Vec<_> = own.iter().filter(|r| r.after.is_none() && r.before.is_none()).map(|r| r.letters.clone()).collect();
                own.extend(table(PLAIN).into_iter().filter(|r| !done.contains(&r.letters)));
                own.sort_by_key(rank);
                own
            })
            .collect())
    })
}

fn english(w: &str) -> Vec<u8> {
    let e = &tables().0;
    if let Some(s) = e.whole.get(w) {
        return s.clone();
    }
    // singin' = singing
    if let Some(s) = w.strip_suffix("in'") {
        return english(&format!("{s}ing"));
    }
    let c: Vec<char> = "####".chars().chain(w.chars()).chain("####".chars()).collect();
    let mut out = Vec::new();
    for i in 4..c.len() - 4 {
        for &(l, r) in e.sizes.iter().rev() {
            let key = (c[i - l..i].iter().collect(), c[i], c[i + 1..i + 1 + r].iter().collect());
            if let Some(s) = e.rules.get(&key) {
                out.extend(s);
                break;
            }
        }
    }
    out
}

fn spelled(w: &str, rules: &[Rule]) -> Vec<u8> {
    let c: Vec<char> = w.chars().collect();
    let vowel = |c: char| "aeiouyáàâãäåéèêëíìîïóòôõöúùûüœæ".contains(c);
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let hit = rules.iter().find(|r| {
            let n = r.letters.len();
            c[i..].starts_with(&r.letters)
                && r.before.as_ref().is_none_or(|b| match c.get(i + n) {
                    None => b.contains(&'#') || b.contains(&'*'),
                    Some(x) => b.contains(x) || b.contains(&'*') && !vowel(*x) && !"nm".contains(*x),
                })
                && r.after.as_ref().is_none_or(|a| match i {
                    0 => a.contains(&'#'),
                    _ => a.contains(&c[i - 1]),
                })
        });
        match hit {
            Some(r) => {
                // Double letters are one sound.
                if !(r.sounds.len() == 1 && out.last() == Some(&r.sounds[0]) && i > 0 && c[i - 1] == c[i]) {
                    out.extend(&r.sounds);
                }
                i += r.letters.len();
            }
            None => i += 1,
        }
    }
    out
}

/// Only the letters, and an apostrophe inside or after a word.
fn clean(w: &str) -> String {
    let s: String = w.to_lowercase().replace(['\u{2019}', '`', '\u{b4}'], "'");
    s.chars().filter(|c| c.is_alphabetic() || *c == '\'').collect::<String>().trim_start_matches('\'').to_string()
}

/// Which language each line is in. Lines in another language than the rest are common.
pub fn languages(lines: &[Vec<String>]) -> Vec<Lang> {
    static C: OnceLock<Vec<HashSet<&'static str>>> = OnceLock::new();
    let common = C.get_or_init(|| TONGUES.iter().map(|t| t.common.split(' ').collect()).collect());
    let hits = |l: &Vec<String>| -> Vec<f32> {
        let w: Vec<String> = l.iter().map(|w| clean(w)).collect();
        common.iter().map(|c| w.iter().filter(|w| c.contains(w.as_str())).count() as f32).collect()
    };
    let each: Vec<Vec<f32>> = lines.iter().map(hits).collect();
    let words = lines.iter().map(|l| l.len()).sum::<usize>().max(1) as f32;
    let whole: Vec<f32> = (0..TONGUES.len()).map(|t| each.iter().map(|e| e[t]).sum::<f32>() / words).collect();
    let last = TONGUES.len() - 1;
    each.iter()
        .map(|e| {
            let score = |t: usize| if t == last { 0.6 } else { e[t] + 10.0 * whole[t] };
            Lang((0..=last).max_by(|a, b| score(*a).total_cmp(&score(*b)).then(b.cmp(a))).unwrap() as u8)
        })
        .collect()
}

/// The sounds of one word; never empty. `None` = in letters that this cannot read.
pub fn sounds(word: &str, lang: Lang) -> Option<Vec<u8>> {
    let w = clean(word);
    let known = w.chars().all(|c| c == '\'' || matches!(c, 'a'..='z' | '\u{c0}'..='\u{24f}' | '\u{370}'..='\u{52f}' | '\u{1e00}'..='\u{1fff}'));
    if !known {
        return None;
    }
    let latin = w.chars().all(|c| c < '\u{250}');
    let out = if latin && lang.0 == 0 { english(&w) } else { spelled(&w, &tables().1[if latin { lang.0 as usize } else { TONGUES.len() - 1 }]) };
    Some(if out.is_empty() { vec![ANY] } else { out })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(line: &str) -> String {
        let l: Vec<String> = line.split(' ').map(str::to_string).collect();
        let lang = languages(&[l.clone()])[0];
        let w = |w: &String| sounds(w, lang).unwrap().iter().map(|s| SOUNDS[*s as usize]).collect::<String>();
        l.iter().map(w).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn words_sound_right() {
        let mut wrong = vec![];
        for (line, want) in [
            ("I know that you and me", "aɪ noʊ ðæt juː ʌnd miː"),
            ("the light, tonight!", "ðʌ laɪt tʌnaɪt"),
            ("Пак и пак те търся", "pak i pak tɛ təɾsja"),
            ("que yo no quiero la noche", "ke ʝo no kieɾo la notʃe"),
            ("je ne veux pas dans la nuit", "ʒə nə vɜː pa dɑ̃ la nyi"),
            ("ich weiß nicht wie schön das ist", "ɪç vaɪs nɪçt viː ʃɜːn das ɪst"),
            ("il cielo che non ho", "il tʃielo ke non o"),
            ("nema više šećera u srcu", "nema viʃe ʃetʃeɾa u sɾtsu"),
            ("Pak i pak te tarsya", "pak i pak te taɾsja"),
        ] {
            if say(line) != want {
                wrong.push(format!("{line}: {} instead of {want}", say(line)));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn every_word_has_a_sound() {
        let en = Lang(0);
        for w in ["1999", "...", "'", "hmm", "l'amour", "Ωμέγα", "ÿ"] {
            assert!(!sounds(w, en).unwrap().is_empty(), "{w}");
        }
        assert!(sounds("愛してる", en).is_none());
        assert!(sounds("사랑", en).is_none());
    }

    #[test]
    fn a_line_can_be_in_another_language() {
        let l = |s: &str| s.split(' ').map(str::to_string).collect::<Vec<_>>();
        let got = languages(&[l("you know that i want you"), l("todo lo que yo quiero es bailar"), l("dance with me all night")]);
        assert_eq!((got[0], got[2]), (Lang(0), Lang(0)));
        assert_eq!(got[1], Lang(1));
    }
}
