"""The formula of each attack of the characters, for build_damage.py.

The game's data gives it in reverse Polish notation, with parameters. A parameter has a start
value, changed by talents (`%3` is the third number of the talent) and, during a fight, by the
game itself: then only the list of the values it can take is known.
"""

import itertools
import re

import build_buffs as buffs

FOLDERS = ("AvatarAbilities/", "TeamAbilities/", "GadgetAbilities/")
# Those of weapons and artifacts.
WORN = "EquipAbilities/"
# Of the one who attacks. The names are those of crates/fight-engine/src/formula/expression.rs.
STATS = {
    "CUR_ATTACK": "@atk",
    "BASE_ATTACK": "@base_atk",
    "MAX_HP": "@hp",
    "CUR_DEFENSE": "@def",
    "ELEMENT_MASTERY": "@em",
    "CHARGE_EFFICIENCY": "@recharge",
    "HEAL_ADD": "@heal",
}
# Without what other stats gave to it (`extra()`): no loop between two effects.
STATS |= {
    f"NONEXTRA_{name}": STATS[known].replace("@", "@own_")
    for name, known in {
        "ATTACK": "CUR_ATTACK",
        "MAX_HP": "MAX_HP",
        "DEFENSE": "CUR_DEFENSE",
        "ELEMENT_MASTERY": "ELEMENT_MASTERY",
        "CHARGE_EFFICIENCY": "CHARGE_EFFICIENCY",
    }.items()
}
OPERATIONS = {"ADD": "+", "SUB": "-", "MUL": "*", "DIV": "/", "MAX": "max", "MIN": "min"}
DO = {
    "+": lambda a, b: a + b,
    "-": lambda a, b: a - b,
    "*": lambda a, b: a * b,
    "/": lambda a, b: a / b,
    "max": max,
    "min": min,
}
# Lunar and Stellar damage, dealt without another element. The block has its own formula.
DIRECT = "MIELAPGOMPE"
DIRECT_FORMULA = "JMHEIPMAIEF"
# The same in an effect, and the names that an attack has of its own.
DIRECT_SHARE = "GGLPGGKMLFL"
OWN_TAGS = "JELLLGLCFJF"
# What an attack deals more for each projectile that hits the same enemy.
VOLLEY = "KJOAKNHIJNA"
# What an effect adds to the reaction bonus of Lunar and Stellar hits.
RAISED = "FINABGKECAO"
REACTIONS = {
    "MoonOvergrowDamage": "lunar_bloom",
    "MoonShockDamage": "lunar_charged",
    "MoonCrystallizeWaterDamage": "lunar_crystallize",
    "StarSuperconductorIceDamage": "stellar_conduct",
    "StarSuperconductorElectricDamage": "stellar_conduct",
    "StarSwirlIceDamage": "stellar_swirl",
    "StarSwirlWindDamage": "stellar_swirl",
}
# What a passive adds to the base of the team's Lunar and Stellar damage: the reaction, the amount
# for each point of a stat, and its limit.
BASE = "SetNewElementReactionBaseDamageRatioParam"
BASE_REACTION, BASE_SHARE, BASE_MOST = "POGEGODGCIH", "GEICMLMGPHB", "FFPKNOHHKAL"
BASE_STATS = {"": "@atk", "MaxHp": "@hp", "Defense": "@def", "Mastery": "@em"}
TALENT_INDEX = {1: "auto", 2: "skill", 9: "burst"}
SET_LOCAL = {"SetOverrideMapValue", "SetRandomOverrideMapValue"}
SET_GLOBAL = {"SetGlobalValue", "SetGlobalValueV2"}
# The value is then not one of a list.
COUNTED = {"AddGlobalValue", "AddGlobalValueV2", "SetTargetNumToGlobalValue", "MultiplyGlobalValue"}


def name_hash(name):
    """Same as `hash` in crates/fight-engine/src/file.rs."""
    found = 0
    for byte in name.encode():
        found = (found * 131 + byte) & 0xFFFFFFFF
    return found


def dicts(value):
    if isinstance(value, dict):
        yield value
        for v in value.values():
            yield from dicts(v)
    elif isinstance(value, list):
        for v in value:
            yield from dicts(v)


def tokens(value):
    """`None` for nothing."""
    if value in (None, "", 0, [], [0], [0.0]):
        return None
    return [token(t) for t in (value if isinstance(value, list) else [value])]


def token(t):
    if isinstance(t, str):
        if t in OPERATIONS:
            return OPERATIONS[t]
        if t.startswith("FIGHT_PROP_"):
            return STATS.get(t.removeprefix("FIGHT_PROP_"), t)
    return t


def names(formula):
    for t in formula or []:
        if isinstance(t, str) and t[0] not in "@%" and t not in OPERATIONS.values():
            yield t


def work_out(formula, named):
    stack = []
    for t in formula:
        if t in OPERATIONS.values():
            second, first = stack.pop(), stack.pop()
            stack.append(DO[t](first, second))
        else:
            stack.append(named(t) if isinstance(t, str) else t)
    return stack.pop()


# Whether a stat still has the value that the ability keeps.
SAME = ("ByTargetGlobalValue", "ByTargetOverrideMapValue")


def lasting(ability, tested=("ByAvatarWeaponType",)):
    """What an ability gives its owner at once and for good, and to the holders of which weapons.
    `tested`: the conditions that it can have."""
    yield {"modifierMixins": ability.get("abilityMixins")}, None
    modifiers, seen = ability.get("modifiers") or {}, set()
    removed = {
        d.get("modifierName") for d in dicts(ability) if str(d.get("$type")).startswith("Remove")
    }
    left = [(action, []) for action in ability.get("onAdded") or []]
    while left:
        action, needed = left.pop(0)
        name = action.get("modifierName")
        modifier = modifiers.get(name) or {}
        tests = action.get("predicates") or []
        holders = needed + [w for test in tests for w in test.get("weaponTypes") or []]
        if (
            action.get("$type") in ("AttachModifier", "ApplyModifier")
            and all(test["$type"] in tested for test in tests)
            and action.get("target", "Self") in ("", "Self")
            and not modifier.get("duration")
            and name not in seen
        ):
            seen.add(name)
            yield modifier, holders
            # One can bring another, which stays if nothing takes it away.
            left += [
                (more, holders)
                for more in modifier.get("onAdded") or []
                if more.get("modifierName") not in removed
            ]


def followed(ability):
    """What an ability gives its owner again each time that a stat changes."""
    found = []

    def search(actions, usual=True):
        for action in actions or []:
            kind, tests = str(action.get("$type")), [*(action.get("predicates") or [])]
            tests += action.get("targetPredicates") or []
            same = [t.get("logic") == "Equal" for t in tests]
            changed = [t["$type"] == "ByNot" and is_same(t) for t in tests]
            usual_here = usual and action.get("target", "Self") in ("", "Self", "Caster")
            if kind in ("AttachModifier", "ApplyModifier") and usual_here and not tests:
                found.append(action.get("modifierName"))
            search(action.get("successActions"), usual_here and all(changed))
            search(action.get("failActions"), usual_here and bool(same) and all(same))

    def is_same(test):
        inner = test.get("predicates") or []
        return len(inner) == 1 and inner[0]["$type"] in SAME and not inner[0].get("compareType")

    modifiers = ability.get("modifiers") or {}
    for modifier, _ in lasting(ability):
        search(modifier.get("onThinkInterval"))
    for name in dict.fromkeys(found):
        modifier = modifiers.get(name) or {}
        if not modifier.get("duration"):
            yield modifier


def capped(mixin, fixed):
    """Whether the only conditions of a bonus are those of a limit, written as two bonuses with
    opposite tests, and that limit. `None` for the one that stands for the limit."""
    value, most = tokens(next((mixin[n] for n in buffs.BONUSES if mixin.get(n)), None)), None
    for test in mixin.get("predicates") or []:
        if test["$type"] in ("ByEntityTypes", "ByAttackType"):
            continue
        if test["$type"] != "ByTargetGlobalValue" or test.get("target") != "Self":
            return False, None
        limit, how = fixed.get(test.get("key")), test.get("compareType")
        if how == "LessAndEqual" and [limit] == value:
            return None, None
        if tokens(test.get("value")) != value or limit is None:
            return False, None
        if how == "MoreThan":
            most = limit
        elif how != "LessAndEqual" or limit:
            return False, None
    return True, most


def depends_on_enemy(mixin):
    """Whether the only conditions of a bonus are on the enemy that is hit, or on a shield: nothing
    tells them."""
    tests = [t for t in mixin.get("predicates") or [] if t["$type"] not in ("ByEntityTypes", "ByAttackType")]
    return bool(tests) and all(
        t["$type"] in ("ByHasShield", "ByHitBoxType") or t["$type"] in ON_ENEMY and not t.get("target")
        for t in tests
    )


def plain_changes(modifier, fixed, worn=False):
    """What an effect changes without a condition, in the shape of a file's buff. `fixed`: what
    the ability sets at its start. For gear (`worn`), also the damage that depends on the enemy."""
    found = []
    for prop, value in (modifier.get("properties") or {}).items():
        if (stat := buffs.stat(prop)) and not stat.endswith(("speed", "resist")) and value:
            found.append({"stat": stat, "value": value})
    for mixin in modifier.get("modifierMixins") or []:
        if mixin.get("$type") != "ModifyDamageMixin":
            continue
        plain, most = capped(mixin, fixed)
        maybe = worn and plain is False and depends_on_enemy(mixin)
        if not plain and not maybe:
            continue
        most = {"most": most} if most else {}
        tags = mixin.get("attackTags") or []
        limit = {
            "attacks": buffs.attacks(tags),
            "reactions": sorted({REACTIONS[tag] for tag in tags if tag in REACTIONS}),
        }
        if mixin.get("animEventNames") or tags and not any(limit.values()):
            continue
        tests = mixin.get("predicates") or []
        reach = {t.get("attackType") for t in tests if t["$type"] == "ByAttackType"}
        limit["reach"] = next(iter(reach), "").lower()
        for name, stat in buffs.BONUSES.items():
            if (value := mixin.get(name)) and (not maybe or stat == "damage"):
                limits = {k: v for k, v in (limit | {"maybe": maybe}).items() if v}
                found.append({"stat": stat, "value": value, **limits, **most})
    return [change for i, change in enumerate(found) if change not in found[:i]]


# What an effect of a character raises in some of their own hits (`own()`).
RAISES = {
    "damagePercentageRatio": "damage",
    "bonusCriticalHurt": "crit_damage",
    "defenseIgnoreRatio": "ignored_def",
}
# Tests of the one that is hit, without a `target`.
ON_ENEMY = {"ByAny", "ByHasElement", "ByHasAbilityState", "ByHasFeatureTag", "ByTargetHPRatio", "ByTargetGlobalValue"}
COMPARED = {"MoreThan": ">", "LessAndEqual": "<=", "LessThan": "<", "MoreThanAndEqual": ">="}


# What his first passive makes of the attacks of his skill.
VARKA_RAISE = "_ABILITY_Avatar_Varka_ArtDamageUp_GV"


class Formulas:
    def __init__(self, game):
        root = game.root / buffs.ABILITIES
        self.abilities, self.files = self.read([root / folder for folder in FOLDERS])
        self.worn, _ = self.read([root / WORN])
        self.open = {}
        for config in buffs.configs(game.root / buffs.TALENTS):
            for name, actions in config.items() if isinstance(config, dict) else ():
                if isinstance(actions, list):
                    self.open.setdefault(name, actions)
        made = {}
        for config in buffs.configs(game.root / buffs.GADGETS):
            if isinstance(config, dict):
                made.update(config)
        self.gadgets = {
            row["id"]: [
                a["abilityName"]
                for a in (made.get(row.get("jsonName")) or {}).get("abilities") or []
                if a.get("abilityName") in self.abilities
            ]
            for row in game.read(buffs.GADGET_IDS)
        }
        # An object can deal damage without an ability for it.
        for gadget in made.values():
            named = gadget.get("abilities") or [] if isinstance(gadget, dict) else []
            for name in (a["abilityName"] for a in named if a.get("abilityName") in self.abilities):
                if own := [d for d in dicts(gadget) if d.get("$type") == "ConfigGadgetDamageByAttackValue"]:
                    self.abilities[name] = self.abilities[name] | {"own": own}
        self.add_events(made.values())
        self.avatars = game.root / buffs.AVATARS
        self.add_missing()
        self.read_modifiers()
        self.read_setters()
        self.changes = {}
        self.unlocks = {}
        self.added_by = {}
        self.guarded = {}
        self.changed = None
        self.tagged = None

    def add_events(self, gadgets):
        """The animation of an object can make an attack too, whose damage another ability of its
        owner sets: Qiqi's Herald of Frost. Arrows are left to `animated`."""
        handlers = {
            (self.files[name], event): (name, mixin)
            for name, ability in self.abilities.items()
            for mixin in dicts(ability)
            if mixin.get("$type") == "ModifyDamageMixin" and mixin.get("damagePercentage")
            for event in mixin.get("animEventNames") or []
        }
        for gadget in (g for g in gadgets if isinstance(g, dict)):
            events = (gadget.get("combat") or {}).get("animEvents") or {}
            named = [a["abilityName"] for a in gadget.get("abilities") or [] if a.get("abilityName") in self.abilities]
            for name, (event, attack) in itertools.product(named, events.items()):
                info = attack.get("attackInfo")
                by = handlers.get((self.files[name], event))
                if not (info and by) or info.get("attackTag", "").startswith(("NormalAttack", "ExtraAttack")):
                    continue
                share = {"damagePercentage": by[1]["damagePercentage"]}
                own = info | {"attackProperty": info["attackProperty"] | share, "set_by": by[0]}
                ability = self.abilities[name]
                self.abilities[name] = ability | {"own": [*ability.get("own", []), own]}

    @staticmethod
    def read(folders):
        """The abilities by name, and the file of each."""
        found, files = {}, {}
        for path in (path for folder in folders for path in sorted(folder.rglob("*.json"))):
            rows = buffs.json.loads(path.read_text("utf-8"))
            for entry in rows if isinstance(rows, list) else []:
                for ability in entry.values():
                    name = isinstance(ability, dict) and ability.get("abilityName")
                    if name and name not in found:
                        found[name], files[name] = ability, path.name
        return found, files

    def add_missing(self):
        """Some normal attacks are in no file: only the talent that sets their multipliers names
        them (`Attack_02_02_Normal`)."""
        for action in (action for actions in self.open.values() for action in actions):
            name, param = action.get("abilityName") or "", action.get("paramSpecial") or ""
            if not name.endswith("_AniEvent_Attack") or self.files.get(name, name) != name:
                continue
            ability = self.abilities.setdefault(name, {"abilityName": name, "abilityMixins": []})
            self.files[name] = name
            if step := re.search(r"Attack_?(\d\d(_\d\d)?)", param):
                event = f"ATK{step[1]}"
            elif param == "ExtraAttack":
                event = param
            else:
                continue
            mixin = {"$type": "ModifyDamageMixin", "animEventNames": [event]}
            share = [param, VARKA_RAISE, "MUL"] if param.endswith("_Art") else param
            ability["abilityMixins"].append(mixin | {"damagePercentage": share})

    def read_modifiers(self):
        """The abilities that name each effect."""
        self.named = {}
        for name, ability in self.abilities.items():
            for d in dicts(ability):
                if isinstance(modifier := d.get("modifierName"), str):
                    self.named.setdefault(modifier, set()).add(name)

    def need(self, name, test):
        """The talent that a test is for: `c6`, or `!c6` if it is for those without it."""
        if test.get("$type") == "ByUnlockTalentParam":
            param = test.get("talentParam")
            ways = self.unlocks.get(param, {})
            own = ways.get(name) or {s for sources in ways.values() for s in sources}
            return next(iter(own)) if len(own) == 1 else None
        inner = test.get("predicates") or []
        if test.get("$type") == "ByNot" and len(inner) == 1 and (known := self.need(name, inner[0])):
            return known[1:] if known[0] == "!" else f"!{known}"
        return None

    def needs(self, name):
        """The talents that each part of an ability needs, by its `id`."""
        ability = self.abilities[name]
        found, modifiers = {}, ability.get("modifiers") or {}
        started = {}

        def walk(node, above):
            if isinstance(node, list):
                for v in node:
                    walk(v, above)
            if not isinstance(node, dict):
                return
            tests = [*(node.get("predicates") or []), *(node.get("targetPredicates") or [])]
            own = {need for test in tests if (need := self.need(name, test))}
            # Without one of several, it is not known which.
            other = {f"!{need}".removeprefix("!!") for need in own} if len(tests) == 1 else set()
            found[id(node)] = above | own
            if isinstance(modifier := node.get("modifierName"), str):
                started.setdefault(modifier, []).append(above | own)
            for key, v in node.items():
                walk(v, above | (other if key == "failActions" else own))

        inherited = {}
        # An effect can start another one.
        for _ in range(3):
            started.clear()
            walk({k: v for k, v in ability.items() if k != "modifiers"}, set())
            for modifier, v in modifiers.items():
                walk(v, inherited.get(modifier, set()))
            inherited = {
                modifier: set.intersection(*ways)
                for modifier, ways in started.items()
                if self.named[modifier] == {name}
            }
        return found

    def read_setters(self):
        """Who sets what: `local` by ability and name, `shared` by name."""
        self.local, self.shared = {}, {}
        for name, ability in self.abilities.items():
            for d in dicts(ability):
                kind = d.get("$type")
                if kind in SET_LOCAL:
                    there = (d.get("abilityName") or name, d.get("overrideMapKey"))
                    self.local.setdefault(there, []).append((name, kind, d))
                elif kind == "SetGlobalValueToOverrideMap":
                    there = (d.get("abilityName") or name, d.get("overrideMapKey"))
                    self.local.setdefault(there, []).append((name, kind, d))
                elif kind in SET_GLOBAL or kind in COUNTED:
                    self.shared.setdefault(d.get("key"), []).append((name, kind, d))
                elif kind == "GetFightProperty":
                    self.shared.setdefault(d.get("globalValueKey"), []).append((name, kind, d))
                elif kind == "CopyGlobalValue" and d.get("srcKey") != d.get("dstKey"):
                    self.shared.setdefault(d.get("dstKey"), []).append((name, kind, d))

    def needed(self, name, part):
        """What `needs` says of a part of an ability."""
        if name not in self.guarded:
            self.guarded[name] = self.needs(name)
        return sorted(self.guarded[name].get(id(part), ()))

    @staticmethod
    def limit(action):
        """`min` or `max` for a value that is only set when it is already past it."""
        tests = action.get("predicates") or [{}]
        key = action.get("overrideMapKey") or action.get("key")
        test = tests[0]
        same = key == test.get("targetKey", test.get("key")) and action.get("value") == test.get(
            "targetValue", test.get("value")
        )
        if len(tests) != 1 or not same or key is None:
            return None
        logic = test.get("logic") or test.get("compareType")
        return {"GreaterOrEqual": "min", "LesserOrEqual": "max"}.get(logic)

    def values(self, ability, param, seen=()):
        """`[(ability, formula, needs)]`, in the game's order. With a fourth: it grows by that much,
        up to the formula. `None` in it: a value of any kind."""
        if (ability, param) in seen:
            return []
        seen = (*seen, (ability, param))
        found = []
        for name, kind, d in self.local.get((ability, param), self.shared.get(param, [])):
            needs = self.needed(name, d)
            if kind == "GetFightProperty":
                found.append((name, [token(d.get("fightProp", ""))], needs))
            elif kind in ("SetGlobalValueToOverrideMap", "CopyGlobalValue"):
                source = d.get("globalValueKey" if kind != "CopyGlobalValue" else "srcKey")
                more = self.values(None, source, seen)
                found += [v and (*v[:2], sorted({*v[2], *needs}), *v[3:]) for v in more]
            elif found and (limit := self.limit(d)):
                bound = tokens(d.get("value")) or [0]
                found = [v and len(v) == 3 and (v[0], [*v[1], *bound, limit], v[2]) or v for v in found]
            elif kind in SET_LOCAL - {"SetRandomOverrideMapValue"} | SET_GLOBAL:
                found.append((name, tokens(d.get("value")) or [0], needs))
            elif d.get("useLimitRange") and (most := tokens(d.get("maxValue"))):
                each = [1] if kind == "SetTargetNumToGlobalValue" else tokens(d.get("value"))
                # Taken away again, or `None` for the ratio of another kind.
                if each and not (isinstance(each[0], (int, float)) and each[0] < 0):
                    found.append((name, most, needs, each))
            else:
                found.append(None)
        return [v for i, v in enumerate(found) if v not in found[:i]]

    def kept_up(self, ability, param):
        """The formula of a parameter that the game only sets to follow a stat. `KeyError` if it
        does anything else with it."""
        found, limits = [], []
        setters = self.local.get((ability, param)) or self.shared.get(param, [])
        for _, kind, d in setters:
            if kind == "SetGlobalValueToOverrideMap":
                formula = [d.get("globalValueKey")]
            elif kind in SET_LOCAL - {"SetRandomOverrideMapValue"} | SET_GLOBAL:
                formula = tokens(d.get("value")) or [0]
            else:
                raise KeyError(param)
            tests = d.get("predicates") or []
            if tests:
                if (formula, tests) not in limits:
                    limits.append((formula, tests))
                continue
            if d.get("useLimitRange"):
                most = tokens(d.get("maxValue")) or [0]
                formula = [*formula, *(tokens(d.get("minValue")) or [0]), "max", *most, "min"]
            if formula != [0] and formula not in found:
                found.append(formula)
        if len(found) != 1:
            raise KeyError(param)
        [formula] = found
        for limit, tests in limits:
            [test, *more] = tests
            how = test.get("compareType") or test.get("logic")
            with_what = test.get("key") or test.get("targetKey")
            value = tokens(test.get("value", test.get("targetValue"))) or [0]
            if more:
                raise KeyError(param)
            # Set to its limit once the formula is above it.
            if how == "LessAndEqual" and value == formula:
                formula = [*formula, *limit, "min"]
            elif with_what == param and value == limit and how in ("LessAndEqual", None):
                formula = [*formula, *limit, "min" if how is None else "max"]
            # A stat is never below 0.
            elif how != "Lesser" or value != [0]:
                raise KeyError(param)
        return formula

    def learn(self, character, source, config):
        """What one talent changes, and the talent that it raises."""
        raised = None
        for action in self.open.get(config or "", []):
            if action.get("$type") == "AddTalentExtraLevel":
                raised = TALENT_INDEX.get(action.get("talentIndex"), raised)
            if action.get("$type") == "AddAbility":
                self.added_by.setdefault(action.get("abilityName"), set()).add(source)
            if action.get("$type") == "UnlockTalentParam":
                ways = self.unlocks.setdefault(action.get("talentParam"), {})
                ways.setdefault(action.get("abilityName"), set()).add(source)
            name, param = action.get("abilityName"), action.get("paramSpecial")
            if action.get("$type") != "ModifyAbility" or not param or name not in self.abilities:
                continue
            change = [character, source]
            change += [tokens(action.get(k)) for k in ("paramRatio", "paramDelta")]
            self.changes.setdefault((name, param), []).append(change)
        return raised

    def handed_down(self, name, param):
        """What the talents change of a parameter in another ability of the same file, which starts
        this one. Only if a single one has it."""
        found = [
            changes
            for (other, known), changes in self.changes.items()
            if known == param and self.files[other] == self.files[name]
        ]
        return found[0] if len(found) == 1 else None

    def is_fixed(self, name, param):
        """Whether nothing changes it."""
        if self.changed is None:
            actions = (action for actions in self.open.values() for action in actions)
            named = {(a.get("abilityName"), a.get("paramSpecial")) for a in actions}
            named.update(self.local)
            self.changed = {(self.files.get(ability), known) for ability, known in named}
        return (self.files[name], param) not in self.changed and param not in self.shared

    def is_zero(self, name, param):
        """The same, and it starts at 0."""
        start = (self.abilities[name].get("abilitySpecials") or {}).get(param)
        return start == 0 and self.is_fixed(name, param)

    def hits(self, name):
        """The attacks of an ability, and whether some of them are left out."""
        found, left = [], False
        steps = self.steps(self.abilities[name])
        for d in dicts(self.abilities[name]):
            p = d.get("attackProperty")
            if not isinstance(p, dict):
                continue
            tag = d.get("attackTag", "")
            set_by = self.set_by_tag(self.files[name], tag)
            # Its own number is then only a placeholder.
            own = list(names(tokens(p.get("damagePercentage"))))
            placed = set_by and len(own) <= 1 and all(self.is_fixed(name, param) for param in own)
            hit = self.hit(tag, p | {"damagePercentage": 1} if placed else p)
            if hit is None:
                continue
            if placed:
                hit |= {"ability": name_hash(set_by[0][0]), "formula": set_by[0][1]}
            if d.get("set_by"):
                hit["ability"] = name_hash(d["set_by"])
            if step := steps.get(id(d)):
                hit["step"] = step
            if needs := self.needed(name, d):
                hit["needs"] = needs
            hit |= self.handled(name, d.get(OWN_TAGS) or []) | self.marks(d)
            if p.get("ignoreAttackerProperty") or p.get("trueDamage") or not hit["formula"]:
                left = True
            elif hit not in found:
                found.append(hit)
        # The plunge of a burst's stance counts as the burst.
        if any(hit.get("kind") == "plunge" for hit in found):
            for hit in found:
                if hit.get("kind") in ("skill", "burst"):
                    hit["move"] = "plunge"
        return found, left

    def set_by_tag(self, file, tag):
        """The effects of a character's file that set the damage of the attacks with this tag, and
        their formula."""
        found = []
        for other, mixin in self.tags().get((file, tag), []) if self.kind(tag) else []:
            if mixin.get("damagePercentage") and not mixin.get("predicates"):
                found.append((other, self.damage(mixin)))
        return found

    @staticmethod
    def marks(attack):
        """What the limits of an effect look at (`limits()`)."""
        p = attack.get("attackProperty") or {}
        marks = {"tags": [t for t in (attack.get("attackTag"), *(attack.get(OWN_TAGS) or [])) if t]}
        if not p.get("elementDurability"):
            marks["weak"] = True
        if p.get("strikeType") == "Blunt":
            marks["blunt"] = True
        if volley := attack.get(VOLLEY):
            marks["volley"] = volley
        return marks

    def limits(self):
        """Which attacks the bonuses of each effect are for, when a file's `attacks` does not say
        it all: for each stat, one of these."""
        found = {}
        for name, ability in (self.worn | self.abilities).items():
            stats, finer = {}, set()
            for mixin in dicts(ability):
                if mixin.get("$type") not in ("ModifyDamageMixin", "ModifyDamageCountMixin"):
                    continue
                tags, events = mixin.get("attackTags") or [], mixin.get("animEventNames") or []
                # Otherwise it is what the attack itself deals.
                if events and (tags or mixin.get("damagePercentage")):
                    continue
                limit = {"attacks": buffs.attacks(tags), "tags": tags, "events": events}
                for test in mixin.get("predicates") or []:
                    if test["$type"] == "ByAttackType":
                        limit["reach"] = test.get("attackType", "Default").lower()
                    elif test["$type"] == "ByHitStrikeType" and test.get("strikeType") == "Blunt":
                        limit["blunt"] = True
                    elif (
                        test["$type"] == "ByHitElementDurability"
                        and test.get("compareType") == "MoreThan"
                    ):
                        limit["strong"] = True
                    elif test["$type"] == "ByAttackTags" and test["attackTags"] != tags:
                        limit["with"] = test["attackTags"]
                    elif test["$type"] == "ByNot":
                        for other in test["predicates"]:
                            if other["$type"] == "ByAttackTags":
                                limit["without"] = other["attackTags"]
                steps = {tag for tag in tags if re.fullmatch(r"NormalAttack_0\d", tag)}
                some = 0 < len(steps) < 5 or any(not buffs.attack(tag) for tag in tags)
                # Its tags can only leave attacks out.
                limit["plain"] = not (some or events or len(limit) > 3)
                limit["counted"] = mixin["$type"] == "ModifyDamageCountMixin"
                for field, stat in buffs.BONUSES.items():
                    limit = {k: v for k, v in limit.items() if k != "live"}
                    if stat in ("damage", "flat_damage"):
                        limit["live"] = self.live(name, tokens(mixin.get(field)))
                    if mixin.get(field) and limit not in stats.setdefault(stat, []):
                        stats[stat].append(limit)
                        if tags or not limit["plain"]:
                            finer.add(stat)
            if finer:
                found[name_hash(name)] = {
                    stat: [{k: v for k, v in limit.items() if v} for limit in stats[stat]]
                    for stat in sorted(finer)
                }
        return found

    def live(self, name, formula):
        """An amount that goes by a stat of who gives it, with the numbers of their talents."""
        if not any(isinstance(t, str) and t[0] == "@" for t in formula or []):
            return None
        starts, found = self.abilities.get(name, {}).get("abilitySpecials") or {}, []
        for t in formula:
            if not list(names([t])):
                found.append(t)
                continue
            changes = self.changes.get((name, t))
            if starts.get(t) or not changes:
                return None
            for index, (_, source, ratio, delta) in enumerate(changes):
                if ratio or not delta or len(delta) > 1 or not str(delta[0]).startswith("%"):
                    return None
                found += [source + delta[0]] + ["+"] * (index > 0)
        return found

    def tags(self):
        """The effects on the damage of a tag, by file and tag."""
        if self.tagged is None:
            self.tagged = {}
            for other, ability in self.abilities.items():
                for mixin in dicts(ability):
                    if mixin.get("$type") == "ModifyDamageMixin":
                        for tag in mixin.get("attackTags") or []:
                            self.tagged.setdefault((self.files[other], tag), []).append((other, mixin))
        return self.tagged

    def handled(self, name, tags):
        """The formula of an attack that another ability of the character has, by its own name, and
        the flat damage that effects add to it."""
        found, added, raised = {}, {}, []
        for tag in tags:
            for other, mixin in self.tags().get((self.files[name], tag), []):
                if more := tokens(mixin.get(RAISED)):
                    raised.append([name_hash(other), more])
                direct = tokens(mixin.get(DIRECT_SHARE))
                if not (formula := self.damage(mixin, direct)):
                    continue
                if direct or mixin.get("damagePercentage"):
                    found = {"ability": name_hash(other), "formula": formula}
                elif formula not in (ways := added.setdefault(name_hash(other), [])):
                    ways.append(formula)
        more = {"added": list(map(list, added.items())), "raised": raised}
        return found | {k: v for k, v in more.items() if v}

    def steps(self, ability):
        """Stellar and Lunar hits have a tag without the step of the normal attack they stand for,
        unlike the usual hit beside them."""
        found = {}
        for modifier in (ability.get("modifiers") or {}).values():
            made = [d for d in dicts(modifier) if isinstance(d.get("attackProperty"), dict)]
            steps = {self.kind(d.get("attackTag", "")).get("step") for d in made} - {None}
            if len(steps) == 1:
                step = steps.pop()
                found |= {id(d): step for d in made if d["attackProperty"].get(DIRECT)}
        return found

    def resolver(self, actions):
        """Gives a formula of what these actions add, with numbers and stats only. `KeyError` if the
        game sets a part of it."""
        changes = {}
        for action in actions:
            if action.get("$type") == "ModifyAbility" and action.get("paramSpecial"):
                by = [tokens(action.get(k)) for k in ("paramRatio", "paramDelta")]
                changes[action.get("abilityName"), action["paramSpecial"]] = by

        known = self.worn | self.abilities

        def resolved(name, formula, numbers, seen=()):
            specials = known[name].get("abilitySpecials") or {}

            def numbered(token):
                return numbers[int(token.removeprefix("%")) - 1]

            def param(token):
                if token[0] == "@":
                    return [token]
                start = specials.get(token) or 0
                if (name, token) in changes:
                    ratio, delta = (f and work_out(f, numbered) for f in changes[name, token])
                    return [start * (1 + (ratio or 0)) + (delta or 0)]
                if start:
                    return [start]
                if token in seen:
                    raise KeyError(token)
                found = self.kept_up(name, token)
                return resolved(name, found, numbers, (*seen, token))

            found = []
            for t in tokens(formula):
                found += param(t) if isinstance(t, str) and t not in DO else [t]
            return found

        return resolved

    def struck(self, config, rows):
        """The attacks that a weapon makes by itself, for each of its refinements."""
        actions = self.open.get(config or "", [])
        resolved = self.resolver(actions)
        found = []
        for name in (a["abilityName"] for a in actions if a.get("$type") == "AddAbility"):
            for d in dicts(self.worn.get(name) or {}):
                p = d.get("attackProperty")
                hit = isinstance(p, dict) and self.hit(d.get("attackTag", ""), p)
                if not hit or p.get("ignoreAttackerProperty") or p.get("trueDamage"):
                    continue
                hit |= self.marks(d) | {"ability": name_hash(name)}
                try:
                    levels = [
                        hit | {k: resolved(name, hit[k], n) for k in ("formula", "crit_damage") if k in hit}
                        for n in rows
                    ]
                except KeyError:
                    continue
                if levels not in found:
                    found.append(levels)
        return found

    def always(self, config, rows):
        """What a weapon, a set or a passive talent gives for good, by the numbers of each of its
        levels. Without an amount for what the game sets during the fight, and with a `formula`
        for what goes by a stat of its owner."""
        actions = self.open.get(config or "", [])
        known = self.worn | self.abilities
        resolved = self.resolver(actions)

        def value(name, formula, numbers):
            try:
                found = resolved(name, formula, numbers)
            except KeyError:
                return {"value": None}
            if any(isinstance(t, str) and t[0] == "@" for t in found):
                return {"value": None, "formula": found}
            return {"value": round(work_out(found, None), 6)}

        def once(changes):
            """A reaction has one property for each of its elements, often under one name here."""
            return [c for i, c in enumerate(changes) if c not in changes[:i]]

        def change(name, found, numbers):
            most = found.get("most")
            most = {"most": value(name, most, numbers)["value"]} if most else {}
            return found | value(name, found["value"], numbers) | most

        for name in (a["abilityName"] for a in actions if a.get("$type") == "AddAbility"):
            found = []
            ability = known.get(name) or {}
            fixed = {
                a.get("key"): a.get("value")
                for a in ability.get("onAdded") or []
                if a.get("$type") in SET_GLOBAL
            }
            for modifier, holders in lasting(ability):
                holders = {"holders": holders} if holders else {}
                found.append([c | holders for c in plain_changes(modifier, fixed, name in self.worn)])
            again = [c for modifier in followed(ability) for c in plain_changes(modifier, fixed)]
            # Those that do not go by a stat alone are in the file.
            levels = [
                [c for group in found for c in once([change(name, c, numbers) for c in group])]
                + [v for c in again if "formula" in (v := change(name, c, numbers))]
                for numbers in rows
            ]
            # Some are there without an amount of their own.
            levels = [[c for c in changes if c["value"] != 0] for changes in levels]
            if any(levels):
                return {"ability": name_hash(name), "levels": levels}
        return None

    def at_once(self):
        """The effects that lower a resistance before the hit that brings them, which has it too.
        Not those that a reaction can bring as well: it comes after the hit."""
        found = set()
        for name, ability in self.abilities.items():
            lowered = {
                modifier
                for modifier, v in (ability.get("modifiers") or {}).items()
                if any("SubHurt" in prop for prop in v.get("properties") or {})
            }
            hitting = [d["onHittingOther"] for d in dicts(ability) if d.get("onHittingOther")]
            def given(part):
                actions = (d for d in dicts(part) if str(d.get("$type")).startswith(("Attach", "Apply")))
                return [m for d in actions if (m := d.get("modifierName")) in lowered]

            if given(hitting) and len(given(hitting)) == len(given(ability)):
                found.add(name_hash(name))
        return sorted(found)

    def own(self, character, config, known):
        """What the effects of a character raise in some of their own attacks only. `known`: the
        effects and stats that `always` has, or that a file has an event for."""
        files = {self.files[n] for (n, _), c in self.changes.items() if c[0][0] == character}
        found = []
        for name in (n for n, file in self.files.items() if file in files):
            ability = self.abilities[name]
            # `needs` says which constellation.
            always = lasting(ability, ("ByAvatarWeaponType", "ByUnlockTalentParam"))
            lasts = {id(m) for modifier, _ in always for m in modifier.get("modifierMixins") or []}
            source = self.added_by.get(name, ())
            # Not the leftovers that nothing starts.
            of_object = not source and name not in self.started(config)
            if of_object and not self.hits(name)[0]:
                continue
            for mixins in (d.get("modifierMixins") or d.get("abilityMixins") or [] for d in dicts(ability)):
                rows = []
                for mixin in mixins:
                    needs = {*self.needed(name, mixin), *(source if len(source) == 1 else ())}
                    raised = {"ability": name_hash(name), "needs": sorted(needs), "alone": of_object}
                    rows += self.raises(raised, mixin, id(mixin) in lasts, known)
                # Those of one effect come together.
                merged = []
                for formula, row in rows:
                    same = next((m for m in merged if m[1] == row), None)
                    if same:
                        same[0] += [*formula, "+"]
                    else:
                        merged.append([formula, row])
                found += [row | {"formula": formula} for formula, row in merged]
        # An object can have the same as its owner.
        told = [(row["stat"], row.get("tags"), row["formula"]) for row in found if row.get("told")]
        return [
            row
            for i, row in enumerate(found)
            if row not in found[:i]
            and (row.get("told") or (row["stat"], row.get("tags"), row["formula"]) not in told)
        ]

    def started(self, config):
        """The abilities that a character has from the start."""
        path = self.avatars / f"ConfigAvatar_{config}.json"
        own = buffs.json.loads(path.read_text("utf-8")) if path.exists() else {}
        return {a.get("abilityName") for a in own.get("abilities") or []}

    def raises(self, raised, mixin, lasts, known):
        """`(formula, the rest)` of each stat that a mixin raises."""
        kind = mixin.get("$type")
        if kind not in ("ModifyDamageMixin", "ModifyBeHitDamageMixin") or mixin.get("damagePercentage"):
            return
        always = kind == "ModifyDamageMixin" and lasts
        raised = raised | self.conditions(mixin, always)
        if not any(raised.get(k) for k in ("tags", "events", "reach", "health")):
            return
        for field, stat in RAISES.items():
            told = (raised["ability"], stat) in known
            if (formula := tokens(mixin.get(field))) and (raised["certain"] or not told):
                yield formula, {k: v for k, v in (raised | {"stat": stat, "told": told}).items() if v}

    @staticmethod
    def conditions(mixin, certain):
        """The attacks that a mixin is for, and whether nothing else is asked for (`certain`)."""
        tags, tests = list(mixin.get("attackTags") or []), []
        found = {"events": mixin.get("animEventNames") or []}
        for test in mixin.get("predicates") or []:
            kind, how = test["$type"], COMPARED.get(test.get("compareType"))
            if kind == "ByAttackTags" and not tags:
                tags = test.get("attackTags") or []
            elif kind == "ByAttackType":
                found["reach"] = test.get("attackType", "Default").lower()
            elif kind == "ByTargetHPRatio" and not test.get("target"):
                limit = tokens(test.get("hpRatio")) or [0]
                found["health"] = [test.get("logic") == "GreaterOrEqual", limit]
            elif kind == "ByTargetGlobalValue" and test.get("target") in ("Self", "Caster") and how:
                tests.append([test.get("key"), how, tokens(test.get("value")) or [0]])
            elif kind not in ("ByEntityTypes", "ByUnlockTalentParam") and test.get("key") != "_ANIMAL_ENTITY_TYPE":
                certain = False
        return found | {"tags": tags, "tests": tests, "certain": certain}

    def extra(self):
        """The stats that each effect gives apart from the usual ones, as a share of a stat."""
        found = {}
        for name, ability in (self.worn | self.abilities).items():
            properties = [d["properties"] for d in dicts(ability) if d.get("properties")]
            given = {
                buffs.stat(prop)
                for changed in properties
                for prop in changed
                if prop.endswith("ExtraDelta") and "Hurt" not in prop and "React" not in prop
            }
            if given := sorted(given & {"atk", "hp", "def", "em", "recharge"}):
                found[name_hash(name)] = given
        return found

    def damage_stats(self):
        """The effects whose bonus to any damage is a stat of who has them: attacks that keep the
        stats of when they started keep it too. The others apply as the hit lands."""
        found = set()
        for name, ability in (self.worn | self.abilities).items():
            props = {buffs.stat(p) for d in dicts(ability) for p in d.get("properties") or {}}
            if "damage" in props and not any(d.get("damagePercentageRatio") for d in dicts(ability)):
                found.add(name_hash(name))
        return sorted(found)

    def counted_alone(self):
        """The effects for a number of hits that each holder counts for themselves. For the others,
        the team shares them."""
        found = set()
        for name, ability in (self.worn | self.abilities).items():
            counted = [d for d in dicts(ability) if d.get("maxModifyCount")]
            if counted and not any(d.get("HBPFICEOKNK") for d in counted):
                found.add(name_hash(name))
        return sorted(found)

    def base(self, config, numbers):
        """What a passive talent adds to the base of the team's Lunar and Stellar damage."""
        changed = {}
        for action in self.open.get(config or "", []):
            if action.get("$type") == "ModifyAbility" and action.get("paramSpecial"):
                changed.setdefault(action.get("abilityName"), {})[action["paramSpecial"]] = action

        found = {}
        for name, actions in changed.items():
            ability = self.abilities.get(name) or {}

            def named(t):
                if t[0] == "%":
                    return numbers[int(t[1:]) - 1]
                start = (ability.get("abilitySpecials") or {}).get(t) or 0
                ratio, delta = (tokens(actions.get(t, {}).get(k)) for k in ("paramRatio", "paramDelta"))
                ratio, delta = (f and work_out(f, named) for f in (ratio, delta))
                return start * (1 + (ratio or 0)) + (delta or 0)

            for action in ability.get("onAdded") or []:
                if action.get("$type") != BASE:
                    continue
                share, most = (work_out(tokens(action[k]), named) for k in (BASE_SHARE, BASE_MOST))
                reaction = REACTIONS[f"{action[BASE_REACTION]}Damage"]
                if share:
                    stat = BASE_STATS[action.get("propType", "")]
                    found[reaction] = {"stat": stat, "share": round(share, 9), "most": round(most, 6)}
        return found

    def hit(self, tag, p):
        direct = p.get(DIRECT) or {}
        formula = self.damage(p, tokens(direct.get(DIRECT_FORMULA)))
        if formula is None:
            return None
        hit = self.kind(tag) | {"formula": formula}
        element = p.get("elementType")
        # As in build_buffs.py.
        hit["element"] = buffs.ELEMENTS.get({"Electric": "Elec"}.get(element, element), "physical")
        # Left out for the default type, which some effects are for.
        hit["reach"] = p.get("attackType", "Default").lower()
        if direct:
            hit["direct"] = REACTIONS.get(tag, tag)
        if crit := tokens(p.get("bonusCriticalHurt")):
            hit["crit_damage"] = crit
        return hit | self.bonus(p)

    @staticmethod
    def kind(tag):
        # Linnea's arrows have tags of their own.
        if own := re.match(r"Linnea_(?:Arrow_ATK(\d\d)|ExtraAttack_)", tag):
            tag = f"NormalAttack_{own[1]}" if own[1] else "ExtraAttack"
        kind = buffs.attack(tag)
        hit = {"kind": kind} if kind else {}
        number = tag.rpartition("_")[2]
        if kind == "normal" and number.isdigit():
            hit["step"] = int(number)
        return hit

    @staticmethod
    def bonus(p):
        """What goes with the damage bonuses, in spite of its name: measured on Noelle's charged
        attacks."""
        ratio = p.get("damagePercentage") and tokens(p.get("damagePercentageRatio"))
        return {"bonus": ratio} if ratio else {}

    @staticmethod
    def damage(p, direct=None):
        share, extra = tokens(p.get("damagePercentage")), tokens(p.get("damageExtra"))
        parts = [f for f in (direct, share and [*share, "@atk", "*"], extra) if f]
        if not parts:
            return None
        return [t for part in parts for t in part] + ["+"] * (len(parts) - 1)

    def animated(self, character, config):
        """The attacks that the animation makes: no ability in the packets, or one without any."""
        path = self.avatars / f"ConfigAvatar_{config}.json"
        # Some have a number for a name.
        own = buffs.json.loads(path.read_text("utf-8")) if path.exists() else {}
        events = (own.get("combat") or {}).get("animEvents") or {}
        files = {self.files[n] for (n, _), c in self.changes.items() if c[0][0] == character}
        mixins = [
            (name, mixin)
            for name in (n for n, file in self.files.items() if file in files)
            for mixin in dicts(self.abilities[name])
            if mixin.get("$type") == "ModifyDamageMixin" and mixin.get("animEventNames")
        ]
        # Flat damage that an effect adds to an attack. Several of one ability: one at a time.
        whole = {e for _, m in mixins if m.get("damagePercentage") for e in m["animEventNames"]}
        made, added = [], {}
        for name, mixin in mixins:
            direct = tokens(mixin.get(DIRECT_SHARE))
            if not (formula := self.damage(mixin, direct)):
                continue
            for event in mixin["animEventNames"]:
                if direct or mixin.get("damagePercentage") or event not in whole:
                    made.append((name, event, None, formula, self.bonus(mixin)))
                    continue
                ways = added.setdefault(event, {}).setdefault(name_hash(name), [])
                if formula not in ways:
                    ways.append(formula)
        # By the tag of the attack instead: also those that are not among the events.
        for file in files:
            for tag in [tag for known, tag in self.tags() if known == file]:
                if not (set_by := self.set_by_tag(file, tag)):
                    continue
                tagged = [
                    event
                    for event, own in events.items()
                    if event not in whole and (own.get("attackInfo") or {}).get("attackTag") == tag
                ]
                if tagged or self.kind(tag).get("kind") in ("normal", "charged"):
                    made += [(*set_by[0][:1], event, tag, set_by[0][1], {}) for event in tagged or [""]]
        found = []
        for name, event, tag, formula, bonus in made:
            attack = (events.get(event) or {}).get("attackInfo") or {}
            tag = tag or attack.get("attackTag")
            move = re.search(r"(?:^|_)(ATK(\d\d)|ExtraAttack)", event)
            # The arrows of bows are not among the events: ATK04_02 is the fourth attack.
            if not tag and re.match(r"(\w*Arrow_)?ATK\d\d", event):
                tag = f"NormalAttack_{move[2]}"
            elif not tag and event == "ExtraAttack":
                tag = event
            hit = self.kind(tag or "") | {"ability": name_hash(name), "formula": formula} | bonus
            if reaction := REACTIONS.get(tag):
                hit["direct"] = reaction
            if move and hit.get("kind") not in ("normal", "charged"):
                hit["move"] = "normal" if move[2] else "charged"
                # Unlike the usual ones, which take the element of what is on them.
                element = (attack.get("attackProperty") or {}).get("elementType")
                if not reaction and element:
                    hit["element"] = buffs.ELEMENTS[{"Electric": "Elec"}.get(element, element)]
                if move[2]:
                    hit["step"] = int(move[2])
            # Unlike the others, these never take the element of what is on the character.
            element = (attack.get("attackProperty") or {}).get("elementType")
            if hit.get("kind") in ("skill", "burst") and element and "element" not in hit:
                hit["element"] = buffs.ELEMENTS.get({"Electric": "Elec"}.get(element, element), "physical")
            hit |= self.marks(attack) if attack else {"tags": [tag]} if tag else {}
            if event:
                hit["event"] = event
            own = [t for t in attack.get(OWN_TAGS) or [] if t]
            if name and (raised := self.handled(name, own).get("raised")):
                hit["raised"] = raised
            if more := added.get(event):
                hit["added"] = list(map(list, more.items()))
            if (hit.get("kind") or hit.get("direct")) and hit not in found:
                found.append(hit)
        return found
