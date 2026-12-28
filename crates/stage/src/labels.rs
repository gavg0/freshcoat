//! What stands under the tiles: when each comes up, or its name.

use std::collections::HashMap;

use freshcoat_kit::{Mode, PictureID};
use gpui::{App, SharedString};

use crate::{
    look::{name_of, times},
    page::{Scene, StagePage},
};

type Labels = HashMap<PictureID, (SharedString, bool)>;

impl StagePage {
    pub(crate) fn labels(&self, scene: &Scene, cx: &App) -> Labels {
        let (all, model) = (&scene.all, self.model.read(cx));
        let names = |up: Option<&PictureID>| -> Labels {
            all.pictures.iter().map(|id| (id.clone(), (name_of(model, id).into(), up == Some(id)))).collect()
        };
        if all.mode == Mode::Single {
            return names(all.single.as_ref().or(all.pictures.first()));
        }
        // Nothing comes at a time while one stays.
        if let Some(stays) = &scene.stays {
            let mut labels = names(None);
            labels.insert(stays.slot.picture.clone(), ("stays".into(), true));
            return labels;
        }
        let film = self.film(scene, cx);
        let times = times(all, &film, &scene.waiting.pictures, |id| name_of(model, id));
        let lifted = self.lifted_ids();
        if !lifted.is_empty() && !all.interval.random && scene.waiting.pictures.is_empty() {
            let now = times.iter().position(|(_, is_now)| *is_now);
            return self.times_beside(&all.pictures, &lifted, times.iter().map(|(text, _)| text.as_str().into()).collect(), now);
        }
        all.pictures.iter().cloned().zip(times.into_iter().map(|(text, is_now)| (text.into(), is_now))).collect()
    }

    /// While some are sorted the times stay where they are, counted from the picture that is up, and the pictures move.
    fn times_beside(&self, all: &[PictureID], lifted: &[PictureID], times: Vec<SharedString>, now: Option<usize>) -> Labels {
        let mut order: Vec<&PictureID> = all.iter().filter(|id| !lifted.contains(id)).collect();
        if let Some(gap) = self.gap {
            let gap = gap.min(order.len());
            order.splice(gap..gap, lifted);
        }
        let up = now.map(|now| (now, order.iter().position(|id| **id == all[now])));
        let (first, up) = match up {
            Some((now, Some(at))) => (now, at),
            // The one that is up is taken out: what comes next isn't known before it is let go.
            Some((now, None)) => (now, now),
            None => (0, 0),
        };
        let count = order.len().max(1);
        let time = |slot: usize| times.get((first + (slot + count - up % count) % count) % times.len().max(1)).cloned().unwrap_or_default();
        order.iter().enumerate().map(|(slot, id)| ((*id).clone(), (time(slot), now.is_some() && slot == up))).collect()
    }
}
