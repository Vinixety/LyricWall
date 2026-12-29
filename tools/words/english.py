#!/usr/bin/env python3
"""Learns how English spelling sounds, from the CMU Pronouncing Dictionary.

    python english.py cmudict.dict ../../assets/english.txt

Every letter gets a sound that depends on the letters around it. A longer context is only
kept where it corrects enough words. Common words that still come out wrong are listed
in full. src/sounds.rs reads the result."""
import collections, math, random, re, sys

IPA = dict(AA='ɑː', AE='æ', AH='ʌ', AO='ɔː', AW='aʊ', AY='aɪ', B='b', CH='tʃ', D='d', DH='ð', EH='ɛ', ER='ɜː', EY='eɪ', F='f',
           G='ɡ', HH='h', IH='ɪ', IY='iː', JH='dʒ', K='k', L='l', M='m', N='n', NG='ŋ', OW='oʊ', OY='ɔ', P='p', R='ɹ', S='s', SH='ʃ',
           T='t', TH='θ', UH='ʊ', UW='uː', V='v', W='w', Y='j', Z='z', ZH='ʒ')
COMMON = """a about above across after again against ago ain't air alive all almost alone along already always am an and angel another answer any
anybody anymore anyone anything anyway are aren't arms around as ask at away baby back bad be beautiful because become bed been before began begin behind
believe belong beneath beside best better between beyond big bird black blind blood blue body bones born both bottle bottom bought bound boy boys brain brand
break breathe breath bridge bright bring broken brother brought build burn but buy by call came can can't care caught cause chance change child children
christmas church city clear close closed clothes cloud club cold color come coming comes control could couldn't country couple course cover crazy cried cross crowd cry cut
dance danger dark daughter day dead death deep desire devil did didn't die different diamond do does doesn't doing done don't door doubt down dream drive drown during
each early earth easy either else empty end enemy enough even ever every everybody everyone everything everywhere evil eye eyes face fall false family far
father fear feel feeling fight final find fire first floor flower fly follow fool for forever forget forgive found four free friend friends from full future
game gave get ghost girl girls give given go god goes going gold gone gonna good goodbye got gotta great ground grow guess guitar gun guy had half hand hard has
have haven't he he'd he'll he's head hear heard heart heaven heavy hell hello help her here here's hero hey hi high him his hold hole holy home honest honey hope horse
hour house how huge human hundred hurt i i'd i'll i'm i've ice if imagine in inside into is isn't island it it's its join joy just keep kill kind king kiss knew knife know
known knows ladies lady land last late laugh laughing lead learn leave left let let's letter lie life light lightning like line lion listen little live lived lives living lonely
long look lord lose losing lost loud love lover loved loves low machine mad made magic make mama man many matter may maybe me mean memories memory might million mind minute miracle
mirror miss moment money monster moon more morning mother mountain mouth move moving much music must my myself name near need neighbor neither never new night nobody none no
nothing now ocean of off oh okay old on once one ones only open or ocean other our out outside over own pain paradise party peace people perfect phone picture piece place
play please poor power prayer pretty promise prove pull push put queen question quiet quite radio rain ready real really reason red remember rhythm right river road rock roll room rose
rough round run sad safe said same save saw say says scared school science sea search secret see seem seen self sense shadow shake shall she she'd she'll she's shot should
shoulder shouldn't show shut sick side sign silence since sing sister sky sleep slow smile smoke so soft sold soldier some somebody someone something sometimes somewhere son song soon sorry
soul sound south space speak special spirit stand star start stay steal still stole stone stop storm story straight strange stranger street strong such sugar summer sun sure surprise sweet swear
take taken talk taste taught tear tears tell than that that's the their them then there there's these they they'd they'll they're they've thing things think this those though thought thousand three
through throw thunder till time tired to today together told tomorrow tongue tonight too took top touch tough toward town treasure trouble true trust truth try turn twenty two ugly
under understand until up upon us use used very violence voice wait waiting walk wall want wanted war warm was wasn't waste watch water wave way we we'd we'll we're we've wear weather
week well went were weren't what what's when where where's whether which while whiskey white who who's whoa whole whom whose why wild will wind window wine wings winter wish with without woke woman women won won't
wonder word words work world worry worth would wouldn't write wrong wrote yeah year years yes yesterday yet you you'd you'll you're you've young your yours yourself""".split()


def read(path):
    out = {}
    for l in open(path, encoding='latin-1'):
        w, *p = l.split('#')[0].split()
        if re.fullmatch(r"[a-z']+", w) and w not in out:
            out[w] = [re.sub(r'\d', '', x) for x in p]
    return out


def align(w, p, cost):
    """The cheapest way to share the sounds out among the letters, at most two each."""
    n, m = len(w), len(p)
    best = [[1e9] * (m + 1) for _ in range(n + 1)]
    back = [[0] * (m + 1) for _ in range(n + 1)]
    best[0][0] = 0
    for i in range(n):
        for j in range(m + 1):
            b = best[i][j]
            if b > 1e8:
                continue
            for k in (0, 1, 2):
                if j + k <= m:
                    c = b + cost(w[i], tuple(p[j:j + k]))
                    if c < best[i + 1][j + k]:
                        best[i + 1][j + k], back[i + 1][j + k] = c, k
    if best[n][m] > 1e8:
        return None
    out, j = [], m
    for i in range(n, 0, -1):
        k = back[i][j]
        out.append(tuple(p[j - k:j]))
        j -= k
    return out[::-1]


def main():
    words = read(sys.argv[1])
    items = sorted(words.items())
    random.Random(1).shuffle(items)
    test, train = items[:4000], items[4000:]
    # Which sounds go with which letters: start from "appear at the same place in the word".
    count = collections.defaultdict(collections.Counter)
    for w, p in train[:30000]:
        for i, c in enumerate(w):
            for j, q in enumerate(p):
                count[c][(q,)] += math.exp(-3 * abs(i / len(w) - j / len(p)) * 4)
    for step in range(5):
        total = {c: sum(v.values()) for c, v in count.items()}

        def cost(c, ps):
            if step == 0:
                return {0: 3.0, 1: 0.0, 2: 6.0}[len(ps)] + sum(-math.log((count[c][(q,)] + 1e-3) / total[c]) for q in ps)
            return -math.log((count[c][ps] + 0.05) / (total[c] + 5)) + 0.4 * (len(ps) == 2)
        new = collections.defaultdict(collections.Counter)
        for w, p in train[:30000]:
            for c, ps in zip(w, align(w, p, cost) or []):
                new[c][ps] += 1
        count = new
    total = {c: sum(v.values()) for c, v in count.items()}
    shared = {w: align(w, p, cost) for w, p in train}
    # Contexts from short to long. Each rule has to earn its place.
    sizes = [(0, 0), (0, 1), (1, 0), (1, 1), (0, 2), (1, 2), (2, 1), (2, 2), (0, 3), (1, 3), (3, 1), (2, 3), (3, 3), (1, 4), (4, 2)]
    spots = []
    for w, a in shared.items():
        if a:
            s = '#' * 4 + w + '#' * 4
            spots += [(s, i + 4, ps) for i, ps in enumerate(a)]
    guess = [None] * len(spots)
    rules = {}
    for l, r in sizes:
        seen = collections.defaultdict(collections.Counter)
        now = collections.Counter()
        for (s, i, ps), g in zip(spots, guess):
            key = (s[i - l:i], s[i], s[i + 1:i + 1 + r])
            seen[key][ps] += 1
            now[key] += g == ps
        for key, c in seen.items():
            ps, n = c.most_common(1)[0]
            if n - now[key] >= (1 if l + r == 0 else 14):
                rules[key] = ps
        for n, (s, i, ps) in enumerate(spots):
            key = (s[i - l:i], s[i], s[i + 1:i + 1 + r])
            if key in rules:
                guess[n] = rules[key]

    def say(w):
        s, out = '#' * 4 + w + '#' * 4, []
        for i in range(4, 4 + len(w)):
            for l, r in reversed(sizes):
                ps = rules.get((s[i - l:i], s[i], s[i + 1:i + 1 + r]))
                if ps is not None:
                    out += ps
                    break
        return out

    def far(a, b):
        row = list(range(len(b) + 1))
        for i, x in enumerate(a):
            d, row[0] = row[0], i + 1
            for j, y in enumerate(b):
                d, row[j + 1] = row[j + 1], min(row[j] + 1, row[j + 1] + 1, d + (x != y))
        return row[-1]
    bad = sum(far(say(w), p) for w, p in test)
    print(f'{len(rules)} rules; new words: {100 * bad / sum(len(p) for _, p in test):.1f} % of the sounds wrong')
    ipa = lambda ps: ' '.join(IPA[p] for p in ps)
    with open(sys.argv[2], 'w', encoding='utf-8') as f:
        f.write('# How English spelling sounds. Made by tools/words/english.py from the CMU Pronouncing\n# Dictionary, copyright (C) 1993-2015 Carnegie Mellon University (see cmudict-LICENSE.txt).\n')
        f.write('sizes ' + ' '.join(f'{l}{r}' for l, r in sizes) + '\n')
        for (l, c, r), ps in sorted(rules.items(), key=lambda x: (x[0][1], len(x[0][0]) + len(x[0][2]), x[0])):
            f.write(f'{l}[{c}]{r}={ipa(ps)}\n')
        wrong = [w for w in dict.fromkeys(COMMON) if w in words and say(w) != words[w]]
        for w in wrong:
            f.write(f'{w}={ipa(words[w])}\n')
    print(f'{len(wrong)} common words in full')


main()
