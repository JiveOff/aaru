#!/usr/bin/env python3
"""Builds data/buffs.json and data/<language>/buffs.json: what the effects put on
characters and enemies change, and which talent, weapon or set they come from.

    python3 tools/build_buffs.py [commit]

Same source as build_zones.py. Overwrites these files.
"""

import json
import re
import sys

from source import DATA, LANGUAGES, source, text_files

ABILITIES = "BinOutput/Ability/Temp/"
# Of the enemies' effects, only those of DEBUFFS are kept.
PLACES = [
    "AvatarAbilities/",
    "EquipAbilities/",
    "TeamAbilities/",
    "GadgetAbilities/",
    "ConfigAbility_Element.json",
    "ConfigAbility_Team.json",
    "MonsterAbilities/ConfigAbility_Monster_MagBeast_Debuff.json",
    "MonsterAbilities/ConfigAbility_Monster_Magbeast_Gecko.json",
]
# The effects of domains, the Spiral Abyss and events: only those that the game describes.
STAGE_PLACES = [
    "ConfigAbility_LevelBuff*.json",
    "ConfigAbility_Activity*.json",
    "ActivityAbilities/*.json",
    "MonsterAffixAbilities/*.json",
]
STAGES = "BinOutput/LevelEntity/"
# Those of the benedictions that the player chooses in the Spiral Abyss, among others.
ITEM_ABILITIES = ABILITIES + "ItemAbilities.json"
MONSTER_ABILITIES = ABILITIES + "MonsterAbilities/"
MONSTERS = "BinOutput/Monster/"
TALENTS = "BinOutput/Talent/"
GADGETS = "BinOutput/Gadget/"
AVATARS = "BinOutput/Avatar/"
COMBAT = "BinOutput/Common/ConfigGlobalCombat.json"
GADGET_IDS = "ExcelBinOutput/GadgetExcelConfigData.json"
TABLES = {
    name: f"ExcelBinOutput/{name}ExcelConfigData.json"
    for name in (
        "AbilityOverride",
        "Avatar",
        "AvatarSkill",
        "AvatarSkillDepot",
        "AvatarTalent",
        "Buff",
        "EquipAffix",
        "Monster",
        "MonsterAffix",
        "ProudSkill",
        "ReliquarySet",
        "TeamResonance",
        "TowerBuff",
        "TowerSchedule",
        "Weapon",
    )
}
TABLES["Stage"] = "ExcelBinOutput/DungeonLevelEntityConfigData.json"

ELEMENTS = {
    "Fire": "pyro",
    "Water": "hydro",
    "Grass": "dendro",
    "Elec": "electro",
    "Electric": "electro",
    "Ice": "cryo",
    "Wind": "anemo",
    "Rock": "geo",
    "Physical": "physical",
}
REACTIONS = {
    "Electric": "electro_charged",
    "Steam": "vaporize",
    "Melt": "melt",
    "Burn": "burning",
    "Freeze": "frozen",
    "Explode": "overloaded",
    "SConduct": "superconduct",
    "FrozenBroken": "shatter",
    "Overgrow": "bloom",
    "OvergrowFire": "burgeon",
    "OvergrowElectric": "hyperbloom",
    "OverdoseElectric": "aggravate",
    "OverdoseGrass": "spread",
    "MoonShock": "lunar_charged",
    "MoonOvergrow": "lunar_bloom",
    "MoonCrystallizeWater": "lunar_crystallize",
    "SwirlFire": "swirl",
    "SwirlWater": "swirl",
    "SwirlElectric": "swirl",
    "SwirlIce": "swirl",
    "StarSConductIce": "stellar_conduct",
    "StarSConductElectric": "stellar_conduct",
    "StarSwirlIce": "stellar_swirl",
    "StarSwirlWind": "stellar_swirl",
}
PLAIN = {
    "BaseAttackDelta": "atk",
    "AttackDelta": "atk",
    "AttackExtraDelta": "atk",
    "AttackRatio": "atk%",
    "MaxHPDelta": "hp",
    "MaxHPRatio": "hp%",
    "DefenceDelta": "def",
    "DefenceExtraDelta": "def",
    "DefenceRatio": "def%",
    "DefenseIgnoreRatio": "ignored_def",
    "ElemMasteryDelta": "em",
    "ElemMasteryExtraDelta": "em",
    "CriticalDelta": "crit_rate",
    "CriticalExtraDelta": "crit_rate",
    "CriticalHurtDelta": "crit_damage",
    "CriticalHurtExtraDelta": "crit_damage",
    "ChargeEfficiencyDelta": "recharge",
    "ChargeEfficiencyExtraDelta": "recharge",
    "AddHurtDelta": "damage",
    "SubHurtDelta": "resist",
    "AttackSpeedRatio": "attack_speed",
    "HealAddDelta": "healing",
    "HealedAddDelta": "healing_received",
}
# What a bonus of an effect itself changes: these are not properties of the game, so the
# packets never tell them.
BONUSES = {
    "damagePercentageRatio": "damage",
    "damageExtra": "flat_damage",
    "bonusCritical": "crit_rate",
    "bonusCriticalHurt": "crit_damage",
}
# Adds to the reaction that raises a hit.
AMPLIFIES = "ModifyDamageCountAfterAmplifyReactionMixin"
AMPLIFYING = {"Stream": "vaporize", "Melt": "melt"}
MIXINS = ("ModifyDamageMixin", "ModifyDamageCountMixin", AMPLIFIES)
ATTACKS = ["normal", "charged", "plunge", "skill", "burst"]
# Tags of the damage of reactions.
REACTION_TAGS = {
    "OverGrowDamage": "bloom",
    "OverGrow_Alter_Damage": "bloom",
    "OverGrow_Fire_Damage": "burgeon",
    "OverGrow_Electric_Damage": "hyperbloom",
    "MoonShockDamage": "lunar_charged",
    "MoonOvergrowDamage": "lunar_bloom",
    "MoonCrystallizeWaterDamage": "lunar_crystallize",
    "StarSuperconductorIceDamage": "stellar_conduct",
    "StarSuperconductorElectricDamage": "stellar_conduct",
    "StarSwirlIceDamage": "stellar_swirl",
    "StarSwirlWindDamage": "stellar_swirl",
}
# Set on the character while Vodyanitsa's stacks go to the reaction instead. Other values are
# not known to be sent each time they change: those bonuses are told without their amount.
KNOWN_VALUES = {"_ABILITY_Vodyanitsa_StarSwirl_AlterMark"}
# The energy that the burst of whoever has the effect needs: one of the game's stats.
ENERGY_VALUE = "_ABILITY_Shougun_LocalAvatarEnergy"
# Only ever set to this.
FIXED_VALUES = {"_ABILITY_Alyosha_PermanentSkill2_ChargeZero": 0.0, "_ABILITY_Player_Element_Mastery_Lower_Limit": 0.0}
# Effects of an object that the game never announces: only the parameters that change are told.
# The others come from this talent, which has one level, and those that count start at 0.
NEVER_TOLD = {"Avatar_Yelan_ElementalBurst_Dice": ("Yelan_PermanentSkill_2", ["Tick_Level"])}
# Not 0 on Danica alone, while another step gives her the same bonus.
OTHERS_VALUES = {"_ABILITY_Danica_C2_SelfDamageExtraActive"}
# Only set on a character, and looked for on the enemy: always 0.
NEVER_ON_ENEMIES = {"_ABILITY_Danica_IsCombatMaid"}
# A shield on the whole team, or on one character. Each character also has a part of the first
# while on the field: it says nothing more.
SHIELDS = {"GlobalMainShieldMixin": "team", "EliteShieldMixin": "own"}
# The tag that the action of a heal can have, expected in the packet as the one of food is.
HEAL_TAG = "HMKEHIOCJNJ"
COMPARISONS = {
    None: "is",
    "NoneOrEqual": "is",
    "MoreThan": "above",
    "MoreThanAndEqual": "at_least",
    "LessThan": "below",
    "LessAndEqual": "at_most",
}
# Values set on an enemy exactly while it is under these steps of an effect.
ENEMY_VALUES = {
    "Is_Mona_StarChart_HurtUp": ("Avatar_Mona_StarChart", ["UNIQUE_Debuff_Bubble_RemoveDamage", "UNIQUE_Debuff_HurtUp"]),
    "_ABILITY_Venti_Constellation_6_MonsterFlag": ("Hurricane_FX", ["UNIQUE_Hurricane_Twisted_Wind"]),
}
# Set on whoever gives the effect, once and for good.
CASTER_VALUES = {"_ABILITY_Venti_Is_Hexenzirkel"}
# What Stellar-Conduct's field gives for 0 to 12 stacks, and where the game's data has it.
FIELD_TABLES = {
    "TeamAbility_StarSuperconductor_Buff_AddHurt": {
        "cryo_damage": "Actor_IceAddHurtDelta",
        "electro_damage": "Actor_ElecAddHurtDelta",
    },
    "TeamAbility_StarSuperconductor_Buff_DamageFactors": {
        "stellar_conduct_multiplier": "StarSuperconductorIce",
    },
}
FIELD_STACKS = "_StarSuperconductor_AllCountGV_OnAvatar"

# A constellation only raises what a talent already gives.
ORDER = ["reaction", "moonsign", "resonance", "ley_line", "skill", "burst", "attack", "passive", "c1", "c2", "c3", "c4", "c5", "c6", "weapon", "set"]
# Effects of the player's side, when nothing says where they come from.
OWN = r"Avatar_(?!TPS)|Ability_|ElementAbility_|TeamAbility_|TeamResonance_|Weapon_|Relic_"
# Effects of places and enemies.
OTHERS = r"SceneObj_|LevelEntity_|Activity|Monster|Eff_"
# Effects of the game itself, and the English text that names them.
SHARED = {
    "ElementAbility_Superconductor": ("reaction", "Superconduct"),
    "TeamAbility_StarSuperconductor": ("reaction", "Stellar-Conduct"),
    "TeamAbility_MoonPhase": ("moonsign", "Moonsign"),
}
# What enemies put on characters, and the English text that names the step. The game's data
# does not link them: the text describes the same effect.
DEBUFFS = {
    "Monster_Magbeast_Common_MagDebuff": {"MagDebuff": "Radiant Cocoon"},
    "Monster_Magbeast_Gecko_01_Stage01_MagnetAttack": {"MagDebuff": "Radiant Cocoon"},
}


def stat(prop):
    """What a property of the game changes, `None` if it does not matter in a fight."""
    name = re.sub(r"^(Actor|Animator)_", "", prop)
    if name in PLAIN:
        return PLAIN[name]
    if found := re.fullmatch(r"([A-Z][a-z]+)(Add|Sub)Hurt(?:Extra)?Delta", name):
        if element := ELEMENTS.get(found[1]):
            return f"{element}_{'damage' if found[2] == 'Add' else 'resist'}"
    if found := re.fullmatch(r"ElemReact(\w+?)(Delta|EffectFactor)", name):
        if reaction := REACTIONS.get(found[1]):
            return f"{reaction}_{'reaction' if found[2] == 'Delta' else 'elevation'}"
    return None


def formula(value):
    """In reverse Polish notation: numbers, parameters and operators."""
    return value if isinstance(value, list) else [value]


def attack(tag):
    """The kind of attack behind a tag of the game, `None` for reactions and others."""
    for start, kind in (
        ("NormalAttack", "normal"),
        ("ExtraAttack", "charged"),
        ("FallingAttack", "plunge"),
        ("Elemental_Art", "skill"),
        ("Elemental_Burst", "burst"),
    ):
        if tag.startswith(start):
            return kind
    return None


def about_enemy(test):
    """Whether a test is about the state of the enemy: its HP, what is on it..."""
    if inner := test.get("predicates"):
        return all(about_enemy(t) for t in inner)
    return test["$type"] in ("ByTargetHPRatio", "ByHasElement", "ByHasAbilityState", "ByTargetGlobalValue") and (
        "target" not in test
    )


def compared(test, out):
    """Adds a test on a value of whoever has the effect, `False` if we cannot tell its name."""
    key, how = test["key"], COMPARISONS.get(test.get("compareType"))
    if how is None:
        return False
    if key in KNOWN_VALUES or key in FIXED_VALUES or key == ENERGY_VALUE:
        out.setdefault("when", []).append([formula(FIXED_VALUES.get(key, key)), how, formula(test["value"])])
    else:
        out["unsure"] = True
    return True


def limits(predicates):
    """What a hit needs for a bonus to apply, `None` if we could not tell. With `unsure`, it
    may not apply at all."""
    out = {}
    for test in predicates:
        kind, inner = test["$type"], test.get("predicates") or []
        kinds = {t["$type"] for t in inner}
        if kind == "ByEntityTypes" or test.get("key") == "_ANIMAL_ENTITY_TYPE":
            continue
        elif kind == "ByHitElement" or kind == "ByAny" and kinds == {"ByHitElement"}:
            # Physical when nothing is written.
            elements = [ELEMENTS.get(t.get("element", "Physical")) for t in inner or [test]]
            if None in elements or "elements" in out:
                return None
            out["elements"] = elements
        elif kind == "ByAny" and kinds == {"ByHasElement"} and {t.get("element") for t in inner} == {"Ice", "Frozen"}:
            out["on_cryo"] = True
        elif kind == "ByAttackTags":
            out["attacks"] = attacks(test["attackTags"])
        elif kind == "ByNot" and kinds == {"ByAttackTags"}:
            # Only for attacks of the caster that have a tag of their own.
            if any(attacks(t["attackTags"]) for t in inner):
                return None
        elif kind == "ByIsLocalAvatar" and test.get("target") == "Self":
            out["field"] = True
        elif kind == "ByNot" and kinds == {"ByIsLocalAvatar"}:
            out["field"] = False
        elif kind == "ByAny" and kinds == {"ByNot", "ByAnd"} and "ByIsLocalAvatar" in str(inner):
            # Off the field, or on it in someone else's world.
            out["field"] = False
        elif kind == "ByTargetIsCaster" and test.get("target") == "Self":
            if test.get("isCaster", True):
                return None
            out["others"] = True
        elif kind == "ByTargetType" and test.get("targetType") == "Caster" and test.get("target") == "Self":
            if test.get("isTarget", True):
                return None
            out["others"] = True
        elif test.get("key") in OTHERS_VALUES and test.get("target") == "Self":
            out["others"] = True
        elif test.get("key") in ENEMY_VALUES and "target" not in test and test.get("value") == 1:
            out["against"] = test["key"]
        elif test.get("key") in CASTER_VALUES and test.get("forceByCaster"):
            out.setdefault("when", []).append([formula(test["key"]), "is", formula(test["value"])])
        elif kind == "ByAttackType":
            # "Default" is what the attacks of a character's own effects are when nothing else
            # is written.
            out["type"] = test["attackType"]
        elif kind in ("ByHitElementDurability", "ByHitStrikeType"):
            # What tells the end of a plunge from the hits on the way down: the packets give
            # the same effect to both.
            out["part"] = True
        elif kind == "ByUnlockTalentParam":
            out["unsure"] = True
        elif kind == "ByTargetGlobalValue" and test.get("target") == "Self":
            if not compared(test, out):
                return None
        elif kind == "ByAny" and any(t.get("key") in NEVER_ON_ENEMIES and t.get("value") == 0 for t in inner):
            continue
        elif about_enemy(test):
            out["enemy"] = True
        else:
            return None
    return out


def attacks(tags):
    found = {attack(tag) for tag in tags}
    return [kind for kind in ATTACKS if kind in found]


def hits_of(ability):
    """Every attack an effect makes: its tag, its type and its element."""
    if isinstance(ability, dict):
        if "attackTag" in ability and (attack := ability.get("attackProperty")):
            yield ability["attackTag"], attack.get("attackType", "Default"), attack.get("elementType")
        for value in ability.values():
            yield from hits_of(value)
    elif isinstance(ability, list):
        for value in ability:
            yield from hits_of(value)


def makers(hits, tags, kind):
    """The effects whose hits all have one of these tags and this type, and the elements for
    which that is true, none for all of them. The packets only name the effect."""
    out = {}
    for name, made in hits.items():
        fits = {}
        for tag, own, element in made:
            right = tag in tags and (kind is None or own == kind)
            fits[element] = fits.get(element, True) and right
        if fits and all(fits.values()):
            out[name] = []
        elif sure := sorted(ELEMENTS[e] for e, fit in fits.items() if fit and e):
            out[name] = sure
    return out


def tagged_events(avatar, tags):
    """The animations of a character whose hits have one of these tags, maybe besides their
    usual one: the name of that second list changes with each version."""
    events = (avatar.get("combat") or {}).get("animEvents") or {}
    out = []
    for name, event in events.items():
        attack = event.get("attackInfo") or {}
        own = [attack.get("attackTag")]
        for inner in attack.values():
            own += inner if isinstance(inner, list) else []
        if any(tag in own for tag in tags):
            out.append(name)
    return sorted(out)


def amplified(mixin, params):
    """What it adds to a reaction, and to which one. These two names change with each version."""
    reactions, value = None, None
    for inner in mixin.values():
        if not isinstance(inner, list) or not all(isinstance(part, (str, int, float)) for part in inner):
            continue
        if inner and set(inner) <= AMPLIFYING.keys():
            reactions = [AMPLIFYING[name] for name in inner]
        elif params & set(map(str, inner)):
            value = inner
    if value and reactions and len(reactions) == 1:
        return {"stat": f"{reactions[0]}_reaction", "value": value, "boosted": reactions[0]}
    return None


def bonuses(modifier, params, hits, avatar, left_out):
    """What an effect adds to the hits themselves, and to which ones. `hits` are those of each
    effect of the same character, whose settings are `avatar`. Adds to `left_out` what each of
    those that we cannot read needs."""
    out = []
    for mixin in modifier.get("modifierMixins") or []:
        if mixin.get("$type") not in MIXINS:
            continue
        needs = mixin.get("predicates") or []
        gives = mixin["$type"] == AMPLIFIES or any(mixin.get(field) for field in BONUSES)
        limit = limits(needs)
        if limit is None:
            if gives:
                left_out.append(", ".join(sorted({t["$type"] for t in needs if limits([t]) is None})))
            continue
        tags = mixin.get("attackTags") or []
        kind, part = limit.pop("type", None), limit.pop("part", False)
        own = tags and not attacks(tags) and not REACTION_TAGS.keys() & set(tags)
        if kind or own:
            # Without a tag, every attack counts, others' too.
            made_by = makers(hits, tags, kind)
            events = [] if kind else tagged_events(avatar, tags)
            if not made_by and not events:
                if gives:
                    left_out.append(f"{kind or ''} {' '.join(tags)}".strip())
                continue
            limit["made_by"] = made_by
            if events:
                limit["events"] = events
        elif part:
            limit["made_by"] = {}
        if "made_by" in limit and limit.get("unsure"):
            left_out.append("a value of the character")
            continue
        if kinds := [k for k in attacks(tags) if k in limit.get("attacks", ATTACKS)]:
            limit["attacks"] = kinds
        elif reactions := sorted({REACTION_TAGS[tag] for tag in tags if tag in REACTION_TAGS}):
            limit.pop("attacks", None)
            limit["reactions"] = reactions
        elif tags and not own or limit.get("attacks") == []:
            continue
        if "maxModifyCount" in mixin:
            limit["count"] = formula(mixin["maxModifyCount"])
            if mixin.get("HBPFICEOKNK"):
                limit["shared"] = True
        if mixin["$type"] == AMPLIFIES:
            if found := amplified(mixin, params):
                out.append(found | limit)
            continue
        for field, stat in BONUSES.items():
            if value := mixin.get(field):
                out.append({"stat": stat, "value": formula(value)} | limit)
    return out


def field_tables(config):
    """The tables of FIELD_TABLES, by name. The names around them change with each version."""
    found = {}
    names = {name for tables in FIELD_TABLES.values() for name in tables.values()}

    def look(value):
        for name, inner in value.items() if isinstance(value, dict) else []:
            if name in names and isinstance(inner, list) and len(inner) == 13:
                found[name] = inner
            look(inner)

    look(config)
    if names != found.keys():
        sys.exit(f"Stellar-Conduct: no table for {sorted(names - found.keys())}")
    return found


def given(actions):
    """The other steps of its effect that a step puts on someone."""
    if isinstance(actions, dict):
        # The last one is for whoever is on the field.
        if actions.get("$type") in ("AttachModifier", "ApplyModifier", "CurLocalAvatarMixinV2"):
            yield actions.get("modifierName")
        # One after the other, as the effect grows.
        yield from actions.get("modifierNameSteps") or []
        for value in actions.values():
            yield from given(value)
    elif isinstance(actions, list):
        for value in actions:
            yield from given(value)


def driver(title, modifiers):
    """The step that gives this one, maybe through another, and lasts long enough to tell its
    end: this one has no duration, the same, or a very short one."""
    own = modifiers[title].get("duration")
    looked_at = [title]
    for wanted in looked_at:
        for step, (name, other) in enumerate(sorted(modifiers.items())):
            if name in looked_at or name.endswith("CD") or wanted not in given(other):
                continue
            lasts = other.get("duration")
            if lasts is None:
                looked_at.append(name)
            elif isinstance(lasts, (int, float)) and lasts < 3:
                continue
            elif own is None or own == lasts or isinstance(own, (int, float)) and own < 3:
                return step, lasts
    return None


def tags(ability):
    """Every kind of attack an effect makes. The other tags are for reactions, or for
    finding enemies without hurting them: the packets do not tell those hits apart."""
    if isinstance(ability, dict):
        if tag := ability.get("attackTag"):
            yield attack(tag)
        for value in ability.values():
            yield from tags(value)
    elif isinstance(ability, list):
        for value in ability:
            yield from tags(value)


def gadget_attacks(gadget, made):
    """The kinds of attacks a projectile or a summon makes, from its own effects: the
    packets name the one that created it."""
    abilities = gadget.get("abilities") or [] if isinstance(gadget, dict) else []
    kinds = {kind for a in abilities for kind in made.get(a.get("abilityName"), [])}
    return [kind for kind in ATTACKS if kind in kinds]


def configs(place):
    for path in sorted(place.rglob("*.json")) if place.is_dir() else [place]:
        yield json.loads(path.read_text("utf-8"))


def lasting_resists(ability):
    """What an effect adds to the resistances of its owner as soon as it is there, without an end."""
    found = {}
    for action in ability.get("onAdded") or []:
        plain = action.get("$type") == "ApplyModifier" and not (action.get("predicates") or action.get("target"))
        modifier = (ability.get("modifiers") or {}).get(action.get("modifierName")) if plain else None
        if modifier and not modifier.get("duration"):
            for prop, value in (modifier.get("properties") or {}).items():
                name = stat(prop) or ""
                if name.endswith("_resist") and isinstance(value, (int, float)) and value:
                    found[name.removesuffix("_resist")] = value
    return found


def own_resists(tables, abilities, configs):
    """The effects that change the resistances of the enemy itself: armour, stages...

    The packets only give the place of an effect among those of the enemy. The effects of
    its `preAdd` affixes come first, then those of `configs`, in order. `counts` is the
    number of steps of each one, to notice an enemy that does not match."""
    affixes = {a["id"]: len(a.get("abilityName") or []) for a in tables["MonsterAffix"] if a.get("preAdd")}
    effects, counts, unsure, lasting = {}, {}, set(), {}
    for config in abilities:
        for entry in config if isinstance(config, list) else []:
            for ability in entry.values():
                if not isinstance(ability, dict) or not (name := ability.get("abilityName")):
                    continue
                modifiers = sorted((ability.get("modifiers") or {}).items())
                steps = {}
                for step, (_, modifier) in enumerate(modifiers):
                    props = {p: formula(v) for p, v in (modifier.get("properties") or {}).items()}
                    props = {p: v for p, v in props.items() if (stat(p) or "").endswith("_resist")}
                    if props:
                        steps[step] = {"props": props}
                used = {part for s in steps.values() for v in s["props"].values() for part in v}
                params = {p: v for p, v in (ability.get("abilitySpecials") or {}).items() if p in used and v}
                effect = {"params": params, "steps": steps}
                if counts.setdefault(name, len(modifiers)) != len(modifiers) or effects.setdefault(name, effect) != effect:
                    unsure.add(name)
                lasting[name] = lasting_resists(ability)
    given = {a["id"]: [lasting.get(n, {}) for n in a.get("abilityName") or []] for a in tables["MonsterAffix"]}
    monsters, kept, places, always = {}, {}, {}, {}
    for monster in tables["Monster"]:
        for resists in (r for affix in monster.get("affix") or [] for r in given.get(affix, [])):
            own = always.setdefault(monster["id"], {}) if resists else {}
            for element, value in resists.items():
                own[element] = own.get(element, 0) + value
        short = (monster.get("monsterName") or "").removeprefix("Monster_")
        # The game's data gives no better link between the two.
        name = next((n for n in (short, f"{short}_01") if n in configs), None)
        if name is None:
            continue
        # One listed twice only counts once: seen on the Cryo Regisvine.
        names = list(dict.fromkeys(a.get("abilityName") for a in configs[name].get("abilities") or []))
        own = {i: n for i, n in enumerate(names) if n not in unsure and effects.get(n, {}).get("steps")}
        if own:
            place = places.setdefault(name, len(places))
            # -1: not known.
            steps = [-1 if n in unsure else counts.get(n, -1) for n in names]
            kept[place] = {"steps": steps, "resists": own}
            monsters[monster["id"]] = place
    used = {name for config in kept.values() for name in config["resists"].values()}
    enemies = {"affixes": affixes, "always": always, "monsters": monsters, "configs": list(kept.values())}
    return enemies, {name: effects[name] for name in sorted(used)}


def sources(tables, english):
    """Where each group of talent settings comes from: origin, name of the text, and image of
    the talent."""
    found = {}
    skills = {s["id"]: s for s in tables["AvatarSkill"]}
    groups = {}
    for row in tables["ProudSkill"]:
        groups.setdefault(row.get("proudSkillGroupId"), row | {"openConfig": row.get("openConfig") or ""})
    talents = {t["talentId"]: t for t in tables["AvatarTalent"]}
    for depot in tables["AvatarSkillDepot"]:
        burst = depot.get("energySkill")
        for index, skill in enumerate([*depot.get("skills", []), burst]):
            if not (skill := skills.get(skill)):
                continue
            origin = "burst" if skill["id"] == burst else ("attack", "skill")[min(index, 1)]
            if skill.get("abilityName"):
                found.setdefault(skill["abilityName"], (origin, skill["nameTextMapHash"], skill.get("skillIcon")))
            if row := groups.get(skill.get("proudSkillGroupId")):
                found.setdefault(row["openConfig"], (origin, skill["nameTextMapHash"], skill.get("skillIcon")))
        for opened in depot.get("inherentProudSkillOpens", []):
            if row := groups.get(opened.get("proudSkillGroupId")):
                found.setdefault(row["openConfig"], ("passive", row["nameTextMapHash"], row.get("icon")))
        for index, talent in enumerate(depot.get("talents", [])):
            if talent := talents.get(talent):
                origin = (f"c{index + 1}", talent["nameTextMapHash"], talent.get("icon"))
                found.setdefault(talent.get("openConfig") or "", origin)
    affixes = {}
    for row in tables["EquipAffix"]:
        affixes.setdefault(row["id"], row | {"openConfig": row.get("openConfig") or ""})
    for weapon in tables["Weapon"]:
        for affix in weapon.get("skillAffix", []):
            if row := affixes.get(affix):
                found.setdefault(row["openConfig"], (f"weapon:{weapon['id']}", weapon["nameTextMapHash"], None))
    for relic in tables["ReliquarySet"]:
        for row in tables["EquipAffix"]:
            if row["id"] == relic.get("equipAffixId") and row.get("openConfig"):
                found.setdefault(row["openConfig"], (f"set:{relic['setId']}", row["nameTextMapHash"], None))
    for resonance in tables["TeamResonance"]:
        found.setdefault(resonance["openConfig"], ("resonance", resonance["nameTextMapHash"], None))
    # Those a character gets later, such as Hexerei's: nothing links them to it. The Traveler
    # has one for each element, for the same effect.
    for row in groups.values():
        if row.get("proudSkillType") == 5 and not row["openConfig"].startswith("Player_"):
            found.setdefault(row["openConfig"], ("passive", row["nameTextMapHash"], row.get("icon")))
    for effect, (origin, name) in SHARED.items():
        texts = (int(h) for h, text in english.items() if text == name)
        if text := min(texts, default=None):
            found[effect] = (origin, text, None)
    found.pop("", None)
    return found


def ability_names(value):
    if isinstance(value, dict):
        if name := value.get("abilityName"):
            yield name
        for inner in value.values():
            yield from ability_names(inner)
    elif isinstance(value, list):
        for inner in value:
            yield from ability_names(inner)


def ley_lines(tables, stages, texts):
    """The name of each effect of a stage that the game describes: its own title, that of the
    Spiral Abyss's blessing, or "Ley Line Disorder", as the game shows it."""
    english = texts["en"]
    usual = [h for h, text in english.items() if text == "Ley Line Disorder"]
    if not usual:
        sys.exit("no text for the Ley Line Disorders")
    # Some translations are plural.
    usual = min(usual, key=lambda h: (len(texts["fr"].get(h, "")), int(h)))
    blessings = {s.get("monthlyLevelConfigId"): s.get("buffnameTextMapHash") for s in tables["TowerSchedule"]}
    found = {}
    for row in tables["Stage"]:
        if not english.get(str(row.get("descTextMapHash"))):
            continue
        titles = (blessings.get(row["id"]), row.get("switchTitleTextMapHash"))
        title = next((t for t in titles if english.get(str(t))), None)
        # The halves of a floor of the Spiral Abyss name their effect themselves, in a field whose
        # name changes with each version.
        own = [] if row.get("levelConfigName") else [v for v in row.values() if isinstance(v, str)]
        for name in own or ability_names(stages.get(row.get("levelConfigName"))):
            found.setdefault(name, set()).add(title)
    # One used under several titles has none of them.
    return {name: titles.pop() if len(titles) == 1 and None not in titles else int(usual) for name, titles in found.items()}


def benedictions(tables, items):
    """What the player chooses in the Spiral Abyss, by effect and step: its number, and its text,
    as it has no name."""
    buffs = {row.get("serverBuffId"): row for row in tables["Buff"]}
    found = {}
    for row in tables["TowerBuff"]:
        buff = buffs[row["buffId"]]
        modifiers = items[buff["abilityName"]]["modifiers"]
        # Some only give another step: below half HP, for example.
        steps = [buff["modifierName"]]
        for step in steps:
            steps += [s for s in given(modifiers.get(step)) if s in modifiers and s not in steps]
            found[buff["abilityName"], step] = (row["buffId"], row["descTextMapHash"])
    return found


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    paths = [ABILITIES + p for p in PLACES] + [MONSTER_ABILITIES, MONSTERS, TALENTS, GADGETS, AVATARS, GADGET_IDS, COMBAT, STAGES, ITEM_ABILITIES]
    paths += [ABILITIES + p for p in STAGE_PLACES]
    paths += [*TABLES.values(), *text_files()]
    with source(commit, paths) as game:
        effects = []
        for place in PLACES:
            folder = game.root / ABILITIES / place
            for path in sorted(folder.rglob("*.json")) if folder.is_dir() else [folder]:
                # ConfigAbility_Avatar_Razor.json goes with ConfigAvatar_Razor.json.
                own = game.root / AVATARS / path.name.replace("ConfigAbility_Avatar_", "ConfigAvatar_")
                avatar = json.loads(own.read_text("utf-8")) if own.is_file() else {}
                effects.append((json.loads(path.read_text("utf-8")), avatar))
        stage_effects = [
            json.loads(path.read_text("utf-8"))
            for place in STAGE_PLACES
            for path in sorted((game.root / ABILITIES).glob(place))
        ]
        items = {a["abilityName"]: a for entry in game.read(ITEM_ABILITIES) if (a := entry.get("Default") or entry).get("abilityName")}
        stages = {k: v for c in configs(game.root / STAGES) if isinstance(c, dict) for k, v in c.items()}
        talents = [c for c in configs(game.root / TALENTS) if isinstance(c, dict)]
        gadgets = {k: v for c in configs(game.root / GADGETS) if isinstance(c, dict) for k, v in c.items()}
        gadget_ids = {row["id"]: row.get("jsonName") for row in game.read(GADGET_IDS)}
        tables_of_field = field_tables(game.read(COMBAT))
        abilities = list(configs(game.root / MONSTER_ABILITIES))
        monsters = {
            path.stem.removeprefix("ConfigMonster_"): json.loads(path.read_text("utf-8"))
            for path in sorted((game.root / MONSTERS).glob("ConfigMonster_*.json"))
        }
        tables = {name: game.read(path) for name, path in TABLES.items()}
        texts = {language: game.text(language) for language in LANGUAGES}
        commit = game.commit

    known = sources(tables, texts["en"])
    disorders = ley_lines(tables, stages, texts)
    known |= {name: ("ley_line", text, None) for name, text in disorders.items() if name not in known}
    for config in stage_effects:
        entries = [entry.get("Default") or entry for entry in config] if isinstance(config, list) else []
        effects.append(([entry for entry in entries if entry.get("abilityName") in disorders], {}))
    chosen = benedictions(tables, items)
    effects.append(([items[name] for name in dict.fromkeys(name for name, _ in chosen)], {}))
    overrides = {row.get("abilityName"): row for row in tables["AbilityOverride"]}
    late = {row.get("openConfig") for row in tables["ProudSkill"] if row.get("proudSkillType") == 5}
    debuffs = {text for steps in DEBUFFS.values() for text in steps.values()}
    debuffs = {text: min(int(h) for h, t in texts["en"].items() if t == text) for text in debuffs}
    # Which talents set each parameter of an effect, or add the effect itself.
    setters = {}
    for config in talents:
        for group, actions in config.items():
            if group in known:
                for action in actions if isinstance(actions, list) else []:
                    param = action.get("paramSpecial") or action.get("talentParam")
                    if name := action.get("abilityName"):
                        setters.setdefault((name, param), []).append(group)
                        setters.setdefault((name, None), []).append(group)

    out, names, made, missed = {}, {}, {}, []
    places, shields, heals = {}, {}, {}
    for config, avatar in effects:
        config = [entry.get("Default") or entry for entry in config] if isinstance(config, list) else []
        hits = {a.get("abilityName"): list(hits_of(a)) for a in config}
        for ability in config:
            name = ability.get("abilityName")
            places[name] = sorted(ability.get("modifiers") or {})
            if (found := heals_of(ability)) and not re.match(OTHERS, name):
                heals[name] = sorted(found - {""})
            if kinds := set(tags(ability)) - {None}:
                if name not in disorders and not re.match(OTHERS, name):
                    made[name] = [kind for kind in ATTACKS if kind in kinds]
            steps, used = {}, set()
            # The game numbers these steps in alphabetical order.
            for step, (title, modifier) in enumerate(sorted((ability.get("modifiers") or {}).items())):
                choice = chosen.get((name, title))
                if not choice and name in items:
                    continue
                properties = modifier.get("properties") or {}
                props = {prop: formula(value) for prop, value in properties.items() if stat(prop)}
                for mixin in modifier.get("modifierMixins") or []:
                    if (reach := SHIELDS.get(mixin.get("$type"))) and not re.match(OTHERS, name):
                        shields.setdefault(name, {}).setdefault(reach, []).append(step)
                own = set(ability.get("abilitySpecials") or {})
                left_out = []
                extra = bonuses(modifier, own, hits, avatar, left_out)
                if left_out and not re.match(OTHERS, name):
                    missed += [f"{name}, {title}: {needs}" for needs in left_out]
                for gives, table in FIELD_TABLES.get(title, {}).items():
                    extra.append({"stat": gives, "value": [FIELD_STACKS], "table": tables_of_field[table]})
                if not props and not extra:
                    continue
                values = [*props.values(), *(b["value"] for b in extra), *(b.get("count", []) for b in extra)]
                params = [part for value in values for part in value if isinstance(part, str)]
                groups = [group for p in params for group in setters.get((name, p), [])]
                # No setting tells: a talent that came later rarely gives what was there before.
                some = setters.get((name, None), [])
                some = [g for g in some if "Hexenzirkel" in name or g not in late] or some
                groups = groups or [name] * (name in known) or some
                # A step of a constellation can use an amount of the talent it raises.
                if number := re.search(r"Hexenzirkel_(?:Constellation_|C)([1-6])(?!\d)", title):
                    groups = [g for g in groups if known[g][0] == f"c{number[1]}"] or groups
                group = min(groups, key=lambda g: ORDER.index(known[g][0].split(":")[0]), default=None)
                if not group and not choice and name not in DEBUFFS and not re.match(OWN, name):
                    continue
                steps[step] = {"props": props}
                if extra:
                    steps[step]["bonuses"] = extra
                # Otherwise, the same step again takes the place of the one before.
                if (modifier.get("stacking") or "").startswith("Multiple"):
                    steps[step]["stacks"] = True
                used.update(params)
                # How long it lasts, unless something else ends it.
                if lasts := modifier.get("duration"):
                    steps[step]["lasts"] = formula(lasts)
                    used.update(part for part in formula(lasts) if isinstance(part, str))
                if found := driver(title, ability["modifiers"]):
                    steps[step]["driver"] = [found[0], formula(found[1])]
                    used.update(part for part in formula(found[1]) if isinstance(part, str))
                if group:
                    steps[step]["from"], text, icon = known[group]
                    if icon:
                        steps[step]["icon"] = icon
                    steps[step]["name"] = text
                    names[text] = None
                elif choice:
                    number, text = choice
                    steps[step] |= {"from": f"benediction:{number}", "name": text}
                    names[text] = None
                elif text := DEBUFFS.get(name, {}).get(title):
                    steps[step]["name"] = debuffs[text]
                    names[debuffs[text]] = None
            if steps:
                # A parameter that is zero here is set by the game while playing.
                params = dict(ability.get("abilitySpecials") or {})
                if name in disorders and (row := overrides.get(name)):
                    params |= zip(row["paramNameList"], row["paramValueList"])
                params = {p: v for p, v in params.items() if p in used and v}
                out[name] = {"params": params, "steps": steps}
    for name, (group, counters) in NEVER_TOLD.items():
        rows = [row["paramList"] for row in tables["ProudSkill"] if row.get("openConfig") == group]
        actions = [a for config in talents for a in config.get(group, []) if a.get("abilityName") == name]
        fixed = {
            a["paramSpecial"]: rows[0][int(a["paramDelta"].removeprefix("%")) - 1]
            for a in actions
            if a.get("paramSpecial")
        }
        if len(rows) != 1 or not fixed:
            sys.exit(f"{group}: not the talent that it was")
        out[name]["params"] |= fixed | dict.fromkeys(counters, 0.0)
    for effect in out.values():
        for bonus in (b for step in effect["steps"].values() for b in step.get("bonuses", [])):
            if key := bonus.get("against"):
                against, titles = ENEMY_VALUES[key]
                bonus["against"] = [against, [places[against].index(title) for title in titles]]
                if any(step not in out[against]["steps"] for step in bonus["against"][1]):
                    sys.exit(f"{against}: a step that nothing follows")
    thrown = {}
    for gadget, name in sorted(gadget_ids.items()):
        if kinds := gadget_attacks(gadgets.get(name), made):
            thrown[gadget] = kinds
    enemies, own = own_resists(tables, abilities, monsters)
    # Those already there have more: the ones put on characters.
    out = own | out
    write(out, enemies, shields, heals, made, thrown, names, texts, commit)
    print(f"{len(missed)} bonuses left out, for what they need:", *missed, sep="\n  ")


def heals_of(node):
    """The tags of the heals anywhere in an ability, empty for those without one."""
    if isinstance(node, list):
        return set().union(*map(heals_of, node))
    if not isinstance(node, dict):
        return set()
    own = {node.get(HEAL_TAG) or ""} if node.get("$type") == "HealHP" else set()
    return own.union(*map(heals_of, node.values()))


def write(out, enemies, shields, heals, made, thrown, names, texts, commit):
    def dump(path, value):
        text = json.dumps(value, ensure_ascii=False, separators=(",", ":"))
        path.write_text(text.replace("}},\"", "}},\n\"") + "\n", "utf-8")

    props = {p for effect in out.values() for s in effect["steps"].values() for p in s["props"]}
    stats = {prop: stat(prop) for prop in sorted(props)}
    game = {"commit": commit, "stats": stats, "effects": dict(sorted(out.items()))}
    game["enemies"] = enemies
    game["shields"] = dict(sorted(shields.items()))
    game["heals"] = dict(sorted(heals.items()))
    game |= {"attacks": dict(sorted(made.items())), "gadgets": thrown}
    dump(DATA / "buffs.json", game)
    for language, text in texts.items():
        found = {str(h): text.get(str(h), "") for h in sorted(names)}
        dump(DATA / language / "buffs.json", {h: t for h, t in found.items() if t and "{" not in t})
    steps = [s for effect in out.values() for s in effect["steps"].values()]
    print(f"{len(out)} effects, {len(steps)} steps, {sum('from' in s for s in steps)} with a source")


if __name__ == "__main__":
    main()
