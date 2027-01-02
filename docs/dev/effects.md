# Reactions and buffs

Who triggered a reaction, and who buffs whom.

## Reactions

- The player's client reports each one (`[reaction]` in `protocol.toml`), with the
  character who triggered it. Checked against the game's own counter in the
  Miliastra Wonderland's DPS test, on 2026-12-27: 48 Stellar-Conducts, with the same
  count for each of the four characters.
- Only triggers are counted, not the damage ticks that follow.
- Elements merely applied to an enemy use the same message, with other numbers.
- Lunar-Charged (40) and Lunar-Bloom (41) were checked the same way on 2026-12-28.
- Never seen: Lunar-Crystallize. Its number is unknown, as for Stellar Swirl, so both
  are told by their two elements. Any other new number shows as "Unknown reaction".
- `Fight::triggered_by` gives the hit that triggered a reaction: about 90% of them have
  exactly the time of a hit of the same character on the same enemy.
- `Fight::reaction_behind` names the damage of Swirl, Stellar Swirl, Overloaded, Superconduct and
  Shatter, which the packets send without any effect, object or step: a hit like that,
  of the right element, at most 200 ms after the reaction of the same character. It came
  within 150 ms for 272 of the 279 that match in shared fights. In one of them, 5 Stellar
  Swirls of 5 have their Anemo hit 29 to 140 ms later. Without a reaction just before, a hit
  that the enemy deals to itself is a tick of Burning or Electro-Charged. Those dealt by an
  object of the world have its effect (`Reaction::of_effect`): the seed of Stellar Swirl, the
  cores of Bloom, Hyperbloom and Burgeon, the cloud of Lunar-Charged, and the crystals of
  Lunar-Crystallize (`MoonCrystallize_Water_Totem`, 120 hits in two shared fights). Nobody owns
  Shatter's damage, nor some Swirls: those go by the enemy, and stay without a character. Shatter's
  was seen once: 5,729 Physical, 124 ms after it. Burgeon's is a Dendro hit under the name of the
  Pyro attack that made the core burst: all of Xiangling's and Durin's in the
  shared fights. In the game's data, Stellar-Conduct only puts down its field, and Lunar-Bloom only its cores: neither hurts by itself. Nor do Crystallize, Frozen and
  Quicken; Vaporize, Melt, Aggravate and Spread raise the hit that triggers them.
- `Hit::direct`: the reaction that an attack counts as, read for each hit, as one name often covers
  hits that count and hits that do not. The `ability_place` of a hit is one action of its ability
  (`place` in `tools/build_direct.py`), and the game's data has a tag on it: `MoonOvergrowDamage`,
  `MoonShockDamage`, `MoonCrystallizeWaterDamage`, `StarSuperconductor...` or `StarSwirl...`. Proven
  on recordings: all of Lauma's `ElementalArt_Hold` at 66075 (ordinary) are between 262 and 5,554,
  those at 262683 (Lunar-Bloom) above 81,180. The amounts agree too for
  Nefer, Columbina, Flins, Ineffa, Anastasya, Danica, Odette and Sandrone; the other characters are only known from the data. An object whose hits have no name goes by its
  type. Saved fights do not have it. The export has it in `counts_as`, with the damage of the
  reactions themselves.
- Burgeon and Hyperbloom were seen on 2026-12-28. Other players' reactions in co-op are
  not counted.
- Electro-Charged and Burning tick with the enemy itself as the attacker and the world
  as the caster. The same message says who owns them (`owned` in `[reaction]`): the
  last owner told for that reaction and that enemy, in the order of the packets, not by
  timestamp. The last character who triggered the reaction is often the wrong one.
- Checked against the damage per character of the same DPS test, on 2026-12-28. The 44
  Electro-Charged ticks of a first fight and the 2 of a second go to the right
  character, and the totals match to the unit. For Burning, 35 ticks in one fight: Nahida
  is exact, Xiangling is 2,514 too high out of 693,426, not explained. A burning enemy
  sometimes names itself as the owner (3 ticks): they go to the last character told.
- A Swirl hurts the swirled enemy the same way, told apart by the number of the world's
  effect (`swirls`). Seen on 2026-12-28, 59 Hydro Swirls on five enemies: each one names
  its owner just before. It sends two reaction numbers, 22 then 18: only the second one
  is counted. The hit on the enemies around names the character as the attacker: with
  Hydro it deals no damage. In a log of Sucrose's Cryo Swirls shared by Shizuka, it does,
  and the attacker on the swirled enemy is the world: both forms are handled.
- Lunar-Charged and Lunar-Bloom hits already name their character: the totals of two
  fights are the game's.
- The fight export has one `reaction` event for each trigger.

## Auras

`crates/aaru-core/src/combat/auras.rs`, in `Fight.auras` and the `aura` events of the fight export. What is
left of each element on an enemy, in U (the game counts 25 for 1U). Not shown anywhere yet.

- The player's client works the auras out and reports them to the server, all in command 6247:
  - kind 1, as for buffs: the aura starts or ends. It is an effect of the world
    (`ElementAbility_StickWater`...), without an amount;
  - kind 7, just before the start: a value shared by the enemy's effects gives the amount
    (`Ability_StickWater_Durability`: 20 for 1U, 40 for 2U). It is only sent when it changes: the
    last one holds for the next start. The names come from `ConfigAbility_Element.json`;
  - kind 16 (`timer` in `[effect]`): what is left and how much goes away in a second, here in the
    game's own amounts instead of percents. Sent when the element is put again, when a reaction takes
    some, and when hits slow it down.
- Nothing is sent while it goes down by itself, nor always when it reaches zero.
- At the start, the rate is worked out from the durations of the same file: 7 s, plus 2.5 s for each U
  of the attack; Quicken 6 s, plus 5 s for each U left. Frozen starts at 0.4 U per second, and the
  game sends its rate again about every 0.3 s, as it climbs. Burning is 2 U and does not go down.
- Electro-Charged is an effect of its own (`ElementAbility_Electric`), left out: Hydro and Electro
  each keep their aura.
- Not read: the elements of an enemy that appears with some already.

## Buffs

`crates/aaru-core/src/combat/buffs.rs`, in `Fight.buffs`. Shown below the DPS chart, on the same axis, and
under a hit once clicked (`crates/aaru/src/view/buffs.rs`).

- `[effect]` in `config/protocol.toml` (command 6247, kind 1) reports each step of an
  effect put on someone or taken off. The two are paired by target and `instance`. The
  caster is named: that is who gives the buff.
- When the caster is not the target, the packet also gives the stats and their final
  amounts. A stat without an amount is zero: that part is not active.
- That also covers what enemies put on characters, when it changes a stat. States without
  a stat (frozen, burning, energy drained...) are not shown. The game's data does not name
  these effects: `DEBUFFS` in `tools/build_buffs.py` does, one by one, and the others show
  the enemy's name. Seen on 2026-12-28: the Radiant Moongecko's Radiant Cocoon, -100% CRIT
  Rate and -40% healing received. Its -50% damage comes from the game's data.
- When a character buffs itself, there is no amount. It is worked out from the formulas
  of `data/buffs.json` (`tools/build_buffs.py`, public game data) and the parameters sent
  with each ability (command 27029, then kinds 4, 6 and 7 of 6247). If one is missing,
  the buff shows without a number, never with a guess.
- Yelan's dice are an object that the game never announces: only their count of seconds is told,
  by `changed_param` on the dice, from 1 to 14 (2027-01-02). The rest of the formula of Adapt With
  Ease comes from her talent, see `NEVER_TOLD` in `tools/build_buffs.py`.
- Some formulas need an amount shared by the effects of a character that never changes, so no
  report tells it: it only comes with the character (`shared_param` of `[entity]`, when the team is
  sent or at a swap) or among its effects in 27029. Anastasya's first passive and constellation on
  herself had no amount for that reason.
- `analyze <capture> --buffs x` compares both ways on effects where the packets give the
  amounts. On the 8 captures of 2026-12-27 and 28 that had some: none wrong, 0 to 30%
  per capture could not be worked out.
- Some effects raise the damage themselves, without touching a stat (`ModifyDamageMixin`
  in the game data: Furina's burst, Mavuika's passive, Yelan's, the Geo resonance...).
  The packets never tell that part, even when they give the stats: it is always worked
  out, from `bonuses` in `data/buffs.json`, and kept in `Buff`s of its own (`bonus`).
- These bonuses can be for some attacks, some elements, on or off the field only
  (`Scope`, `Limits`). The kind of each attack comes from `attacks` and `gadgets`
  (projectiles) in the same file. When
  a hit can be of several kinds and not all count, the bonus is not shown on it.
- `limits()` in `tools/build_buffs.py` reads what each bonus needs. What it cannot read is left
  out, and **listed when the script runs**: 38 on 7.3. Read that list after each update.
  - A test on a value of the character (`when`) is only trusted for `KNOWN_VALUES`: others are
    not known to be sent each time they change. Those bonuses are shown without an amount
    (`unsure`): Itto's combo, Skirk's rifts, Candace's second passive.
  - Raiden Shogun's skill goes by the energy that the burst of each character needs: a stat of the
    game, except for Varesa and Flins, whose second burst costs less.
  - A limit on an amount is written as two bonuses with opposite tests: Alyosha's 200% recharge.
  - `reactions`: only for their damage (Lauma's burst, Anastasya's constellation 2). The packets
    do not tell it from the other hits, so a bonus of this kind shows on each hit of the right
    element, and its hits are not counted. Illuga's burst also has an amount for attacks, from the
    same count: those attacks are counted, Zibai's Lunar ones among them, not the damage of the
    reaction itself (the Moondrifts). Checked on two shared fights with constellation 2, which
    answers every 7th: 24 of 24.
  - A plunge has hits on the way down and one at the end, and the packets give the same effect to
    both: a bonus for the end only, such as Xianyun's, is `some_attacks` and shows on no hit.
- "Elevated" damage is a property of its own (`...EffectFactor`), which the packets tell like
  any other: `<reaction>_elevation`. Seen in a shared fight, without its name then: Anastasya's
  constellation 2, whose 5% explains the amounts of her team's Stellar-Conducts.
- Some are for a number of hits: Shenhe's quills, Vodyanitsa's skill (25 for the character
  on the field, 10 for the others). The packets give the number at the start and never
  what is left, so `Fight::takers` counts the hits since it was given. Vodyanitsa's skill
  confirms it on 11 reserves emptied in two captures: the game takes the effect off when
  the count says so, up to 93 ms before it tells the last hit (`LAST_HIT_MS`). It can
  also be up to 0.5 s late. Shenhe and Yun Jin are in no capture.
- Vodyanitsa's skill goes to Stellar Swirl instead for some characters
  (`_ABILITY_Vodyanitsa_StarSwirl_AlterMark`).
- Amounts that depend on a character's stats (`FIGHT_PROP_*`) use the latest `[stats]`.
- Those do not have the EM that buffs add, and the game works out the bonuses on hits at each of
  them: Aaru adds it, and works them out again when it changes (`give_with_new_mastery`), with the
  same count. Checked on two shared fights with Illuga: 816 EM, then 936 and 1,127 with buffs, give
  the damage of every normal attack of Zibai. The ATK and DEF of whoever gives a bonus still are
  those out of a fight.
- Stellar-Conduct's field (`TeamAbility_StarSuperconductor`): the game sends the number of stacks
  to each character (`_StarSuperconductor_AllCountGV_OnAvatar`, 0 to 12), then puts the effect
  back, about every 4 s. The amounts come from two tables of the game's data (`FIELD_TABLES` in
  `tools/build_buffs.py`): Cryo and Electro damage, and the multiplier of the reaction. The
  number can be sent twice at once, one apart: the last one counts. Checked on two captures: 31
  pairs of hits before and after a change have exactly the ratio of the multipliers. The 20 to
  40% bonus was not checked alone, and co-op was not seen.
- Cryo resonance needs Cryo or Frozen on the enemy (`on_cryo`), as do Blizzard Strayer and Kaeya's
  constellation 1: `Combat::cryo`
  follows `ElementAbility_Ice` and `ElementAbility_Freeze` on each enemy. It is read when the
  player's client sends the hit: by the server's echo, it has changed for 1 hit in 6. The Cryo of
  the hit itself comes after it, so it does not count. On 1,470 hits, such targets give 11 to 12
  points more CRIT Rate; Electro on them, none.
  On the timeline, its line only marks the hits of the character that got it
  (`Fight::presence`): a tester took a bar over the whole fight for a bonus that never stops.
- Some bonuses need more than a kind of hit (`Only`; what they need is in `data/buffs.json`),
  mostly Hexerei's. None was seen in a capture. Their amount must be known: Mona has the step of
  her constellation 4 without having it.
  - `against`: the enemy must be under another effect. The game tests a value that this effect
    sets on it (`ENEMY_VALUES` in `tools/build_buffs.py`): Mona's constellations 4 and 6, Venti's 6.
  - `made_by`: the game goes by a tag or a type of attack, which the packets do not give, so it
    is for the effects whose hits all have it. Albedo's blossoms, Nicole's projections (not the
    Pyro ones of her burst, which also hits once by itself), Razor's wolf (by its animations,
    `events`), Navia's blade, Dehya's field.
  - `boosted`: the reaction that raises the hit. Mona's stars, all used by one Vaporize.
  - `enemy`: its HP, or an element on it that is not followed (Lyney's passive, Dragon's Bane, the
    second half of Blizzard Strayer). On the timeline, never behind a hit.
  - Left out: Klee's constellation 4 (two attacks, one without the bonus).
- The team's resonances start in command 27029, with the abilities, not in 6247. So do a few
  effects that a teammate gives (Mona's constellation 4).
- What a zone gives to those who are in it when it appears comes in 22324 (`[first_effects]`), not in
  6247: Bennett's burst on himself, Yelan's on her, Xiangling's constellation 6, Kazuha's
  constellation 2.
- Furina's burst: each time the count changes, kind 4 gives it, then the effect is taken
  off and put back on everyone. A line whose amount changed shows the highest, marked
  "(max)"; a hit shows the amount of its moment.
- Reactions and team effects (Superconduct, Moonsign) name nobody.
- Nor do the effects of domains, the Spiral Abyss and events (origin `ley_line`). Each row of
  `DungeonLevelEntityConfigData` links a text of the game to an effect: those with a text get its
  title, the name of the Abyss's blessing, or "Ley Line Disorder" (`ley_lines` in
  `tools/build_buffs.py`). Their usual amounts and durations are in
  `AbilityOverrideExcelConfigData`. The rows of the halves of an Abyss floor have no
  `levelConfigName`: they hold the name of the effect themselves, in a field without a readable name. Seen on 2027-01-02 in a 7.3 domain (+20% ATK, +40% Stellar
  reactions, one effect on each character). The others are only known from the data.
- The benedictions that the player chooses in the Spiral Abyss (origin `benediction`, with the
  game's ID) come from `TowerBuffExcelConfigData`, then `BuffExcelConfigData` and
  `ItemAbilities.json`. They have no name: their text is shown. The server
  puts them on the team, as it does for food. Food was seen on a recording (22 messages): its effect
  comes in the usual report (command 6247, kind 1), with the hash of its name, no caster, no amount,
  and `server` in its head. Benedictions come the same way, with their amount: seen in the Abyss on
  2027-01-02 (Elemental Mastery +80 on both teams and in the next chamber, ATK +20%), 60 to
  120 ms after command 5339.
- The server numbers its effects on a character apart from the game's (`instance` of `[effect]`):
  both start from 1. Mixed up, the end of a talent's effect took a benediction off.
- When the team is sent again (loading screen, restarted challenge), the game puts the
  effects back on it without ending the old ones: those are forgotten.
- The name's hash comes with each start, also when a projectile or a summon is the
  caster (1,844 of 1,844 in five captures); the ability's number is only a fallback. Some
  gadgets are said to have `Unique_AbilityCrash` (collision damage, no stat) in place of
  the real effect: never seen as the effect of a buff. If it happens, the buff keeps its
  amounts and its character, without a name.
- Effects are followed outside fights too (`Combat::buffs`): a fight starts with those still
  active on its first hit, each with the time when it was given. One that resumes gets what
  was given in between (`buffs::catch_up`), and those that ended meanwhile end then. A buff
  already over on the first hit is left out.
- Some effects are taken off and put back every second: gaps under 300 ms are ignored.
  An amount replaced within 5 ms by another of the same effect is left out: when a shared effect
  changes, each share moves in turn.
- Nicole's weapon gives the character on the field the half meant for the others every half
  second, and takes it off at once. The overlay leaves out what had no duration, and only adds
  to an amount what stays for 300 ms.
- What is left of a buff (`Buff::time_left`, for the overlay only, never saved): the start of
  a buff does not tell, but the game's data gives a duration (`lasts` in `data/buffs.json`),
  sometimes with a parameter of the ability.
  - One given again while it lasts has no new start. Another report does tell: `timer` in
    `[effect]`, with what is left in percent and how fast it goes (`Combat::timer`). Some, as Nicole's weapon,
    count seconds instead, one a second: the whole is then the duration of the data. It also
    comes when hits slow the effect down. Until the first one, the duration of the data
    counts. On a fight recorded on 2026-12-30 (Nefer, Lauma, Columbina, Nahida), 23 of the 24
    buffs with a duration were given again, and their rings ended up to 22 s too early; the
    last report gives the real end of all 24, within 0.31 s. Without a rate, it is a gauge,
    such as the shield of an Abyss Lector.
  - Many steps have none, or are given again as they change: Furina's bonus at each count,
    Nicole's +600 ATK, then +300 more after 3 s on the field. The step that gives them has the
    real one: `driver`, found by following who gives what in the game's data. `Combat::started`
    remembers when that step was put on. Deduced from the data: compare it with the game.
  - `driver` also goes through what a step gives to whoever is on the field
    (`CurLocalAvatarMixinV2`).
  - Under 3 s (`ZONE_MS`), it is a zone that gives it again: nothing is shown, except when the
    zone itself is the `driver`.
  - A step given again without a packet is not known: once its time is over, it is shown
    without a time for as long as it is there.
- The stats of the attacker at a hit (`Fight::figures`, `buffs/figures.rs`) are shown above
  these buffs: those of the gear saved with the fight, plus the buffs active on them. No
  gear saved, no stats.
  - The game's `[stats]` only follow the buffs for the max HP: ATK and Elemental Mastery stay
    as out of a fight, seen on five recordings. Only Mavuika's C2, which raises the base ATK,
    moves the ATK. So the HP are the game's, and the rest is worked out.
  - Some fights, the Stygian's among them, give 20% of base HP, ATK and DEF without telling.
    When the game's HP are exactly that much above ours, the ATK and DEF get it too. No buff of
    the list explains it, so a line under the stats says it.
  - A bonus for some attacks or for a number of hits only is left to the list below. A buff
    without an amount is left out, and its stat marked `+ ?`.
  - A buff that Aaru did not read is missing here too.
- Limits: the buffs of a hit are those active when it lands, while the game sometimes
  keeps the stats of the cast. The damage of a reaction counts as the attack that made
  it when both come from the same effect. Bennett's burst was seen in a real fight on
  2026-12-28 (+897 ATK), not compared with the amount the game shows.
