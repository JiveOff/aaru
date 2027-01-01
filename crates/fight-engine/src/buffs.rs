//! Buffs that their character can give. Their length is not checked: the file does not
//! tell how long each one should last.

use crate::file::{Buff, File, What};
use crate::report::{Check, Problem, Topic};

pub fn check(file: &File) -> Check {
    let mut check = Check::new(Topic::Buffs);
    for (index, event) in file.events.iter().enumerate() {
        let What::Buff(buff) = &event.what else {
            continue;
        };
        let needed = buff
            .origin_id
            .filter(|_| buff.origin.as_deref() == Some("constellation"));
        let has = constellation(file, buff);
        let problem = match (needed, has) {
            _ if buff.until.is_some_and(|until| until < event.t) => Some(Problem::EndsBeforeStart),
            (Some(needed), Some(has)) if needed > u64::from(has) => {
                Some(Problem::MissingConstellation { needed, has })
            }
            _ => None,
        };
        let told = match needed {
            Some(_) => has.is_some(),
            None => buff.until.is_some(),
        };
        if problem.is_some() || told {
            check.note(Some((index, event.t)), problem);
        } else {
            check.unchecked += 1;
        }
    }
    check
}

fn constellation(file: &File, buff: &Buff) -> Option<u32> {
    let from = buff.from.as_ref()?;
    let member = file.team.iter().find(|m| m.name == *from)?;
    let key = member.key.as_ref()?;
    let build = file.build.as_ref()?;
    let character = build.characters.iter().find(|c| c.key == *key)?;
    Some(character.constellation)
}
