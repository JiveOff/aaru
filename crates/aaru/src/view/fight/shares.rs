//! Who did what: damage of each character, and enemies.

use aaru_core::combat::Share;
use aaru_core::combat::reactions::Reaction;

use crate::view::*;

/// Room for the HP of a test dummy: hundreds of millions, twice.
const HP_WIDTH: f32 = 200.;

impl Stats {
    pub(super) fn shares(
        &self,
        mut shares: Vec<Share>,
        mut reactions: Vec<(Source, Vec<(Reaction, usize)>)>,
        total: f64,
        seconds: f64,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let total = total.max(1.0);
        let seconds = seconds.max(1.0);
        let best = shares.first().map_or(1.0, |s| s.damage.max(1.0));
        // Some only trigger reactions, without dealing any damage.
        for (source, _) in &reactions {
            if !shares.iter().any(|s| s.source == *source) {
                shares.push(Share::new(*source));
            }
        }
        v_flex()
            .child(section(text.menu.characters))
            .child(
                row()
                    .text_size(px(11.))
                    .text_color(theme::muted())
                    .child(div().flex_1().child(text.name))
                    .child(cell(80.).child(text.damage))
                    .child(cell(64.).child(text.dps))
                    .child(cell(56.).child(text.share))
                    .child(cell(56.).child(text.fight.hits))
                    .child(cell(64.).child(text.crits))
                    .child(cell(72.).child(text.best)),
            )
            .children(shares.into_iter().map(|share| {
                let own = reactions.iter().position(|(s, _)| *s == share.source);
                let own = own.map(|index| reactions.swap_remove(index).1);
                self.share(&share, own, (best, total, seconds), cx)
            }))
    }

    /// `best`: the damage of the first one, for the length of the bars.
    fn share(
        &self,
        share: &Share,
        reactions: Option<Vec<(Reaction, usize)>>,
        (best, total, seconds): (f64, f64, f64),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = self.text();
        let known = share.source != Source::Unattributed;
        let color = if known {
            theme::accent()
        } else {
            theme::muted()
        };
        let origins = share.origins.iter().map(|(origin, damage)| {
            h_flex()
                .gap_2()
                .child(dot(theme::origin(*origin)))
                .child(text.origin(*origin))
                .child(
                    div()
                        .text_color(theme::secondary())
                        .child(text.number(*damage)),
                )
                .child(text.percent(damage / share.damage.max(1.0)))
        });
        let origins = known.then_some(origins).into_iter().flatten();
        let mut own = reactions.unwrap_or_default();
        // The damage can outlast the count, as for a reaction from before the fight.
        for (reaction, _) in &share.reactions {
            if !own.iter().any(|(r, _)| r == reaction) {
                own.push((*reaction, 0));
            }
        }
        let triggered = (!own.is_empty()).then(|| self.triggered(share, own));
        let details = (known || triggered.is_some()).then(|| {
            h_flex()
                .pl(px(56.))
                .pr_5()
                .pb_2()
                .gap_x_4()
                .flex_wrap()
                .text_size(px(12.))
                .text_color(theme::muted())
                .children(origins)
                .children(triggered)
        });
        let line = row()
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_3()
                    .child(match share.source {
                        Source::Avatar { avatar, .. } => portrait(avatar, 24.).into_any_element(),
                        _ => Icon::new(IconName::Sparkles)
                            .size(px(14.))
                            .mx(px(5.))
                            .text_color(theme::muted())
                            .into_any_element(),
                    })
                    .child(
                        div()
                            .w(px(190.))
                            .truncate()
                            .child(self.source(share.source)),
                    )
                    .child(bar((share.damage / best) as f32, color)),
            )
            .child(cell(80.).child(text.number(share.damage)))
            .child(cell(64.).child(text.number(share.damage / seconds)))
            .child(cell(56.).child(text.percent(share.damage / total)))
            .child(cell(56.).child(share.hits.to_string()))
            .child(cell(64.).child(text.percent(share.crits as f64 / share.hits.max(1) as f64)))
            .child(cell(72.).child(text.number(f64::from(share.best))));
        let owned = match share.source {
            Source::Avatar {
                avatar, team: true, ..
            } => Some(avatar),
            _ => None,
        };
        let id = ("share", share.source.entity().unwrap_or_default());
        press_if(owned.is_some(), id, self.source(share.source))
            .flex_col()
            .items_stretch()
            .when_some(owned, |this, avatar| {
                this.on_click(cx.listener(move |this, _, window, cx| {
                    this.open_played(avatar, window, cx);
                }))
            })
            .flex_shrink_0()
            .hover(|style| style.bg(theme::hover()))
            .child(line)
            .children(details)
    }

    /// Always on a line of its own.
    fn triggered(&self, share: &Share, own: Vec<(Reaction, usize)>) -> impl IntoElement + use<> {
        let text = self.text();
        h_flex()
            .w_full()
            .gap_x_4()
            .flex_wrap()
            .children(own.into_iter().map(|(reaction, count)| {
                let dealt = share.reactions.iter().find(|(r, _)| *r == reaction);
                let dealt = dealt.map(|(_, damage)| {
                    let amount = div().text_color(theme::secondary());
                    h_flex()
                        .pl_1()
                        .gap_2()
                        .child(amount.child(text.number(*damage)))
                        .child(text.percent(damage / share.damage.max(1.0)))
                });
                h_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_color(theme::reaction(reaction))
                            .child(text.reaction(reaction)),
                    )
                    .when(count > 0, |this| this.child(format!("×{count}")))
                    .children(dealt)
            }))
    }

    /// What the enemies' shields took, below the characters: in total, then by whom.
    pub(super) fn absorbed(&self, fight: &Fight) -> Option<impl IntoElement + use<>> {
        let text = self.text();
        let counted = self.settings.count_shields;
        let shares = fight.absorbed_shares();
        let total = fight.total_absorbed();
        let best = shares.iter().map(|s| s.best).fold(0.0, f32::max);
        let crits: usize = shares.iter().map(|s| s.crits).sum();
        let hits = fight.absorbed.len();
        (hits > 0).then(|| {
            v_flex()
                .flex_shrink_0()
                .text_color(theme::muted())
                .child(
                    row()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_3()
                                .child(Icon::new(IconName::Shield).size(px(14.)))
                                .child(text.fight.absorbed)
                                .child(div().text_size(px(12.)).child(if counted {
                                    text.fight.in_dps
                                } else {
                                    text.fight.not_in_dps
                                })),
                        )
                        .child(cell(80.).child(text.number(total)))
                        .child(cell(64.).child("–"))
                        .child(cell(56.).child("–"))
                        .child(cell(56.).child(hits.to_string()))
                        .child(cell(64.).child(text.percent(crits as f64 / hits as f64)))
                        .child(cell(72.).child(text.number(best.into()))),
                )
                .child(
                    h_flex()
                        .pl(px(46.))
                        .pr_5()
                        .pb_2()
                        .gap_4()
                        .flex_wrap()
                        .text_size(px(12.))
                        .children(shares.into_iter().map(|share| {
                            h_flex()
                                .gap_2()
                                .children(match share.source {
                                    Source::Avatar { avatar, .. } => Some(portrait(avatar, 16.)),
                                    _ => None,
                                })
                                .child(self.source(share.source))
                                .child(
                                    div()
                                        .text_color(theme::secondary())
                                        .child(text.number(share.damage)),
                                )
                        })),
                )
        })
    }

    /// Damage the enemies dealt to themselves, below the characters.
    pub(super) fn self_inflicted(&self, fight: &Fight) -> Option<impl IntoElement + use<>> {
        let text = self.text();
        (!fight.self_inflicted.is_empty()).then(|| {
            row()
                .text_color(theme::muted())
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_3()
                        .child(Icon::new(IconName::ShieldOff).size(px(14.)))
                        .child(text.fight.self_inflicted)
                        .child(div().text_size(px(12.)).child(text.fight.not_in_dps)),
                )
                .child(cell(80.).child(text.number(fight.total_self_inflicted())))
                .child(cell(64.).child("–"))
                .child(cell(56.).child("–"))
                .child(cell(56.).child(fight.self_inflicted.len().to_string()))
                .child(cell(64.).child("–"))
                .child(cell(72.).child("–"))
        })
    }

    /// Resistances are those of now during the fight, and the usual ones after it: the
    /// buffs and the details of each hit tell the rest.
    pub(super) fn enemies(&self, fight: &Fight, live: bool) -> impl IntoElement {
        let text = self.text();
        v_flex()
            .child(section(text.enemies))
            .children(fight.targets().into_iter().map(|id| {
                let enemy = fight.enemies.get(&id);
                let hp = enemy.and_then(|e| e.hp);
                let max = fight.max_hp(id);
                let ratio = match (hp, max) {
                    (Some(hp), Some(max)) if max > 0.0 => hp / max,
                    _ => 0.0,
                };
                let dead = hp == Some(0.0);
                let line = row()
                    .id(("enemy", id))
                    .hover(|style| style.bg(theme::hover()))
                    .when(dead, |this| this.text_color(theme::muted()))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_3()
                            .child(
                                Icon::new(if dead {
                                    IconName::Skull
                                } else {
                                    IconName::Crosshair
                                })
                                .size(px(14.))
                                .text_color(theme::muted()),
                            )
                            .child(div().w(px(190.)).truncate().child(self.fighter(enemy)))
                            .child(bar(ratio, theme::red())),
                    )
                    .child(
                        cell(72.).text_color(theme::muted()).children(
                            enemy
                                .and_then(|e| e.level)
                                .map(|level| format!("{} {level}", text.level)),
                        ),
                    )
                    .child(cell(HP_WIDTH).child(match (hp, max) {
                        (Some(hp), Some(max)) => {
                            format!(
                                "{} / {}",
                                text.number(f64::from(hp)),
                                text.number(f64::from(max))
                            )
                        }
                        _ => "–".into(),
                    }));
                let resists = enemy.and_then(|e| e.resists);
                v_flex()
                    .flex_shrink_0()
                    .child(line)
                    .children(resists.map(|values| {
                        // Under the enemy's name.
                        let now = fight.resists(id, i64::MAX).filter(|_| live);
                        self.resists(id, values, now).pl(px(46.)).pr_5().pb(px(8.))
                    }))
            }))
    }
}
