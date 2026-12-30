//! The characters to raise, in the order the player chose.

use aaru_core::account::planner::{self, Goal, Plan};

use crate::accounts::{self, Files};
use crate::engine::Model;

impl Model {
    /// The goals not reached yet, and what each of them still needs.
    pub fn plans(&self) -> Vec<(&Goal, Plan)> {
        self.plans_and(None)
    }

    /// The same, along with this character's goal even if it is reached.
    pub fn plans_and(&self, avatar: Option<u64>) -> Vec<(&Goal, Plan)> {
        let plans = planner::plan(&self.goals, &self.roster, &self.prices);
        let plans = self.goals.iter().zip(plans);
        plans
            .filter(|(goal, plan)| !plan.reached() || Some(goal.avatar) == avatar)
            .collect()
    }

    pub fn goal(&self, avatar: u64) -> Option<&Goal> {
        self.goals.iter().find(|goal| goal.avatar == avatar)
    }

    /// Replaces this character's goal, or adds it at the end.
    pub fn set_goal(&mut self, goal: Goal) {
        match self.goals.iter_mut().find(|g| g.avatar == goal.avatar) {
            Some(old) => *old = goal,
            None => {
                self.drop_reached(None);
                self.goals.push(goal);
            }
        }
        self.goals_changed();
    }

    pub fn remove_goal(&mut self, avatar: u64) {
        self.goals.retain(|goal| goal.avatar != avatar);
        self.goals_changed();
    }

    /// Puts a goal before or after its neighbour.
    pub fn move_goal(&mut self, avatar: u64, up: bool) {
        // Those reached are not shown: the neighbour would be one of them.
        self.drop_reached(Some(avatar));
        let mut shown = Vec::new();
        for (goal, _) in self.plans_and(Some(avatar)) {
            shown.push(goal.avatar);
        }
        let Some(place) = shown.iter().position(|shown| *shown == avatar) else {
            return;
        };
        let other = if up {
            place.checked_sub(1)
        } else {
            Some(place + 1)
        };
        let Some(other) = other.and_then(|other| shown.get(other)) else {
            return;
        };
        let index = |avatar| self.goals.iter().position(|goal| goal.avatar == avatar);
        if let Some((a, b)) = index(avatar).zip(index(*other)) {
            self.goals.swap(a, b);
            self.goals_changed();
        }
    }

    fn drop_reached(&mut self, except: Option<u64>) {
        let plans = planner::plan(&self.goals, &self.roster, &self.prices);
        let mut plans = plans.into_iter();
        let roster = &self.roster;
        self.goals.retain(|goal| {
            let reached = plans.next().is_none_or(|plan| plan.reached());
            // Nothing is known of an upcoming character without a connection.
            !reached || Some(goal.avatar) == except || roster.character(goal.avatar).is_none()
        });
    }

    /// Saved right away: with no capture going on, nothing else would.
    fn goals_changed(&mut self) {
        if self.persistent
            && self.uid.is_some()
            && let Some(path) = accounts::file(self.uid, accounts::GOALS)
            && let Ok(json) = serde_json::to_vec(&self.goals)
        {
            accounts::write(Files {
                files: vec![(path, json)],
                fights: None,
            });
        }
        self.touch();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn keeps_the_order_chosen_and_forgets_what_is_reached() {
        let mut model = Model::new(&Settings::default()).unwrap();
        let character = |avatar: u64, level: u32| {
            serde_json::json!({
                "avatar": avatar, "guid": avatar, "level": level, "ascension": 6,
                "constellations": 0, "friendship": 1, "depot": 201, "talents": [1, 1, 1],
                "base_talents": [1, 1, 1], "stats": {}, "equipped": [],
            })
        };
        let (ayaka, jean, lisa) = (10000002, 10000003, 10000006);
        model.roster = serde_json::from_value(serde_json::json!({
            "characters": [character(ayaka, 80), character(jean, 81), character(lisa, 90)],
            "items": {},
        }))
        .unwrap();
        let goal = |avatar| Goal {
            avatar,
            level: 90,
            depot: 201,
            talents: [1; 3],
            weapon: None,
        };
        for avatar in [ayaka, lisa, jean] {
            model.set_goal(goal(avatar));
        }
        let order = |model: &Model| -> Vec<u64> {
            let plans = model.plans().into_iter();
            plans.map(|(goal, _)| goal.avatar).collect()
        };
        assert_eq!(order(&model), [ayaka, jean]);
        model.move_goal(jean, true);
        assert_eq!(order(&model), [jean, ayaka]);
        assert_eq!(model.goals.len(), 2);
        // Already first.
        model.move_goal(jean, true);
        assert_eq!(order(&model), [jean, ayaka]);
        model.set_goal(Goal {
            level: 81,
            ..goal(jean)
        });
        assert_eq!(order(&model), [ayaka]);
        assert!(model.goal(jean).is_some());
        // Still there while being set.
        assert_eq!(model.plans_and(Some(jean)).len(), 2);
        model.move_goal(jean, false);
        assert!(model.goal(jean).is_some());
        model.remove_goal(jean);
        assert!(model.goal(jean).is_none());

        // An upcoming character, whose price is not known at the moment.
        model.set_goal(goal(ayaka));
        model.set_goal(goal(19999999));
        model.set_goal(goal(jean));
        assert_eq!(order(&model), [ayaka, jean]);
        model.move_goal(jean, true);
        assert_eq!(order(&model), [jean, ayaka]);
        assert!(model.goal(19999999).is_some());
    }
}
