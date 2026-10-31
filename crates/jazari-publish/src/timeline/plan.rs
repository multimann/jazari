//! Instance continuity and depth planning for one timeline.
//!
//! # Continuity (MANIFEST, `continuity`)
//!
//! For two consecutive keyframes K -> K' of a layer (K' starts where K
//! ends), Flash 8 walks K's slots bottom to top; each symbol instance
//! continues the first slot of K', after the previous match, with the same
//! library item, behaviour, instance name, instance script and (buttons)
//! track-as-menu. Filters, blend modes and colour effects do not matter.
//! A matched pair is one *object*: it keeps its depth and its identity, so
//! the display list moves it instead of placing it again. A text continues
//! a text with the same character. Shapes and morphs never continue (the
//! display list swaps a shape for the one that lands on its depth with
//! *Replace*, as Flash does). Matching by position, a longest common
//! subsequence or a walk over K' all disagree with Flash 8 (`c03`, `c16`,
//! `c26`, `c27`); Animate CC agrees with the walk on every transition of a
//! private lesson file.
//!
//! # Depths
//!
//! Depths are planned per object over its whole life, as Flash 8 does
//! (`tools/oracle/continuity-model.py`). Objects are taken in stacking
//! order (layers bottom first as [`mask::plan_layers`] orders them, then
//! slot order), and each gets the lowest depth that is at least the depth
//! plus need of every object directly below it at any frame of its life.
//! So a kept instance keeps its depth while a new one is placed under it
//! (`c06`: `[A] -> [B, A]`). A new slot that takes the place of an
//! unmatched old one, between the same matched neighbours, gets at least
//! the old one's depth (`c07`-`c09`, `c28` keep the depth). A slot needs
//! one depth, a flattened graphic its symbol's need (a sub-band).
//!
//! A mask group (the mask layer and the layers it masks) gets an extra,
//! empty *cap* object per mask object, stacked right above the masked
//! layers while the mask lives: everything above the group lies above the
//! cap, and the mask clips up to the depth below it.
//!
//! What is not Flash's: movie clips and buttons reserve one depth (Flash 8
//! reserves at least two, so its depth numbers are larger), and a graphic
//! with several keyframes is one object while it continues (Flash 8 plans
//! it frame by frame). Only scripts that read depths can tell.

use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use jazari_xfl::model::{SymbolKind, Timeline};
use swf::CharacterId;

use super::{Expanded, Item, Target, expand, item_need, layer_items};
use crate::context::{Ctx, Scope};
use crate::mask::{self, LayerRole};

/// The published layers of a timeline and where their slots go.
#[derive(Debug)]
pub struct TimelinePlan {
    /// Published layers, bottom first (the order of [`mask::plan_layers`]).
    pub layers: Vec<PlannedLayer>,
    /// Total number of depths the timeline needs.
    pub need: u32,
}

/// One published layer.
#[derive(Debug)]
pub struct PlannedLayer {
    /// Index into `Timeline::layers`.
    pub layer: usize,
    /// The layer's role.
    pub role: LayerRole,
    /// Per keyframe (index into `Layer::frames`), per slot of its expansion.
    pub slots: Vec<Vec<Slot>>,
    /// For a mask layer, per keyframe: the clip depth of its element,
    /// relative to the base, or `None` when nothing it masks takes a depth
    /// while it shows (it is then left out).
    pub clips: Vec<Option<u32>>,
    /// The motion guide layer that guides it ([`Timeline::guide_of`], found
    /// once: the walk up a chain of folders is not repeated every frame).
    pub guide: Option<usize>,
}

/// Where one slot of a keyframe goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    /// Its object: the chain of slots that continue one another across
    /// consecutive keyframes (an id unique within the timeline).
    pub object: u32,
    /// Its depth, relative to the timeline's base depth.
    pub offset: u32,
}

/// What decides whether a slot continues a slot of the previous keyframe.
#[derive(Debug, PartialEq, Eq, Hash)]
enum Key<'a> {
    /// A text: the same character, the same name.
    Text(CharacterId, Option<&'a str>),
    /// A symbol instance.
    Symbol {
        item: &'a str,
        kind: SymbolKind,
        name: Option<&'a str>,
        script: Option<u64>,
        track_as_menu: bool,
    },
}

/// The continuity key of a slot; `None` for shapes and morphs, which never
/// continue.
fn key(item: &Item) -> Option<Key<'_>> {
    match item {
        Item::Shape { .. } | Item::Morph(_) => None,
        Item::Text { char, name, .. } => Some(Key::Text(*char, name.as_deref())),
        Item::Instance(ii) => Some(Key::Symbol {
            item: &ii.inst.library_item,
            kind: ii.inst.kind,
            name: ii.inst.name.as_deref().filter(|n| !n.is_empty()),
            script: ii.script_hash,
            // Only a button's definition depends on it.
            track_as_menu: matches!(ii.target, Target::Button { .. }) && ii.inst.track_as_menu,
        }),
    }
}

/// Flash 8's matching between consecutive keyframes: pairs `(old slot, new
/// slot)`, both increasing (see the module docs).
pub fn match_keyframes(old: &Expanded, new: &Expanded) -> Vec<(usize, usize)> {
    // Where each key occurs in `new`, ascending: the first occurrence after
    // the previous match is a binary search, not a scan (a scan is
    // quadratic on large keyframes whose slots do not match).
    let mut at: HashMap<Key<'_>, Vec<usize>> = HashMap::new();
    for (j, item) in new.items.iter().enumerate() {
        if let Some(k) = key(item) {
            at.entry(k).or_default().push(j);
        }
    }
    let mut pairs = Vec::new();
    let mut from = 0;
    for (i, item) in old.items.iter().enumerate() {
        let Some(found) = key(item).and_then(|k| at.get(&k)) else {
            continue;
        };
        if let Some(&j) = found.get(found.partition_point(|&j| j < from)) {
            pairs.push((i, j));
            from = j + 1;
        }
    }
    pairs
}

/// One object while planning.
pub struct Obj {
    /// Depths it takes.
    need: u32,
    /// The object whose depth it inherits as a minimum.
    inherit: Option<u32>,
}

/// The objects of one layer's slots, per keyframe; new objects are added
/// to `objs`. Planning expands every keyframe, which builds the sprites
/// they hold and plans their timelines: [`super::timeline_plan`] and this
/// are on that recursive path, so they keep their stack frames small.
pub fn layer_objects(
    ctx: &mut Ctx<'_>,
    tl: &Timeline,
    lp: &mask::LayerPlan,
    scope: &Scope,
    objs: &mut Vec<Obj>,
) -> Vec<Vec<u32>> {
    let count = tl.layers.get(lp.layer).map_or(0, |l| l.frames.len());
    let mut per_kf: Vec<Vec<u32>> = Vec::with_capacity(count);
    let mut prev: Option<Rc<Expanded>> = None;
    for ki in 0..count {
        let exp = match lp.role {
            LayerRole::Content => expand(ctx, tl, lp.layer, ki, scope),
            LayerRole::Mask { .. } => layer_items(ctx, tl, lp.layer, &lp.role, ki, scope),
        };
        let mut needs = Vec::with_capacity(exp.items.len());
        for item in &exp.items {
            needs.push(item_need(ctx, item));
        }
        let ids = attach(
            tl,
            lp.layer,
            ki,
            prev.as_deref(),
            &exp,
            &per_kf,
            &needs,
            objs,
        );
        per_kf.push(ids);
        prev = Some(exp);
    }
    per_kf
}

/// The objects of keyframe `ki`'s slots (expanded as `exp`, with depth
/// needs `needs`): the objects they continue from the previous keyframe
/// (`prev`, whose objects are the last of `per_kf`) when it ends where this
/// one starts, or new objects added to `objs`.
#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn attach(
    tl: &Timeline,
    layer: usize,
    ki: usize,
    prev: Option<&Expanded>,
    exp: &Expanded,
    per_kf: &[Vec<u32>],
    needs: &[u32],
    objs: &mut Vec<Obj>,
) -> Vec<u32> {
    let frames = tl.layers.get(layer).map_or(&[][..], |l| &l.frames[..]);
    let adjacent = ki > 0
        && frames
            .get(ki - 1)
            .zip(frames.get(ki))
            .is_some_and(|(a, b)| a.end() == b.index);
    let links = match (prev, per_kf.last()) {
        (Some(pexp), Some(pids)) if adjacent => link(pexp, exp, pids),
        _ => vec![Link::New(None); exp.items.len()],
    };
    links
        .into_iter()
        .enumerate()
        .map(|(j, l)| match l {
            Link::Same(id) => id,
            Link::New(inherit) => {
                objs.push(Obj {
                    need: needs.get(j).copied().unwrap_or(0),
                    inherit,
                });
                u32::try_from(objs.len() - 1).unwrap_or(u32::MAX)
            }
        })
        .collect()
}

/// How a slot relates to the previous keyframe.
#[derive(Debug, Clone, Copy)]
enum Link {
    /// It continues this object.
    Same(u32),
    /// It is a new object, inheriting the depth of this one as a minimum.
    New(Option<u32>),
}

/// The links of keyframe `new`'s slots to keyframe `old`, whose slots are
/// the objects `old_ids`: matches (see [`match_keyframes`]), and between two
/// matched pairs new slots take over the unmatched old slots in order (gap
/// inheritance).
#[inline(never)]
fn link(old: &Expanded, new: &Expanded, old_ids: &[u32]) -> Vec<Link> {
    let n = new.items.len();
    let mut links = vec![Link::New(None); n];
    let pairs = match_keyframes(old, new);
    for &(i, j) in &pairs {
        if let Some(&id) = old_ids.get(i) {
            links[j] = Link::Same(id);
        }
    }
    let mut lo = (0, 0);
    for &(i1, j1) in pairs.iter().chain(std::iter::once(&(old.items.len(), n))) {
        for (i, j) in (lo.0..i1).zip(lo.1..j1) {
            links[j] = Link::New(old_ids.get(i).copied());
        }
        lo = (i1 + 1, j1 + 1);
    }
    links
}

/// Adds the mask caps, assigns the depths and builds the plan.
#[inline(never)]
pub fn finish(
    tl: &Timeline,
    roles: Vec<mask::LayerPlan>,
    ids: Vec<Vec<Vec<u32>>>,
    mut objs: Vec<Obj>,
) -> TimelinePlan {
    // One empty cap per mask object.
    let mut caps: HashMap<u32, u32> = HashMap::new();
    for (pi, lp) in roles.iter().enumerate() {
        if matches!(lp.role, LayerRole::Mask { .. }) {
            for &m in ids[pi].iter().filter_map(|s| s.first()) {
                caps.entry(m).or_insert_with(|| {
                    objs.push(Obj {
                        need: 0,
                        inherit: None,
                    });
                    u32::try_from(objs.len() - 1).unwrap_or(u32::MAX)
                });
            }
        }
    }
    let below = stacking(tl, &roles, &ids, &caps);
    let offsets = assign_depths(&objs, &below);
    let need = objs
        .iter()
        .zip(&offsets)
        .map(|(o, d)| d.saturating_add(o.need))
        .max()
        .unwrap_or(0);
    let layers = roles
        .into_iter()
        .zip(ids)
        .map(|(lp, per_kf)| {
            let clips = match lp.role {
                LayerRole::Mask { .. } => per_kf
                    .iter()
                    .map(|s| {
                        let m = *s.first()?;
                        let cap = offsets[*caps.get(&m)? as usize];
                        let top = offsets[m as usize].saturating_add(objs[m as usize].need);
                        (cap > top).then(|| cap - 1)
                    })
                    .collect(),
                LayerRole::Content => Vec::new(),
            };
            let slots = per_kf
                .into_iter()
                .map(|s| {
                    s.into_iter()
                        .map(|object| Slot {
                            object,
                            offset: offsets[object as usize],
                        })
                        .collect()
                })
                .collect();
            PlannedLayer {
                layer: lp.layer,
                guide: tl.guide_of(lp.layer),
                role: lp.role,
                slots,
                clips,
            }
        })
        .collect();
    TimelinePlan { layers, need }
}

/// Pairs `(below, above)` of objects directly on top of each other at some
/// frame. The stacks only change where a keyframe starts.
fn stacking(
    tl: &Timeline,
    roles: &[mask::LayerPlan],
    ids: &[Vec<Vec<u32>>],
    caps: &HashMap<u32, u32>,
) -> HashSet<(u32, u32)> {
    let mut starts: Vec<u32> = roles
        .iter()
        .filter_map(|lp| tl.layers.get(lp.layer))
        .flat_map(|l| l.frames.iter().map(|f| f.index))
        .collect();
    starts.sort_unstable();
    starts.dedup();
    let slots_at = |pi: usize, t: u32| -> &[u32] {
        tl.layers
            .get(roles[pi].layer)
            .and_then(|l| l.keyframe_index_at(t))
            .and_then(|ki| ids[pi].get(ki))
            .map_or(&[][..], Vec::as_slice)
    };
    let mut pairs = HashSet::new();
    let mut stack: Vec<u32> = Vec::new();
    for t in starts {
        stack.clear();
        let mut pi = 0;
        while pi < roles.len() {
            match &roles[pi].role {
                LayerRole::Content => {
                    stack.extend_from_slice(slots_at(pi, t));
                    pi += 1;
                }
                LayerRole::Mask { masked } => {
                    let mask = slots_at(pi, t);
                    stack.extend_from_slice(mask);
                    // The masked layers follow their mask (plan_layers).
                    let mut k = 1;
                    while k <= masked.len()
                        && roles.get(pi + k).is_some_and(|r| {
                            r.role == LayerRole::Content && masked.contains(&r.layer)
                        })
                    {
                        stack.extend_from_slice(slots_at(pi + k, t));
                        k += 1;
                    }
                    if let Some(cap) = mask.first().and_then(|m| caps.get(m)) {
                        stack.push(*cap);
                    }
                    pi += k;
                }
            }
        }
        for w in stack.windows(2) {
            if w[0] != w[1] {
                pairs.insert((w[0], w[1]));
            }
        }
    }
    pairs
}

/// The lowest depth of every object that lies at or above the depth plus
/// need of every object directly below it, and at or above the depth it
/// inherits. Objects are taken in an order where everything below an
/// object comes first; should the relation hold a cycle (it cannot for
/// order-preserving matches), the lowest open object is taken anyway.
fn assign_depths(objs: &[Obj], below: &HashSet<(u32, u32)>) -> Vec<u32> {
    let n = objs.len();
    let mut ups: Vec<Vec<u32>> = vec![Vec::new(); n];
    let mut downs: Vec<Vec<u32>> = vec![Vec::new(); n];
    let mut open = vec![0usize; n];
    let mut edges: Vec<&(u32, u32)> = below.iter().collect();
    edges.sort_unstable();
    for &&(b, a) in &edges {
        ups[b as usize].push(a);
        downs[a as usize].push(b);
        open[a as usize] += 1;
    }
    for (o, obj) in objs.iter().enumerate() {
        if let Some(i) = obj.inherit {
            ups[i as usize].push(o as u32);
            open[o] += 1;
        }
    }
    let mut depth: Vec<Option<u32>> = vec![None; n];
    let mut queue: VecDeque<u32> = (0..n).filter(|&o| open[o] == 0).map(|o| o as u32).collect();
    let mut done = 0;
    let mut next_forced = 0;
    while done < n {
        let o = match queue.pop_front() {
            Some(o) => o as usize,
            None => {
                // A cycle: take the lowest object not placed yet.
                while depth[next_forced].is_some() {
                    next_forced += 1;
                }
                next_forced
            }
        };
        if depth[o].is_some() {
            continue;
        }
        let mut d = 0u32;
        for &b in &downs[o] {
            if let Some(bd) = depth[b as usize] {
                d = d.max(bd.saturating_add(objs[b as usize].need));
            }
        }
        if let Some(i) = objs[o].inherit
            && let Some(id) = depth[i as usize]
        {
            d = d.max(id);
        }
        depth[o] = Some(d);
        done += 1;
        for &u in &ups[o] {
            let u = u as usize;
            open[u] = open[u].saturating_sub(1);
            if open[u] == 0 && depth[u].is_none() {
                queue.push_back(u as u32);
            }
        }
    }
    depth.into_iter().map(Option::unwrap_or_default).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(need: u32, inherit: Option<u32>) -> Obj {
        Obj { need, inherit }
    }

    #[test]
    fn depths_follow_every_frame_of_an_objects_life() {
        // c06: [A] -> [B, A]. A (0) lives on both keyframes, B (1) only on
        // the second, under A: A must sit above B from the start.
        let objs = [obj(1, None), obj(1, None)];
        let below = HashSet::from([(1, 0)]);
        assert_eq!(assign_depths(&objs, &below), vec![1, 0]);
    }

    #[test]
    fn a_replacing_object_inherits_the_old_depth() {
        // c28-like: X (1) sits above W (0); Y (2) replaces X on the next
        // keyframe while W is gone: Y keeps X's depth.
        let objs = [obj(3, None), obj(1, None), obj(1, Some(1))];
        let below = HashSet::from([(0, 1)]);
        assert_eq!(assign_depths(&objs, &below), vec![0, 3, 3]);
    }

    #[test]
    fn cycles_do_not_hang() {
        let objs = [obj(1, None), obj(1, None)];
        let below = HashSet::from([(0, 1), (1, 0)]);
        let d = assign_depths(&objs, &below);
        assert_eq!(d.len(), 2);
    }
}
