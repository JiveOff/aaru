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
# Enemies' own effects are left out.
PLACES = [
    "AvatarAbilities/",
    "EquipAbilities/",
    "TeamAbilities/",
    "GadgetAbilities/",
    "ConfigAbility_Element.json",
    "ConfigAbility_Team.json",
]
TALENTS = "BinOutput/Talent/"
TABLES = {
    name: f"ExcelBinOutput/{name}ExcelConfigData.json"
    for name in (
        "Avatar",
        "AvatarSkill",
        "AvatarSkillDepot",
        "AvatarTalent",
        "EquipAffix",
        "ProudSkill",
        "ReliquarySet",
        "TeamResonance",
        "Weapon",
    )
}

ELEMENTS = {
    "Fire": "pyro",
    "Water": "hydro",
    "Grass": "dendro",
    "Elec": "electro",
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
# Our name for the damage bonus an effect adds itself: not a property of the game, so the
# packets never tell it.
OWN_DAMAGE = "EffectDamageBonus"
PLAIN[OWN_DAMAGE] = "damage"

# A constellation only raises what a talent already gives.
ORDER = ["reaction", "moonsign", "resonance", "skill", "burst", "attack", "passive", "c1", "c2", "c3", "c4", "c5", "c6", "weapon", "set"]
# Effects of the player's side, when nothing says where they come from.
OWN = r"Avatar_(?!TPS)|Ability_|ElementAbility_|TeamAbility_|TeamResonance_|Weapon_|Relic_"
# Effects of the game itself, and the English text that names them.
SHARED = {
    "ElementAbility_Superconductor": ("reaction", "Superconduct"),
    "TeamAbility_StarSuperconductor": ("reaction", "Stellar-Conduct"),
    "TeamAbility_MoonPhase": ("moonsign", "Moonsign"),
}


def stat(prop):
    """What a property of the game changes, `None` if it does not matter in a fight."""
    name = re.sub(r"^(Actor|Animator)_", "", prop)
    if name in PLAIN:
        return PLAIN[name]
    if found := re.fullmatch(r"([A-Z][a-z]+)(Add|Sub)Hurt(?:Extra)?Delta", name):
        if element := ELEMENTS.get(found[1]):
            return f"{element}_{'damage' if found[2] == 'Add' else 'resist'}"
    if found := re.fullmatch(r"ElemReact(\w+)Delta", name):
        if reaction := REACTIONS.get(found[1]):
            return f"{reaction}_reaction"
    return None


def formula(value):
    """In reverse Polish notation: numbers, parameters and operators."""
    return value if isinstance(value, list) else [value]


def own_damage(modifier):
    """The damage bonus an effect adds to every hit, `None` if there is none.

    Those limited to some attacks or conditions are left out: nothing tells when they apply.
    """
    for mixin in modifier.get("modifierMixins") or []:
        if mixin.get("$type") == "ModifyDamageMixin":
            if not mixin.get("attackTags") and not mixin.get("predicates"):
                if ratio := mixin.get("damagePercentageRatio"):
                    return ratio
    return None


def configs(place):
    for path in sorted(place.rglob("*.json")) if place.is_dir() else [place]:
        yield json.loads(path.read_text("utf-8"))


def sources(tables, english):
    """Where each group of talent settings comes from: origin and name of the text."""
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
                found.setdefault(skill["abilityName"], (origin, skill["nameTextMapHash"]))
            if row := groups.get(skill.get("proudSkillGroupId")):
                found.setdefault(row["openConfig"], (origin, skill["nameTextMapHash"]))
        for opened in depot.get("inherentProudSkillOpens", []):
            if row := groups.get(opened.get("proudSkillGroupId")):
                found.setdefault(row["openConfig"], ("passive", row["nameTextMapHash"]))
        for index, talent in enumerate(depot.get("talents", [])):
            if talent := talents.get(talent):
                found.setdefault(talent.get("openConfig") or "", (f"c{index + 1}", talent["nameTextMapHash"]))
    affixes = {}
    for row in tables["EquipAffix"]:
        affixes.setdefault(row["id"], row | {"openConfig": row.get("openConfig") or ""})
    for weapon in tables["Weapon"]:
        for affix in weapon.get("skillAffix", []):
            if row := affixes.get(affix):
                found.setdefault(row["openConfig"], (f"weapon:{weapon['id']}", weapon["nameTextMapHash"]))
    for relic in tables["ReliquarySet"]:
        for row in tables["EquipAffix"]:
            if row["id"] == relic.get("equipAffixId") and row.get("openConfig"):
                found.setdefault(row["openConfig"], (f"set:{relic['setId']}", row["nameTextMapHash"]))
    for resonance in tables["TeamResonance"]:
        found.setdefault(resonance["openConfig"], ("resonance", resonance["nameTextMapHash"]))
    for effect, (origin, name) in SHARED.items():
        texts = (int(h) for h, text in english.items() if text == name)
        if text := min(texts, default=None):
            found[effect] = (origin, text)
    found.pop("", None)
    return found


def main():
    commit = sys.argv[1] if len(sys.argv) > 1 else None
    paths = [ABILITIES + p for p in PLACES] + [TALENTS, *TABLES.values(), *text_files()]
    with source(commit, paths) as game:
        effects = [c for place in PLACES for c in configs(game.root / ABILITIES / place)]
        talents = [c for c in configs(game.root / TALENTS) if isinstance(c, dict)]
        tables = {name: game.read(path) for name, path in TABLES.items()}
        texts = {language: game.text(language) for language in LANGUAGES}
        commit = game.commit

    known = sources(tables, texts["en"])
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

    out, names = {}, {}
    for config in effects:
        for entry in config if isinstance(config, list) else []:
            ability = entry.get("Default") or entry
            name = ability.get("abilityName")
            steps, used = {}, set()
            # The game numbers these steps in alphabetical order.
            for step, (_, modifier) in enumerate(sorted((ability.get("modifiers") or {}).items())):
                properties = dict(modifier.get("properties") or {})
                if ratio := own_damage(modifier):
                    properties[OWN_DAMAGE] = ratio
                props = {prop: formula(value) for prop, value in properties.items() if stat(prop)}
                if not props:
                    continue
                params = [part for value in props.values() for part in value if isinstance(part, str)]
                groups = [group for p in params for group in setters.get((name, p), [])]
                groups = groups or [name] * (name in known) or setters.get((name, None), [])
                group = min(groups, key=lambda g: ORDER.index(known[g][0].split(":")[0]), default=None)
                if not group and not re.match(OWN, name):
                    continue
                steps[step] = {"props": props}
                # Otherwise, the same step again takes the place of the one before.
                if (modifier.get("stacking") or "").startswith("Multiple"):
                    steps[step]["stacks"] = True
                used.update(params)
                if group:
                    steps[step]["from"], text = known[group]
                    steps[step]["name"] = text
                    names[text] = None
            if steps:
                # A parameter that is zero here is set by the game while playing.
                params = {p: v for p, v in (ability.get("abilitySpecials") or {}).items() if p in used and v}
                out[name] = {"params": params, "steps": steps}
    write(out, names, texts, commit)


def write(out, names, texts, commit):
    def dump(path, value):
        text = json.dumps(value, ensure_ascii=False, separators=(",", ":"))
        path.write_text(text.replace("}},\"", "}},\n\"") + "\n", "utf-8")

    props = {p for effect in out.values() for s in effect["steps"].values() for p in s["props"]}
    stats = {prop: stat(prop) for prop in sorted(props)}
    dump(DATA / "buffs.json", {"commit": commit, "stats": stats, "effects": dict(sorted(out.items()))})
    for language, text in texts.items():
        found = {str(h): text.get(str(h), "") for h in sorted(names)}
        dump(DATA / language / "buffs.json", {h: t for h, t in found.items() if t and "{" not in t})
    steps = [s for effect in out.values() for s in effect["steps"].values()]
    print(f"{len(out)} effects, {len(steps)} steps, {sum('from' in s for s in steps)} with a source")


if __name__ == "__main__":
    main()
