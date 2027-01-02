//! 動く立ち絵の、レイヤーとの結び付き。動きの計算そのものは`gd-rig`にある。

pub use gd_rig::*;

use crate::{Document, Id, Layer};

/// 役割を決める相手になるレイヤーか。仕上げは、絵の全体に掛かるので除く。
fn takes_role(l: &Layer) -> bool {
    l.finish().is_none()
}

impl Document {
    /// 自分か、クリッピングの土台か、外側のフォルダに付けた役割。
    pub fn role_of(&self, id: Id) -> Option<Role> {
        let l = self.layer(id)?;
        if l.role.is_some() {
            return l.role;
        }
        let p = self.place(id)?;
        let list = match p.parent {
            Some(i) => self.layer(i)?.children(),
            None => &self.screen(p.screen)?.layers,
        };
        let base = list[..p.index].iter().rev().find(|b| !b.clip).filter(|_| l.clip).and_then(|b| b.role);
        base.or_else(|| self.role_of(p.parent?))
    }

    /// 役割がまだないレイヤーを、名前から決める。決めた数を返す。
    pub fn guess_roles(&mut self, screen: Id) -> usize {
        let Some(s) = self.screen_mut(screen) else { return 0 };
        let mut n = 0;
        s.layers.iter_mut().for_each(|l| {
            l.visit_mut(&mut |l| {
                if l.role.is_none() && !l.name.is_empty() && takes_role(l) {
                    l.role = Role::guess(&l.name);
                    n += l.role.is_some() as usize;
                }
            })
        });
        n
    }

    /// 役割が決まっていない、見えている絵のレイヤー。下から順に並ぶ。
    pub fn unassigned(&self, screen: Id) -> Vec<Id> {
        let mut out = vec![];
        fn walk(d: &Document, list: &[Layer], one: bool, out: &mut Vec<Id>) {
            // 切り替える物は、今は隠れていても使う
            for l in list.iter().filter(|l| (l.visible || one && l.is_option()) && takes_role(l)) {
                if l.is_folder() {
                    walk(d, l.children(), l.is_variant(), out);
                } else if d.role_of(l.id).is_none() {
                    out.push(l.id);
                }
            }
        }
        if let Some(s) = self.screen(screen) {
            walk(self, &s.layers, false, &mut out);
        }
        out
    }

    /// 動く立ち絵で切り替えられる差分。
    pub fn switches(&self, screen: Id) -> Vec<Switch> {
        self.variants(screen).into_iter().map(|v| Switch { face: self.is_face_switch(v.folder), id: v.folder, name: v.name, options: v.options, now: v.now }).collect()
    }
    /// 顔の差分か。服などの差分は、表情とは別に切り替える。
    pub fn is_face_switch(&self, folder: Id) -> bool {
        let Some(l) = self.layer(folder) else { return false };
        let (mut face, mut body) = (self.role_of(folder).is_some_and(Role::on_head), false);
        l.children().iter().for_each(|c| {
            c.visit(&mut |c| match c.role {
                Some(r) if r.on_head() && !matches!(r, Role::HairFront | Role::HairSide | Role::HairBack | Role::HairPin | Role::Ear | Role::Glasses) => face = true,
                Some(r) if r != Role::Still => body = true,
                _ => {}
            })
        });
        face && !body
    }
    /// 選べる表情。手で決めていなければ、顔の差分から作る。
    pub fn feels(&self, screen: Id) -> Vec<Feel> {
        if let Some(f) = self.screen(screen).and_then(|s| s.motion.as_ref()?.feels.clone()) {
            return f;
        }
        let faces: Vec<Switch> = self.switches(screen).into_iter().filter(|s| s.face && s.options.len() > 1).collect();
        if faces.is_empty() {
            return plain_feels();
        }
        let mut out: Vec<Feel> = vec![];
        for s in &faces {
            // ふだん見せている物を、始めに置く
            let (now, rest): (Vec<_>, Vec<_>) = s.options.iter().partition(|o| Some(o.0) == s.now);
            for (id, name) in now.into_iter().chain(rest) {
                let name = if faces.len() > 1 { format!("{} {name}", s.name) } else { name.clone() };
                let free = (1..).map(|n| if n == 1 { name.clone() } else { format!("{name}{n}") }).find(|n| !out.iter().any(|f| f.name == *n)).unwrap_or(name);
                out.push(Feel { name: free, pick: vec![(s.id, Some(*id))], ..Default::default() });
            }
        }
        out
    }
    /// 場面の表。
    pub fn cues(&self, screen: Id) -> Vec<Cue> {
        self.screen(screen).and_then(|s| s.motion.as_ref()?.cues.clone()).unwrap_or_else(cues)
    }
    /// 立ち絵が、場面に合わせて動くための一式。
    pub fn script(&self, screen: Id) -> Script {
        let m = self.screen(screen).and_then(|s| s.motion.clone()).unwrap_or_default();
        let mut takes = presets();
        takes.extend(m.takes);
        Script { takes, feels: self.feels(screen), cues: self.cues(screen), switches: self.switches(screen), tune: m.tune }
    }
}
