#!/usr/bin/env python3
"""Build Stellar's Steam class map: new hashed class -> the names themes use.

Steam's client UI is built from CSS modules. Up to November 2026 Steam's
bundles (webpack) carried each module's export table, e.g.
`e.exports = {BottomBar: "_3vCzSrrXZzZjVJFZNg9SGu"}`, and Stellar read those
tables from Steam's own files at runtime. Since the December 2026 client
(Vite/Rolldown, Lightning CSS) the tables are gone: every class is a bare
12-character hash like `LSS0qxTFA50-`, and nothing on disk says which one is
`BottomBar`.

The new hashes stay the same from build to build, so the link can be worked
out once, offline, from two public builds of Steam's UI:

* an old build, whose export tables give readable name -> old hash, and
* a new build, whose CSS holds the same rules under the new hashes.

Each old class is matched to the new class whose rules (selectors and
declarations, normalised so that minifier differences don't count) are the
same, first where that is unique, then by position between matched
neighbours, since both builds keep each module's rules in source order.

Usage (both directories are a `steamui` folder, e.g. from
github.com/SteamDatabase/SteamTracking, `ClientExtracted/steamui`):

    python3 -I tools/steam-classes/build.py OLD_STEAMUI NEW_STEAMUI \
        --label "old: changelist N, new: changelist M" \
        > crates/stellar-loader/data/steam-classes.txt

Optional: `--check MAP.json` compares the result with another table
({"map": {old: new}, "multi": {old: [new, ...]}}) and prints the agreement.

Output: one line per new hash, `new<TAB>name name ...`, where the names are
the readable names and the old hash. Nothing here runs Steam's code: the
bundles are read as text.
"""

import argparse
import collections
import json
import pathlib
import re
import sys

OLD_HASH = re.compile(r"^[A-Za-z_-][A-Za-z0-9_-]{18,25}$")
NEW_HASH = re.compile(r"^_?[A-Za-z0-9_-]{11}-$")
CLASS = re.compile(r"\.(-?[A-Za-z_][A-Za-z0-9_-]*)")


# --- export tables (old build) ------------------------------------------------

def export_tables(src):
    """readable name -> old hashes, from `<x>.exports = {k: "v", ...}`."""
    names = collections.defaultdict(set)
    for m in re.finditer(r"[A-Za-z0-9_$]\.exports\s*=\s*\{", src):
        body_start = m.end()
        end = body_start
        while end < len(src) and src[end] not in "{}":
            end += 1
        if end >= len(src) or src[end] != "}":
            continue
        body = src[body_start:end]
        for key, value in _pairs(body):
            for h in value.split():
                if h != key and OLD_HASH.match(h):
                    names[key].add(h)
    return names


def _pairs(body):
    for entry in re.finditer(
        r"""(?:"([^"]+)"|'([^']+)'|([A-Za-z_$][\w$-]*))\s*:\s*(?:"([^"]*)"|'([^']*)'|`([^`]*)`)""",
        body,
    ):
        key = entry.group(1) or entry.group(2) or entry.group(3)
        value = entry.group(4) or entry.group(5) or entry.group(6) or ""
        if key in ("__proto__", "prototype", "constructor"):
            continue
        yield key, value


# --- CSS ----------------------------------------------------------------------

def strip_comments(css):
    return re.sub(r"/\*.*?\*/", "", css, flags=re.S)


def rules(css, ctx=""):
    """Yield (context, selector, [decl, ...]) for every style rule."""
    i, n = 0, len(css)
    while i < n:
        j = css.find("{", i)
        if j < 0:
            return
        head = css[i:j].strip()
        depth, k = 1, j + 1
        while k < n and depth:
            if css[k] == "{":
                depth += 1
            elif css[k] == "}":
                depth -= 1
            k += 1
        body = css[j + 1 : k - 1]
        i = k
        if head.startswith("@"):
            word = head.split(None, 1)[0].lower()
            if word in ("@media", "@supports", "@container", "@layer", "@document"):
                yield from rules(body, ctx + " " + norm_space(head))
            continue
        yield ctx, head, [d for d in (norm_decl(x) for x in split_decls(body)) if d]


def split_decls(body):
    out, cur, depth, quote = [], [], 0, None
    for ch in body:
        if quote:
            cur.append(ch)
            if ch == quote:
                quote = None
            continue
        if ch in "\"'":
            quote = ch
        elif ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        elif ch == ";" and depth == 0:
            out.append("".join(cur))
            cur = []
            continue
        cur.append(ch)
    out.append("".join(cur))
    return out


def norm_space(s):
    return re.sub(r"\s+", " ", s).strip()


NAMED = {
    "white": (255, 255, 255, 255),
    "black": (0, 0, 0, 255),
    "transparent": (0, 0, 0, 0),
    "red": (255, 0, 0, 255),
}


def color(v):
    v = v.lower()
    m = re.fullmatch(r"#([0-9a-f]{3,8})", v)
    if m:
        h = m.group(1)
        if len(h) in (3, 4):
            h = "".join(c * 2 for c in h)
        if len(h) == 6:
            h += "ff"
        if len(h) != 8:
            return None
        return tuple(int(h[i : i + 2], 16) for i in range(0, 8, 2))
    m = re.fullmatch(r"rgba?\(([^)]*)\)", v)
    if m:
        parts = [p for p in re.split(r"[\s,/]+", m.group(1).strip()) if p]
        if len(parts) not in (3, 4):
            return None
        try:
            rgb = [round(float(p[:-1]) * 2.55) if p.endswith("%") else round(float(p)) for p in parts[:3]]
            a = parts[3] if len(parts) == 4 else "1"
            a = float(a[:-1]) / 100 if a.endswith("%") else float(a)
        except ValueError:
            return None
        return (*rgb, round(a * 255))
    return NAMED.get(v)


def norm_value(v):
    v = norm_space(v.replace("!important", " !important")).lower()
    v = v.replace("'", '"')
    v = re.sub(r"\s*([,/()])\s*", r"\1", v)

    def col(m):
        c = color(m.group(0))
        return "c(%d,%d,%d,%d)" % c if c else m.group(0)

    v = re.sub(r"#[0-9a-fA-F]{3,8}\b|rgba?\([^)]*\)|\b(?:white|black|transparent)\b", col, v)

    def num(m):
        x = float(m.group(1))
        unit = m.group(2) or ""
        if unit == "ms":
            x, unit = x / 1000, "s"
        if x == 0 and unit in ("px", "em", "rem", "%", "vh", "vw", ""):
            return "0"
        s = ("%.4f" % x).rstrip("0").rstrip(".")
        return s + unit

    v = re.sub(r"(?<![\w#-])(-?\d*\.?\d+)([a-z%]*)", num, v)
    # Spellings the two minifiers choose differently.
    v = v.replace(" !important", "!important").replace("translatex(", "translate(")
    v = v.replace("farthest-corner ", "").replace("farthest-corner", "")
    for word, deg in (("to right", "90deg"), ("to left", "270deg"), ("to top", "0deg"), ("to bottom,", "")):
        v = v.replace("(" + word, "(" + deg)
    return v


def norm_shadow(v):
    """box-shadow / text-shadow: each shadow's parts in a fixed order, with a
    zero spread left out (Lightning CSS drops it and moves the colour)."""
    shadows = []
    for s in split_top(v, ","):
        parts = re.findall(r"c\([^)]*\)|[^\s]+", s.replace("!important", ""))
        colours = [p for p in parts if p.startswith("c(")]
        words = [p for p in parts if not p.startswith("c(") and not re.match(r"^-?[\d.]", p)]
        lengths = [p for p in parts if re.match(r"^-?[\d.]", p)]
        while len(lengths) > 2 and lengths[-1] == "0":
            lengths.pop()
        shadows.append(" ".join(words + lengths + colours))
    return ",".join(shadows) + ("!important" if "!important" in v else "")


def split_top(v, sep):
    out, cur, depth = [], [], 0
    for ch in v:
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        if ch == sep and depth == 0:
            out.append("".join(cur))
            cur = []
        else:
            cur.append(ch)
    out.append("".join(cur))
    return out


def norm_decl(d):
    if ":" not in d:
        return None
    prop, value = d.split(":", 1)
    prop = prop.strip().lower()
    if not prop or prop.startswith("-webkit-") or prop.startswith("-moz-") or prop.startswith("-ms-"):
        return None
    value = norm_value(value)
    if prop in ("box-shadow", "text-shadow"):
        value = norm_shadow(value)
    return prop + ":" + value


# --- per-build index ------------------------------------------------------------

class Build:
    def __init__(self, steamui, is_hash):
        self.order = []  # class tokens in order of first appearance
        self.rules = collections.defaultdict(list)  # token -> [(shape, decls)]
        self.props = collections.defaultdict(set)
        self.decls = collections.defaultdict(set)
        self.values = collections.defaultdict(set)
        self.shapes = collections.defaultdict(set)
        seen = set()
        css_files = sorted(pathlib.Path(steamui).rglob("*.css"))
        for path in css_files:
            text = strip_comments(path.read_text(errors="replace"))
            for ctx, selector, decls in rules(text):
                for sel in split_selectors(selector):
                    tokens = [t for t in CLASS.findall(sel) if is_hash(t)]
                    for t in tokens:
                        if t not in seen:
                            seen.add(t)
                            self.order.append(t)
                        shape = ctx + "|" + CLASS.sub(
                            # Other classes are wildcards: the new build
                            # leaves some of them unhashed (`._DialogInputContainer`).
                            lambda m: ".&" if m.group(1) == t else ".?",
                            norm_selector(sel),
                        )
                        self.rules[t].append((shape, tuple(sorted(decls))))
                        self.shapes[t].add(shape)
                        self.props[t].update(shape + ">" + family(d.split(":", 1)[0]) for d in decls)
                        self.decls[t].update(shape + ">" + d for d in decls)
                        # Lengths and colours survive the shorthands Lightning
                        # CSS folds longhands into (`background-size` into
                        # `background`), so they count on their own too.
                        for d in decls:
                            self.values[t].update(shape + ">" + v for v in VALUE.findall(d.split(":", 1)[1]))
        self.pos = {t: i for i, t in enumerate(self.order)}

    def key(self, t):
        return tuple(sorted(set(self.rules[t])))


VALUE = re.compile(r"c\([^)]*\)|-?\d*\.?\d+[a-z%]*")

SHORTHANDS = (
    "background", "transition", "animation", "mask", "grid-template", "font", "overflow",
    "border-radius", "outline", "padding", "margin", "inset", "gap", "place-",
)


def family(prop):
    """Longhands and their shorthand count as one property."""
    if prop in ("flex-direction", "flex-wrap", "flex-flow"):
        return "flex-flow"
    if prop in ("top", "right", "bottom", "left"):
        return "inset"
    for f in SHORTHANDS:
        if prop.startswith(f):
            return f
    return prop


PART = re.compile(r"\.[?&]|::?[\w-]+(?:\([^()]*(?:\([^()]*\)[^()]*)*\))?|\[[^\]]*\]|[^.:\[]+")


def norm_selector(sel):
    """Spacing, `::after` vs `:after`, and the order of the parts of each
    compound selector (`:not(.x):hover` vs `:hover:not(.x)`) don't count."""
    sel = norm_space(sel)
    sel = re.sub(r"\s*([>+~,])\s*", r" \1 ", sel)
    sel = re.sub(r"\(\s*", "(", sel)
    sel = re.sub(r"\s*\)", ")", sel)
    sel = re.sub(r"::(after|before|first-line|first-letter)\b", r":\1", sel)
    out = []
    for compound in norm_space(sel).split(" "):
        parts = PART.findall(compound)
        if "".join(parts) != compound or not parts:
            out.append(compound)
            continue
        head = [] if parts[0][0] in ".:[" else [parts.pop(0)]
        out.append("".join(head + sorted(parts)))
    return " ".join(out)


def split_selectors(selector):
    out, cur, depth = [], [], 0
    for ch in selector:
        if ch in "([":
            depth += 1
        elif ch in ")]":
            depth -= 1
        if ch == "," and depth == 0:
            out.append("".join(cur))
            cur = []
        else:
            cur.append(ch)
    out.append("".join(cur))
    return [s.strip() for s in out if s.strip()]


def jaccard(a, b):
    if not a and not b:
        return 1.0
    return len(a & b) / len(a | b)


def similarity(old, new, o, n):
    return (
        0.3 * jaccard(old.decls[o], new.decls[n])
        + 0.25 * jaccard(old.values[o], new.values[n])
        + 0.25 * jaccard(old.props[o], new.props[n])
        + 0.2 * jaccard(old.shapes[o], new.shapes[n])
    )


# --- matching ------------------------------------------------------------------

def match(old, new):
    pairs = {}
    taken = set()

    # 1. Identical rule sets, unique on both sides.
    by_old = collections.defaultdict(list)
    by_new = collections.defaultdict(list)
    for t in old.order:
        by_old[old.key(t)].append(t)
    for t in new.order:
        by_new[new.key(t)].append(t)
    for k, olds in by_old.items():
        news = by_new.get(k, [])
        if len(olds) == 1 and len(news) == 1:
            pairs[olds[0]] = news[0]
            taken.add(news[0])

    # 1b. Steam bundles some modules more than once, so the same rules exist
    #     in several copies. With as many copies on each side, pair them in
    #     order, but keep a pair only if a neighbour agrees: a copied module
    #     is a run of such classes, while a lone generic rule (`.x .y
    #     {font-size: 12px}`) shared by unrelated modules is not.
    tent = {}
    for k, olds in by_old.items():
        news = by_new.get(k, [])
        if 1 < len(olds) == len(news) and all(o not in pairs for o in olds):
            for o, n in zip(sorted(olds, key=old.pos.get), sorted(news, key=new.pos.get)):
                tent[o] = n
    both = {**pairs, **tent}
    for o, n in tent.items():
        if agreeing_neighbours(old, new, both, o, n):
            pairs[o] = n
            taken.add(n)

    # 2. Between matched neighbours, both builds keep source order: walk the
    #    gaps and pair what fits.
    for _ in range(6):
        added = fill_gaps(old, new, pairs, taken)
        # Identical rule sets that were ambiguous globally: settle them in
        # order of position near matched neighbours.
        added += settle_ties(old, new, pairs, taken, by_old, by_new)
        if not added:
            added = leftovers(old, new, pairs, taken, by_old, by_new)
        if not added:
            break
    return pairs


def leftovers(old, new, pairs, taken, by_old, by_new):
    """Modules that moved: identical rules now unique among what's left, then
    a clearly best match by similarity."""
    added = 0
    for k, olds in by_old.items():
        olds = [o for o in olds if o not in pairs]
        news = [n for n in by_new.get(k, []) if n not in taken]
        if len(olds) == 1 and len(news) == 1:
            pairs[olds[0]] = news[0]
            taken.add(news[0])
            added += 1
    free = [n for n in new.order if n not in taken]
    by_prop = collections.defaultdict(list)
    for n in free:
        for p in new.props[n]:
            by_prop[p].append(n)
    claims = collections.defaultdict(list)
    for o in old.order:
        if o in pairs or not old.props[o]:
            continue
        cands = {n for p in old.props[o] for n in by_prop.get(p, ())}
        scored = sorted(((similarity(old, new, o, n), n) for n in cands), reverse=True)
        best = scored[0][0] if scored else 0
        second = scored[1][0] if len(scored) > 1 else 0
        if (
            best >= 0.75 and best - second >= 0.15
            or best >= 0.5 and best - second >= 0.15
            or best >= 0.4 and best >= 2 * second
        ):
            claims[scored[0][1]].append(o)
    for n, os_ in claims.items():
        if len(os_) == 1:
            pairs[os_[0]] = n
            taken.add(n)
            added += 1
    return added


def agreeing_neighbours(old, new, pairs, o, n, reach=(-2, -1, 1, 2)):
    count = 0
    for d in reach:
        i, j = old.pos[o] + d, new.pos[n] + d
        if 0 <= i < len(old.order) and 0 <= j < len(new.order) and pairs.get(old.order[i]) == new.order[j]:
            count += 1
    return count


def anchors(old, new, pairs):
    """Matched old positions whose new positions increase with them."""
    seq = sorted((old.pos[o], new.pos[n]) for o, n in pairs.items())
    return seq


def fill_gaps(old, new, pairs, taken):
    added = 0
    seq = anchors(old, new, pairs)
    for (op, np_), (oq, nq) in zip(seq, seq[1:]):
        if oq - op <= 1 or nq <= np_ or nq - np_ <= 1:
            continue
        olds = [t for t in old.order[op + 1 : oq] if t not in pairs]
        news = [t for t in new.order[np_ + 1 : nq] if t not in taken]
        if not olds or not news or len(olds) > 40 or len(news) > 40:
            continue
        if len(olds) == len(news):
            # Same-sized gap between neighbours that agree: pair in order
            # when each pair's rules look alike, if only by their properties
            # (values the two minifiers spell differently don't count).
            ok = all(
                similarity(old, new, o, n) >= 0.35 or jaccard(old.props[o], new.props[n]) >= 0.6
                for o, n in zip(olds, news)
            )
            if ok:
                for o, n in zip(olds, news):
                    pairs[o] = n
                    taken.add(n)
                    added += 1
                continue
        # Different counts: greedy best pairs, in order.
        j = 0
        for o in olds:
            best, best_s, best_j = None, 0.0, None
            for k in range(j, len(news)):
                if news[k] in taken:
                    continue
                s = similarity(old, new, o, news[k])
                if s > best_s:
                    best, best_s, best_j = news[k], s, k
            if best and best_s >= 0.6:
                pairs[o] = best
                taken.add(best)
                j = best_j + 1
                added += 1
    return added


def settle_ties(old, new, pairs, taken, by_old, by_new):
    added = 0
    for k, olds in by_old.items():
        olds = [o for o in olds if o not in pairs]
        news = [n for n in by_new.get(k, []) if n not in taken]
        if not olds or not news:
            continue
        for o in olds:
            # The new candidate whose matched neighbours agree with o's.
            ranked = sorted(
                ((agreeing_neighbours(old, new, pairs, o, n), n) for n in news if n not in taken),
                reverse=True,
            )
            if ranked and ranked[0][0] > 0 and (len(ranked) == 1 or ranked[0][0] > ranked[1][0]):
                n = ranked[0][1]
                pairs[o] = n
                taken.add(n)
                added += 1
    return added


# --- main ----------------------------------------------------------------------

def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("old")
    ap.add_argument("new")
    ap.add_argument("--check", help="another old->new table to compare with")
    ap.add_argument("--label", default="", help="where the two builds came from, for the header")
    args = ap.parse_args()

    names = collections.defaultdict(set)
    for path in sorted(pathlib.Path(args.old).glob("*.js")):
        for name, hashes in export_tables(path.read_text(errors="replace")).items():
            for h in hashes:
                names[h].add(name)

    # Only what the old tables list is a hash. Plain class names of the same
    # length (`ModalOverlayBackground`) stay as they are in the new build, so
    # mapping them would put names on the wrong elements.
    old = Build(args.old, lambda t: t in names)
    new = Build(args.new, NEW_HASH.match)
    pairs = match(old, new)

    out = collections.defaultdict(set)
    for o, n in pairs.items():
        out[n].add(o)
        out[n].update(names.get(o, ()))

    print(
        f"old classes {len(old.order)}, new classes {len(new.order)}, matched {len(pairs)}, "
        f"readable names {len({x for o in pairs for x in names.get(o, ())})}",
        file=sys.stderr,
    )
    if args.check:
        ref = json.load(open(args.check))
        want = {k: {v} for k, v in ref.get("map", {}).items()}
        for k, v in ref.get("multi", {}).items():
            want[k] = set(v)
        both = [o for o in pairs if o in want]
        agree = sum(pairs[o] in want[o] for o in both)
        only_ref = [o for o in want if o not in pairs and o in old.pos]
        print(
            f"check: both mapped {len(both)}, agree {agree} ({agree / max(len(both), 1):.1%}), "
            f"only in reference {len(only_ref)}",
            file=sys.stderr,
        )

    print("# Steam class map for Stellar: new hash, then the readable names and old hash it stands for.")
    print("# Generated by tools/steam-classes/build.py from Steam's public UI builds; edit that, not this.")
    if args.label:
        print("# " + args.label)
    for n in sorted(out):
        print(n + "\t" + " ".join(sorted(out[n])))


if __name__ == "__main__":
    main()
