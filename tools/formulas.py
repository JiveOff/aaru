"""The formula of each attack of the characters, for build_damage.py.

The game's data gives it in reverse Polish notation, with parameters. A parameter has a start
value, changed by talents (`%3` is the third number of the talent) and, during a fight, by the
game itself: then only the list of the values it can take is known.
"""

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


def lasting(ability):
    """What an ability gives its owner at once and for good, and to the holders of which weapons."""
    yield {"modifierMixins": ability.get("abilityMixins")}, None
    for action in ability.get("onAdded") or []:
        modifier = (ability.get("modifiers") or {}).get(action.get("modifierName")) or {}
        tests = action.get("predicates") or []
        holders = [w for test in tests for w in test.get("weaponTypes") or []]
        if (
            action.get("$type") in ("AttachModifier", "ApplyModifier")
            and all(test["$type"] == "ByAvatarWeaponType" for test in tests)
            and action.get("target", "Self") in ("", "Self")
            and not modifier.get("duration")
        ):
            yield modifier, holders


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


def plain_changes(modifier, fixed):
    """What an effect changes without a condition, in the shape of a file's buff. `fixed`: what
    the ability sets at its start."""
    found = []
    for prop, value in (modifier.get("properties") or {}).items():
        if (stat := buffs.stat(prop)) and not stat.endswith(("speed", "resist")) and value:
            found.append({"stat": stat, "value": value})
    for mixin in modifier.get("modifierMixins") or []:
        if mixin.get("$type") != "ModifyDamageMixin":
            continue
        plain, most = capped(mixin, fixed)
        if not plain:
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
            if value := mixin.get(name):
                limits = {k: v for k, v in limit.items() if v}
                found.append({"stat": stat, "value": value, **limits, **most})
    return [change for i, change in enumerate(found) if change not in found[:i]]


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
        self.avatars = game.root / buffs.AVATARS
        self.read_setters()
        self.changes = {}
        self.changed = None
        self.tagged = None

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

    def values(self, ability, param, seen=()):
        """`[(ability, formula)]`, in the game's order. `None` in it: a value of any kind."""
        if (ability, param) in seen:
            return []
        seen = (*seen, (ability, param))
        found = []
        for name, kind, d in self.local.get((ability, param), self.shared.get(param, [])):
            if kind == "GetFightProperty":
                found.append((name, [token(d.get("fightProp", ""))]))
            elif kind in ("SetGlobalValueToOverrideMap", "CopyGlobalValue"):
                source = d.get("globalValueKey" if kind != "CopyGlobalValue" else "srcKey")
                found += self.values(None, source, seen)
            elif kind in SET_LOCAL - {"SetRandomOverrideMapValue"} | SET_GLOBAL:
                found.append((name, tokens(d.get("value")) or [0]))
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
            # Set to its limit once the formula is above it.
            [test, *more] = tests
            if (
                more
                or test.get("compareType") != "LessAndEqual"
                or tokens(test.get("value")) != formula
            ):
                raise KeyError(param)
            formula = [*formula, *limit, "min"]
        return formula

    def learn(self, character, source, config):
        """What one talent changes, and the talent that it raises."""
        raised = None
        for action in self.open.get(config or "", []):
            if action.get("$type") == "AddTalentExtraLevel":
                raised = TALENT_INDEX.get(action.get("talentIndex"), raised)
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

    def is_zero(self, name, param):
        """Whether it starts at 0 and nothing changes it."""
        if self.changed is None:
            actions = (action for actions in self.open.values() for action in actions)
            named = {(a.get("abilityName"), a.get("paramSpecial")) for a in actions}
            named.update(self.local)
            self.changed = {(self.files.get(ability), known) for ability, known in named}
        start = (self.abilities[name].get("abilitySpecials") or {}).get(param)
        changed = (self.files[name], param) in self.changed or param in self.shared
        return start == 0 and not changed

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
            placed = set_by and not isinstance(p.get("damagePercentage"), (str, list))
            hit = self.hit(tag, p | {"damagePercentage": 1} if placed else p)
            if hit is None:
                continue
            if placed:
                hit |= {"ability": name_hash(set_by[0][0]), "formula": set_by[0][1]}
            if step := steps.get(id(d)):
                hit["step"] = step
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
        for other, mixin in self.tags().get((file, tag), []) if buffs.attack(tag) else []:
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
                if mixin.get("animEventNames"):
                    continue
                tags = mixin.get("attackTags") or []
                limit = {"attacks": buffs.attacks(tags), "tags": tags}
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
                steps = {tag for tag in tags if re.fullmatch(r"NormalAttack_0\d", tag)}
                some = 0 < len(steps) < 5 or any(not buffs.attack(tag) for tag in tags)
                for field, stat in buffs.BONUSES.items():
                    if mixin.get(field) and limit not in stats.setdefault(stat, []):
                        stats[stat].append(limit)
                        if some or len(limit) > 2:
                            finer.add(stat)
            if finer:
                found[name_hash(name)] = {
                    stat: [{k: v for k, v in limit.items() if v} for limit in stats[stat]]
                    for stat in sorted(finer)
                }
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

    def always(self, config, rows):
        """What a weapon, a set or a passive talent gives for good, by the numbers of each of its
        levels. Without an amount for what the game sets during the fight, and with a `formula`
        for what goes by a stat of its owner."""
        actions = self.open.get(config or "", [])
        changes = {}
        for action in actions:
            if action.get("$type") == "ModifyAbility" and action.get("paramSpecial"):
                by = [tokens(action.get(k)) for k in ("paramRatio", "paramDelta")]
                changes[action.get("abilityName"), action["paramSpecial"]] = by

        known = self.worn | self.abilities

        def resolved(name, formula, numbers, seen=()):
            """With numbers and stats only. `KeyError` if the game sets a part of it."""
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

        def value(name, formula, numbers):
            try:
                found = resolved(name, formula, numbers)
            except KeyError:
                return {"value": None}
            if any(isinstance(t, str) and t[0] == "@" for t in found):
                return {"value": None, "formula": found}
            return {"value": round(work_out(found, None), 6)}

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
                found += [c | holders for c in plain_changes(modifier, fixed)]
            levels = [[change(name, c, numbers) for c in found] for numbers in rows]
            # Some are there without an amount of their own.
            levels = [[c for c in changes if c["value"] != 0] for changes in levels]
            if any(levels):
                return {"ability": name_hash(name), "levels": levels}
        return None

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
        return hit

    @staticmethod
    def kind(tag):
        kind = buffs.attack(tag)
        hit = {"kind": kind} if kind else {}
        number = tag.rpartition("_")[2]
        if kind == "normal" and number.isdigit():
            hit["step"] = int(number)
        return hit

    @staticmethod
    def damage(p, direct=None):
        share, extra = tokens(p.get("damagePercentage")), tokens(p.get("damageExtra"))
        if share and (ratio := tokens(p.get("damagePercentageRatio"))):
            share += [1, *ratio, "+", "*"]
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
                    made.append((name, event, None, formula))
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
                if tagged or buffs.attack(tag) in ("normal", "charged"):
                    made += [(*set_by[0][:1], event, tag, set_by[0][1]) for event in tagged or [""]]
        found = []
        for name, event, tag, formula in made:
            attack = (events.get(event) or {}).get("attackInfo") or {}
            tag = tag or attack.get("attackTag")
            move = re.search(r"(?:^|_)(ATK(\d\d)|ExtraAttack)", event)
            # The arrows of bows are not among the events: ATK04_02 is the fourth attack.
            if not tag and re.match(r"ATK\d\d", event):
                tag = f"NormalAttack_{move[2]}"
            hit = self.kind(tag or "") | {"ability": name_hash(name), "formula": formula}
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
            hit |= self.marks(attack) if attack else {"tags": [tag]} if tag else {}
            own = [t for t in attack.get(OWN_TAGS) or [] if t]
            if name and (raised := self.handled(name, own).get("raised")):
                hit["raised"] = raised
            if more := added.get(event):
                hit["added"] = list(map(list, more.items()))
            if (hit.get("kind") or hit.get("direct")) and hit not in found:
                found.append(hit)
        return found
