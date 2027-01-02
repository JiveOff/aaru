"""The cooldowns of the characters' talents, and who can shorten them, for build_damage.py."""

import re

from formulas import dicts, names, tokens

CHANGES = ("ModifyAvatarSkillCD", "ModifySkillCD", "ModifySkillCDByModifierCountMixin")
# A share less on every cooldown of who has the effect.
RATIO = "Actor_SkillCDMinusRatio"
SLOTS = {2: "skill", 5: "burst"}


def shortens(formulas, config):
    """Whether a weapon or a set of artifacts changes the cooldowns of who wears it."""
    given = (a.get("abilityName") for a in formulas.open.get(config, []))
    parts = [formulas.open.get(config, []), *(formulas.worn.get(name) or {} for name in given)]
    return any(part.get("$type") in CHANGES for side in parts for part in dicts(side))


def cooldowns(formulas, avatars, depots, skills, constellations, key):
    """By talent: its cooldown, and the characters who can shorten it, with the constellation needed."""
    found, owners, anyone = {}, {}, {"skill": set(), "burst": set()}
    for a in avatars:
        depot = depots[a["skillDepotId"]]
        if "energySkill" not in depot:
            continue
        owners[a["iconName"].removeprefix("UI_AvatarIcon_")] = key(a)
        main = {depot["energySkill"]: "burst", depot["skills"][1]: "skill"}
        for id_ in [*depot["skills"], depot["energySkill"], *depot.get("subSkills", [])]:
            skill = skills.get(id_, {})
            icon = (skill.get("skillIcon") or "")[:8]
            kind = main.get(id_) or {"Skill_S_": "skill", "Skill_E_": "burst"}.get(icon)
            if kind and skill.get("cdTime", 0) >= 1:
                entry = {"of": key(a), "kind": kind, "seconds": skill["cdTime"]}
                if (charges := skill.get("maxChargeNum", 1)) > 1:
                    entry["charges"] = charges
                if skill.get("ignoreCDMinusRatio"):
                    entry["fixed"] = True
                found.setdefault(id_, entry)

    def owner(name):
        # The longest: some names start with another.
        named = [config for config in owners if re.search(rf"(^|_){config}(_|$)", name)]
        return owners[max(named, key=len)] if named else None

    def note(name, change, needed):
        id_, who = change.get("skillID"), owner(name)
        if not who:
            return
        if id_ in found:
            found[id_].setdefault("shortened", set()).add((who, needed))
        for slot in change.get("skillSlot", []) if not id_ else []:
            if slot in SLOTS:
                anyone[SLOTS[slot]].add((who, needed))

    number = {c["openConfig"]: c["talentId"] % 10 for c in constellations if c.get("openConfig")}
    given = {}
    for config, actions in formulas.open.items():
        for action in actions:
            if action.get("$type") in ("ModifyAbility", "AddAbility"):
                part = (action.get("abilityName"), action.get("paramSpecial"))
                given.setdefault(part, set()).add(number.get(config, 0))
        for change in dicts(actions):
            if change.get("$type") in CHANGES:
                note(config, change, number.get(config, 0))

    def needed(name, amount):
        """The constellation without which the ability or its amount is not there."""
        by = [given.get((name, None), {0})]
        start = formulas.abilities[name].get("abilitySpecials") or {}
        by += [
            given.get((name, param), {0}) | ({0} if start.get(param) else set())
            for param in names(tokens(amount))
        ]
        return max(min(numbers) for numbers in by)

    for name, ability in formulas.abilities.items():
        for part in dicts(ability):
            if part.get("$type") in CHANGES:
                note(name, part, needed(name, part.get("cdDelta")))
            elif RATIO in part and not isinstance(part[RATIO], dict):
                level = needed(name, part[RATIO])
                note(name, {"skillSlot": list(SLOTS)}, level)
    for entry in found.values():
        if "shortened" in entry:
            entry["shortened"] = sorted(entry["shortened"])
    return {"talents": found, "anyone": {kind: sorted(who) for kind, who in anyone.items()}}
