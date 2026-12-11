//! Mod-side safe wrapper over [`SimCtxV1`] — how gameplay callbacks read and
//! act on the running simulation. Compiled into the mod; never crosses the
//! boundary itself.

use std::mem::size_of;

use crate::{
    AttackTypeV1, BuffV1, CcV1, CooldownV1, EntityHandleV1, EntityKindV1, EntityViewV1,
    EntityViewVtableV1, FrameVtableV1, KillLogV1, LaneV1, PlayerHandleV1, ProjectileHandleV1,
    ProjectileInfoV1, SimCtxV1, SimVtableV1, SkillSlotV1, StatV1,
};

/// Size-guarded view over the per-callback simulation context. Valid only
/// inside the callback that received it.
pub struct StableSim<'a> {
    raw: *mut SimCtxV1,
    _marker: std::marker::PhantomData<&'a mut SimCtxV1>,
}

impl<'a> StableSim<'a> {
    /// # Safety
    /// `raw` must point at a live `SimCtxV1` for the duration of the callback.
    pub unsafe fn from_raw(raw: *mut SimCtxV1) -> Option<Self> {
        if raw.is_null() {
            return None;
        }
        if (*raw).size < size_of::<SimCtxV1>() {
            return None;
        }
        Some(Self { raw, _marker: std::marker::PhantomData })
    }

    fn sim(&self) -> *const SimVtableV1 {
        unsafe { (*self.raw).sim }
    }

    fn state(&self) -> *mut std::ffi::c_void {
        unsafe { (*self.raw).state }
    }

    // -- game state --

    pub fn tick(&self) -> usize {
        slot!(self.sim(), SimVtableV1, tick).map_or(0, |f| unsafe { f(self.state()) })
    }

    pub fn seed(&self) -> u64 {
        slot!(self.sim(), SimVtableV1, seed).map_or(0, |f| unsafe { f(self.state()) })
    }

    pub fn score_diff(&self, team: usize) -> i32 {
        slot!(self.sim(), SimVtableV1, score_diff).map_or(0, |f| unsafe { f(self.state(), team) })
    }

    pub fn is_end(&self) -> bool {
        slot!(self.sim(), SimVtableV1, is_end).map_or(false, |f| unsafe { f(self.state()) })
    }

    // -- entities --

    /// 游戏这边是从头数一遍（O(n)）。顺便记下这一帧的单位数：变了，[`StableSim::entity_at`] 的名单就作废（合集 11-27 加，
    /// 见 entity_list.rs）。
    pub fn entity_count(&self) -> usize {
        let n = self.raw_entity_count();
        crate::entity_list::counted(self.state() as usize, self.seed(), self.tick(), n);
        n
    }

    /// 第 index 个单位。游戏的 entity_at(i) 每次从头数 i 步；这里同一个 state + 种子、同一帧、单位数没变时查这一帧的名单
    /// （按编号排序），见 entity_list.rs（合集 11-27 加）。
    pub fn entity_at(&self, index: usize) -> Option<StableEntity<'_, 'a>> {
        let handle = crate::entity_list::handle_at(
            self.state() as usize,
            self.seed(),
            self.tick(),
            index,
            || self.raw_entity_count(),
            |i| self.raw_entity_at(i),
            |h| self.raw_entity_is_valid(h),
        );
        self.entity(handle)
    }

    fn raw_entity_count(&self) -> usize {
        slot!(self.sim(), SimVtableV1, entity_count).map_or(0, |f| unsafe { f(self.state()) })
    }

    fn raw_entity_at(&self, index: usize) -> EntityHandleV1 {
        slot!(self.sim(), SimVtableV1, entity_at).map_or(EntityHandleV1::NULL, |f| unsafe { f(self.state(), index) })
    }

    fn raw_entity_is_valid(&self, handle: EntityHandleV1) -> bool {
        slot!(self.sim(), SimVtableV1, entity_is_valid).map_or(false, |f| unsafe { f(self.state(), handle) })
    }

    pub fn get_entity(&self, id: usize) -> Option<StableEntity<'_, 'a>> {
        self.entity(EntityHandleV1::from_id(id))
    }

    pub fn entity(&self, handle: EntityHandleV1) -> Option<StableEntity<'_, 'a>> {
        self.raw_entity_is_valid(handle).then_some(StableEntity { sim: self, handle })
    }

    // -- players --

    pub fn player_count(&self) -> usize {
        slot!(self.sim(), SimVtableV1, player_count).map_or(0, |f| unsafe { f(self.state()) })
    }

    pub fn player_at(&self, index: usize) -> Option<StablePlayer<'_, 'a>> {
        let handle = slot!(self.sim(), SimVtableV1, player_at)
            .map_or(PlayerHandleV1::NULL, |f| unsafe { f(self.state(), index) });
        self.player(handle)
    }

    pub fn get_player(&self, id: usize) -> Option<StablePlayer<'_, 'a>> {
        self.player(PlayerHandleV1::from_id(id))
    }

    pub fn player(&self, handle: PlayerHandleV1) -> Option<StablePlayer<'_, 'a>> {
        let valid = slot!(self.sim(), SimVtableV1, player_is_valid)
            .map_or(false, |f| unsafe { f(self.state(), handle) });
        valid.then_some(StablePlayer { sim: self, handle })
    }

    // -- combat actions --

    /// Deals damage through the engine's own attack pipeline: armor/magic
    /// resist, crit, damage/tank statistics, kill and assist credit, item and
    /// buff procs, lifesteal and reflect, and the damage number in the client.
    /// `ad`/`ap` are the raw pre-mitigation amounts.
    pub fn deal_damage(
        &mut self,
        attacker: usize,
        target: usize,
        ad: usize,
        ap: usize,
        attack_type: AttackTypeV1,
    ) {
        if let Some(f) = slot!(self.sim(), SimVtableV1, deal_damage) {
            unsafe { f(self.state(), attacker, target, ad, ap, attack_type.code()) }
        }
    }

    /// Subtracts HP with no mitigation, statistics or kill credit — for mods
    /// that model their own damage math. Prefer [`StableSim::deal_damage`].
    pub fn deal_damage_raw(
        &mut self,
        attacker: usize,
        target: usize,
        ad: usize,
        ap: usize,
        attack_type: AttackTypeV1,
    ) {
        if let Some(f) = slot!(self.sim(), SimVtableV1, deal_damage_raw) {
            unsafe { f(self.state(), attacker, target, ad, ap, attack_type.code()) }
        }
    }

    pub fn heal(&mut self, caster: usize, target: usize, amount: usize) {
        if let Some(f) = slot!(self.sim(), SimVtableV1, heal) {
            unsafe { f(self.state(), caster, target, amount) }
        }
    }

    pub fn add_buff(&mut self, target: usize, buff: &BuffV1) {
        if let Some(f) = slot!(self.sim(), SimVtableV1, add_buff) {
            unsafe { f(self.state(), target, buff) }
        }
    }

    pub fn apply_cc(&mut self, target: usize, cc: &CcV1) {
        if let Some(f) = slot!(self.sim(), SimVtableV1, apply_cc) {
            unsafe { f(self.state(), target, cc) }
        }
    }

    // -- direct mutation (custom-mode building blocks) --

    /// Sets current HP directly (no damage attribution — use `deal_damage`
    /// when the change should show up in kill logs/stats).
    pub fn entity_set_hp(&mut self, entity_id: usize, hp: usize) -> bool {
        slot!(self.sim(), SimVtableV1, entity_set_hp)
            .map_or(false, |f| unsafe { f(self.state(), EntityHandleV1::from_id(entity_id), hp) })
    }

    /// Teleports the entity.
    pub fn entity_set_pos(&mut self, entity_id: usize, x: u64, y: u64) -> bool {
        slot!(self.sim(), SimVtableV1, entity_set_pos)
            .map_or(false, |f| unsafe { f(self.state(), EntityHandleV1::from_id(entity_id), x, y) })
    }

    /// Replaces the entity's base stat block (buffs still apply on top).
    pub fn entity_set_base_stat(&mut self, entity_id: usize, stat: &StatV1) -> bool {
        slot!(self.sim(), SimVtableV1, entity_set_base_stat).map_or(false, |f| unsafe {
            f(self.state(), EntityHandleV1::from_id(entity_id), stat)
        })
    }

    pub fn player_set_gold(&mut self, player_id: usize, gold: usize) -> bool {
        slot!(self.sim(), SimVtableV1, player_set_gold)
            .map_or(false, |f| unsafe { f(self.state(), PlayerHandleV1::from_id(player_id), gold) })
    }

    /// Saturating gold delta (negative floors at zero).
    pub fn player_add_gold(&mut self, player_id: usize, delta: i64) -> bool {
        slot!(self.sim(), SimVtableV1, player_add_gold)
            .map_or(false, |f| unsafe { f(self.state(), PlayerHandleV1::from_id(player_id), delta) })
    }

    /// Ends the match immediately with the given winner.
    pub fn force_end(&mut self, blue_win: bool) {
        if let Some(f) = slot!(self.sim(), SimVtableV1, force_end) {
            unsafe { f(self.state(), blue_win) }
        }
    }

    /// Queues a registered native effect (by name) to fire `delay_ticks`
    /// from now with the given caster and input.
    pub fn queue_effect(
        &mut self,
        effect_name: &str,
        attack_type: AttackTypeV1,
        caster_id: usize,
        input: &crate::InputTargetV1,
        delay_ticks: usize,
    ) -> bool {
        slot!(self.sim(), SimVtableV1, queue_effect).map_or(false, |f| unsafe {
            f(
                self.state(),
                effect_name.as_ptr(),
                effect_name.len(),
                attack_type.code(),
                caster_id,
                input,
                delay_ticks,
            )
        })
    }

    // ---- ABI level 6 ----

    /// Plays a named view effect at `input` (entity or position). `range`/`radius`/
    /// `time` mirror `.data_champion` `ViewEffect`; 0 when unused.
    pub fn play_view_effect(
        &mut self,
        name: &str,
        caster_id: usize,
        input: &crate::InputTargetV1,
        range: u64,
        radius: u64,
        time: u64,
    ) -> bool {
        slot!(self.sim(), SimVtableV1, play_view_effect).map_or(false, |f| unsafe {
            f(self.state(), name.as_ptr(), name.len(), caster_id, input, range, radius, time)
        })
    }

    /// Plays a named sound at `input` (entity or position) inside the match.
    pub fn play_sfx(&mut self, name: &str, caster_id: usize, input: &crate::InputTargetV1) -> bool {
        slot!(self.sim(), SimVtableV1, play_sfx)
            .map_or(false, |f| unsafe { f(self.state(), name.as_ptr(), name.len(), caster_id, input) })
    }

    /// Hides the entity for `ticks` (enemies lose vision and targeting).
    pub fn entity_set_invisible(&mut self, entity_id: usize, ticks: usize) -> bool {
        slot!(self.sim(), SimVtableV1, entity_set_invisible)
            .map_or(false, |f| unsafe { f(self.state(), EntityHandleV1::from_id(entity_id), ticks) })
    }

    /// Banishes `target_id` for `ticks` (untargetable, invisible, input-locked);
    /// empty effect names skip the visuals.
    pub fn entity_banish(
        &mut self,
        caster_id: usize,
        target_id: usize,
        ticks: usize,
        lock_effect_name: &str,
        end_effect_name: &str,
    ) -> bool {
        slot!(self.sim(), SimVtableV1, entity_banish).map_or(false, |f| unsafe {
            f(
                self.state(),
                caster_id,
                EntityHandleV1::from_id(target_id),
                ticks,
                lock_effect_name.as_ptr(),
                lock_effect_name.len(),
                end_effect_name.as_ptr(),
                end_effect_name.len(),
            )
        })
    }

    /// Knocks `target_id` away from `caster_id` for `ticks` at `speed`
    /// (caster-relative). Respects cc_immune. `false` on hosts older than ABI level 7.
    pub fn entity_knockback(&mut self, caster_id: usize, target_id: usize, speed: usize, ticks: usize) -> bool {
        slot!(self.sim(), SimVtableV1, entity_knockback).map_or(false, |f| unsafe {
            f(self.state(), caster_id, EntityHandleV1::from_id(target_id), speed, ticks)
        })
    }

    /// Grabs `target_id` toward `caster_id` at `speed`; `ticks == 0` grabs until reached.
    /// Respects cc_immune. `false` on hosts older than ABI level 7.
    pub fn entity_grab(&mut self, caster_id: usize, target_id: usize, speed: usize, ticks: usize) -> bool {
        slot!(self.sim(), SimVtableV1, entity_grab).map_or(false, |f| unsafe {
            f(self.state(), caster_id, EntityHandleV1::from_id(target_id), speed, ticks)
        })
    }

    /// Pulls `target_id` toward `caster_id` for `ticks` at `speed`. Respects cc_immune.
    /// `false` on hosts older than ABI level 7.
    pub fn entity_pull(&mut self, caster_id: usize, target_id: usize, speed: usize, ticks: usize) -> bool {
        slot!(self.sim(), SimVtableV1, entity_pull).map_or(false, |f| unsafe {
            f(self.state(), caster_id, EntityHandleV1::from_id(target_id), speed, ticks)
        })
    }

    /// Stacks a named buff on the entity: same-name stat buffs count as stacks.
    /// When `refresh` the existing stacks' remaining duration is rewritten to
    /// `buff`'s, then one more copy is appended unless `max_stacks` (0 =
    /// unlimited) is already reached. Returns the resulting stack count;
    /// 0 on failure, on unnamed buffs, or on hosts older than ABI level 8.
    pub fn entity_stack_buff(
        &mut self,
        entity_id: usize,
        buff: &BuffV1,
        max_stacks: usize,
        refresh: bool,
    ) -> usize {
        slot!(self.sim(), SimVtableV1, entity_stack_buff).map_or(0, |f| unsafe {
            f(self.state(), EntityHandleV1::from_id(entity_id), buff, max_stacks, refresh as u32)
        })
    }

    /// Takes `ticks` off one action slot's remaining cooldown, floored at
    /// ready — e.g. "casting Q cuts W by 60 ticks", "getting hit cuts the ult
    /// by a second". Only that slot changes; with charges, freed time refills
    /// charges the same way natural cooldown does. `false` for non-champions,
    /// in read-only contexts, or on hosts older than ABI level 10.
    pub fn entity_reduce_cooldown(&mut self, entity_id: usize, slot: SkillSlotV1, ticks: usize) -> bool {
        slot!(self.sim(), SimVtableV1, entity_reduce_cooldown).map_or(false, |f| unsafe {
            f(self.state(), EntityHandleV1::from_id(entity_id), slot.code(), ticks)
        })
    }

    /// Damage with an explicit type; `DamageTypeV1::Fixed` is true damage that
    /// still earns statistics, kill credit and procs.
    pub fn deal_damage_typed(
        &mut self,
        attacker: usize,
        target: usize,
        amount: usize,
        damage_type: crate::DamageTypeV1,
        attack_type: AttackTypeV1,
    ) -> bool {
        slot!(self.sim(), SimVtableV1, deal_damage_typed).map_or(false, |f| unsafe {
            f(self.state(), attacker, target, amount, damage_type.code(), attack_type.code())
        })
    }

    /// Where this simulation runs and which match/replay/set it belongs to.
    /// `None` on hosts older than ABI level 6.
    pub fn sim_origin(&self) -> Option<crate::SimOriginV1> {
        let f = slot!(self.sim(), SimVtableV1, sim_origin)?;
        let mut out = crate::SimOriginV1::default();
        unsafe { f(self.state(), &mut out) }.then_some(out)
    }

    /// Spawns a duration-limited combat unit that chases and attacks nearby
    /// enemies. Returns the new entity id.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_unit(
        &mut self,
        name: &str,
        summoner_id: usize,
        team: usize,
        x: u64,
        y: u64,
        duration_ticks: u64,
        stat: &StatV1,
        attack: &crate::UnitAttackV1,
    ) -> Option<usize> {
        let f = slot!(self.sim(), SimVtableV1, spawn_unit)?;
        let id = unsafe {
            f(self.state(), name.as_ptr(), name.len(), summoner_id, team, x, y, duration_ticks, stat, attack)
        };
        (id != usize::MAX).then_some(id)
    }

    /// Spawns a projectile that applies a registered native effect on hit.
    pub fn spawn_projectile(
        &mut self,
        name: &str,
        effect_name: &str,
        spec: &crate::ProjectileSpawnV1,
    ) -> bool {
        slot!(self.sim(), SimVtableV1, spawn_projectile).map_or(false, |f| unsafe {
            f(
                self.state(),
                name.as_ptr(),
                name.len(),
                effect_name.as_ptr(),
                effect_name.len(),
                spec,
            )
        })
    }

    /// Removes every stat buff with the given name from the entity; returns
    /// the number removed.
    pub fn entity_remove_buff(&mut self, entity_id: usize, name: &str) -> usize {
        slot!(self.sim(), SimVtableV1, entity_remove_buff).map_or(0, |f| unsafe {
            f(self.state(), EntityHandleV1::from_id(entity_id), name.as_ptr(), name.len())
        })
    }

    /// Clears every crowd-control effect on the entity; returns the number
    /// removed.
    pub fn entity_clear_cc(&mut self, entity_id: usize) -> usize {
        slot!(self.sim(), SimVtableV1, entity_clear_cc)
            .map_or(0, |f| unsafe { f(self.state(), EntityHandleV1::from_id(entity_id)) })
    }

    /// Grants a damage-absorbing shield expiring after `duration_ticks`.
    /// Shields stack as separate layers, like the built-in shield effect.
    /// Read the current total back with `entity.shield()`.
    pub fn entity_add_shield(
        &mut self,
        entity_id: usize,
        amount: usize,
        duration_ticks: usize,
    ) -> bool {
        slot!(self.sim(), SimVtableV1, entity_add_shield).map_or(false, |f| unsafe {
            f(self.state(), EntityHandleV1::from_id(entity_id), amount, duration_ticks)
        })
    }

    /// Drops every shield layer on the entity; returns the number removed.
    pub fn entity_clear_shield(&mut self, entity_id: usize) -> usize {
        slot!(self.sim(), SimVtableV1, entity_clear_shield)
            .map_or(0, |f| unsafe { f(self.state(), EntityHandleV1::from_id(entity_id)) })
    }

    /// Reads a fragment of a team's live macro strategy document as JSON.
    pub fn strategy_get_json(&self, team: usize, path: &str) -> Option<String> {
        let f = slot!(self.sim(), SimVtableV1, strategy_get_json)?;
        let mut len = 0usize;
        if !unsafe { f(self.state(), team, path.as_ptr(), path.len(), std::ptr::null_mut(), 0, &mut len) } {
            return None;
        }
        let mut buf = vec![0u8; len];
        let mut full = 0usize;
        if !unsafe { f(self.state(), team, path.as_ptr(), path.len(), buf.as_mut_ptr(), buf.len(), &mut full) } {
            return None;
        }
        buf.truncate(full.min(len));
        String::from_utf8(buf).ok()
    }

    /// Replaces a fragment of a team's macro strategy document (atomic
    /// reject on schema violation).
    pub fn strategy_set_json(&mut self, team: usize, path: &str, json: &str) -> bool {
        slot!(self.sim(), SimVtableV1, strategy_set_json).map_or(false, |f| unsafe {
            f(self.state(), team, path.as_ptr(), path.len(), json.as_ptr(), json.len())
        })
    }

    // -- utility --

    pub fn distance_sq(&self, id1: usize, id2: usize) -> u64 {
        slot!(self.sim(), SimVtableV1, distance_sq)
            .map_or(u64::MAX, |f| unsafe { f(self.state(), id1, id2) })
    }

    pub fn is_visible(&self, team: usize, id: usize) -> bool {
        slot!(self.sim(), SimVtableV1, is_visible)
            .map_or(false, |f| unsafe { f(self.state(), team, id) })
    }

    // -- game structure --

    pub fn champion_count(&self) -> usize {
        slot!(self.sim(), SimVtableV1, champion_count).map_or(0, |f| unsafe { f(self.state()) })
    }

    pub fn champion_id_at(&self, index: usize) -> usize {
        slot!(self.sim(), SimVtableV1, champion_id_at)
            .map_or(usize::MAX, |f| unsafe { f(self.state(), index) })
    }

    pub fn tower_count(&self) -> usize {
        slot!(self.sim(), SimVtableV1, tower_count).map_or(0, |f| unsafe { f(self.state()) })
    }

    pub fn tower_id_at(&self, index: usize) -> usize {
        slot!(self.sim(), SimVtableV1, tower_id_at)
            .map_or(usize::MAX, |f| unsafe { f(self.state(), index) })
    }

    pub fn kill_log_count(&self) -> usize {
        slot!(self.sim(), SimVtableV1, kill_log_count).map_or(0, |f| unsafe { f(self.state()) })
    }

    pub fn kill_log_at(&self, index: usize) -> Option<KillLogV1> {
        let f = slot!(self.sim(), SimVtableV1, kill_log_at)?;
        let mut out = KillLogV1::default();
        unsafe { f(self.state(), index, &mut out) }.then_some(out)
    }

    // -- projectiles --

    pub fn projectile_count(&self) -> usize {
        slot!(self.sim(), SimVtableV1, projectile_count).map_or(0, |f| unsafe { f(self.state()) })
    }

    pub fn projectile_at(&self, index: usize) -> Option<ProjectileInfoV1> {
        let handle = slot!(self.sim(), SimVtableV1, projectile_at)
            .map_or(ProjectileHandleV1::NULL, |f| unsafe { f(self.state(), index) });
        let valid = slot!(self.sim(), SimVtableV1, projectile_is_valid)
            .map_or(false, |f| unsafe { f(self.state(), handle) });
        if !valid {
            return None;
        }
        let f = slot!(self.sim(), SimVtableV1, projectile_info)?;
        let mut out = ProjectileInfoV1::default();
        unsafe { f(self.state(), handle, &mut out) }.then_some(out)
    }

    // -- debug drawing --

    pub fn debug_draw_line(&mut self, x1: u64, y1: u64, x2: u64, y2: u64, color: u32) {
        let frame = unsafe { (*self.raw).frame };
        if let Some(f) = slot!(frame, FrameVtableV1, debug_draw_line) {
            unsafe { f(self.state(), x1, y1, x2, y2, color) }
        }
    }

    pub fn debug_draw_circle(&mut self, x: u64, y: u64, r: u64, color: u32) {
        let frame = unsafe { (*self.raw).frame };
        if let Some(f) = slot!(frame, FrameVtableV1, debug_draw_circle) {
            unsafe { f(self.state(), x, y, r, color) }
        }
    }
}

macro_rules! entity_getter {
    ($name:ident, $slot:ident, $ret:ty, $default:expr) => {
        pub fn $name(&self) -> $ret {
            slot!(self.sim.sim(), SimVtableV1, $slot)
                .map_or($default, |f| unsafe { f(self.sim.state(), self.handle) })
        }
    };
}

/// Entity view; valid only within the callback that produced it.
pub struct StableEntity<'s, 'a> {
    sim: &'s StableSim<'a>,
    handle: EntityHandleV1,
}

impl StableEntity<'_, '_> {
    pub fn handle(&self) -> EntityHandleV1 {
        self.handle
    }

    /// Entity id usable with combat/utility calls.
    pub fn id(&self) -> usize {
        self.handle.id().unwrap_or(usize::MAX)
    }

    pub fn stat(&self) -> StatV1 {
        let mut out = StatV1::default();
        if let Some(f) = slot!(self.sim.sim(), SimVtableV1, entity_stat) {
            unsafe { f(self.sim.state(), self.handle, &mut out) };
        }
        out
    }

    pub fn pos(&self) -> (u64, u64) {
        let (mut x, mut y) = (0, 0);
        if let Some(f) = slot!(self.sim.sim(), SimVtableV1, entity_pos) {
            unsafe { f(self.sim.state(), self.handle, &mut x, &mut y) };
        }
        (x, y)
    }

    /// (current, max) hp.
    pub fn hp(&self) -> (usize, usize) {
        let (mut current, mut max) = (0, 0);
        if let Some(f) = slot!(self.sim.sim(), SimVtableV1, entity_hp) {
            unsafe { f(self.sim.state(), self.handle, &mut current, &mut max) };
        }
        (current, max)
    }

    entity_getter!(team, entity_team, usize, 0);
    entity_getter!(level, entity_level, usize, 1);
    entity_getter!(is_alive, entity_is_alive, bool, false);
    entity_getter!(is_champion, entity_is_champion, bool, false);
    entity_getter!(is_tower, entity_is_tower, bool, false);
    entity_getter!(is_minion, entity_is_minion, bool, false);
    entity_getter!(shield, entity_shield, usize, 0);
    // Ticks between auto-attacks, after attack-speed buffs. 0 when the host
    // predates this slot.
    entity_getter!(attack_interval, entity_attack_interval, usize, 0);
    // Attack-speed multiplier in percent (100 = unbuffed).
    entity_getter!(attack_speed_mult, entity_attack_speed_mult, usize, 100);
    entity_getter!(radius, entity_radius, usize, 0);
    entity_getter!(is_targetable, entity_is_targetable, bool, false);
    entity_getter!(buff_count, entity_buff_count, usize, 0);
    entity_getter!(cc_count, entity_cc_count, usize, 0);

    pub fn buff_at(&self, index: usize) -> Option<BuffV1> {
        let f = slot!(self.sim.sim(), SimVtableV1, entity_buff_at)?;
        // 不先清零：成功时游戏把整个 BuffV1（0x118 字节）写满，失败时不读它。原来每读一个 buff 都先清零 0x118 字节。
        let mut out = std::mem::MaybeUninit::<BuffV1>::uninit();
        if unsafe { f(self.sim.state(), self.handle, index, out.as_mut_ptr()) } {
            // SAFETY: 返回 true 时 out 已被写满（游戏的 0x3516810 和地图的快接口都是整块写 0x118 字节）
            Some(unsafe { out.assume_init() })
        } else {
            None
        }
    }

    /// 身上的 buff 按顺序一个个给 `pick` 看，第一个给出东西的就是结果：和
    /// `(0..e.buff_count()).filter_map(|i| e.buff_at(i)).find_map(pick)` 一样，只是 buff 读进同一块地方、按引用给出去。
    /// `buff_at` 把 BuffV1（0x118 字节）按值交出来，每个 buff 要搬一两遍：2026-12-11 的过日采样里合集有 1.9% 的 CPU 在搬
    /// 它（合集提速第 7 轮加的，官方 SDK 里没有；重新拷官方 SDK 时这三个函数和 StableEntityView 里同名的三个要留着）。
    pub fn find_buff<R>(&self, mut pick: impl FnMut(&BuffV1) -> Option<R>) -> Option<R> {
        let n = self.buff_count();
        let f = slot!(self.sim.sim(), SimVtableV1, entity_buff_at)?;
        let mut out = std::mem::MaybeUninit::<BuffV1>::uninit();
        for index in 0..n {
            if unsafe { f(self.sim.state(), self.handle, index, out.as_mut_ptr()) } {
                // SAFETY: 返回 true 时 out 已被写满（见 buff_at）
                if let Some(found) = pick(unsafe { out.assume_init_ref() }) {
                    return Some(found);
                }
            }
        }
        None
    }

    /// 身上有没有 `hit` 认的 buff：和 `(0..e.buff_count()).filter_map(|i| e.buff_at(i)).any(hit)` 一样，不搬 buff
    /// （见 [`StableEntity::find_buff`]）。
    pub fn any_buff(&self, mut hit: impl FnMut(&BuffV1) -> bool) -> bool {
        self.find_buff(|b| hit(b).then_some(())).is_some()
    }

    /// 身上的 buff 按顺序都给 `see` 看一遍，不搬 buff（见 [`StableEntity::find_buff`]）。
    pub fn each_buff(&self, mut see: impl FnMut(&BuffV1)) {
        self.find_buff(|b| {
            see(b);
            None::<()>
        });
    }

    pub fn cc_at(&self, index: usize) -> Option<CcV1> {
        let f = slot!(self.sim.sim(), SimVtableV1, entity_cc_at)?;
        let mut out = CcV1::default();
        unsafe { f(self.sim.state(), self.handle, index, &mut out) }.then_some(out)
    }

    /// Coarse entity kind — tells a jungle camp from a minion, an epic
    /// monster or a summon. `None` on hosts older than ABI level 10.
    pub fn kind(&self) -> Option<EntityKindV1> {
        let f = slot!(self.sim.sim(), SimVtableV1, entity_kind)?;
        EntityKindV1::from_code(unsafe { f(self.sim.state(), self.handle) })
    }

    /// Cooldown and charges of one action slot (champions only). `None` for
    /// other entities or on hosts older than ABI level 10.
    pub fn cooldown(&self, slot: SkillSlotV1) -> Option<CooldownV1> {
        let f = slot!(self.sim.sim(), SimVtableV1, entity_cooldown)?;
        let mut out = CooldownV1::default();
        unsafe { f(self.sim.state(), self.handle, slot.code(), &mut out) }.then_some(out)
    }

    /// Entity display/champion name.
    pub fn name(&self) -> Option<String> {
        let f = slot!(self.sim.sim(), SimVtableV1, entity_name)?;
        // 合集自己改的（提速第 7 轮，重新拷官方 SDK 时留着）：先拿栈上一小块去要。游戏每次都把完整的长度写进 len、往缓冲区里
        // 抄 min(容量, 长度) 个字节（0.8.0 EXE 的 0x3c23d10），名字不超过这一小块就一次拿全，不用先问长度再要一遍。
        // 这一次没要到（哪个版本的游戏嫌缓冲区小也算），就照官方原来的两步走。
        let mut small = [0u8; 64];
        let mut len = 0usize;
        if unsafe { f(self.sim.state(), self.handle, small.as_mut_ptr(), small.len(), &mut len) } && len <= small.len() {
            return String::from_utf8(small[..len].to_vec()).ok();
        }
        let mut len = 0usize;
        if !unsafe { f(self.sim.state(), self.handle, std::ptr::null_mut(), 0, &mut len) } {
            return None;
        }
        let mut buf = vec![0u8; len];
        let mut full = 0usize;
        if !unsafe { f(self.sim.state(), self.handle, buf.as_mut_ptr(), buf.len(), &mut full) } {
            return None;
        }
        buf.truncate(full.min(len));
        String::from_utf8(buf).ok()
    }
}

/// Read-only view of one entity, handed to engine queries that run without a
/// simulation context (`StableEffectType::range_adjust`,
/// `StableAction::can_use_with_move_by`). Valid only inside that call.
pub struct StableEntityView<'a> {
    raw: &'a EntityViewV1,
}

macro_rules! view_getter {
    ($name:ident, $slot:ident, $ret:ty, $default:expr) => {
        pub fn $name(&self) -> $ret {
            slot!(self.raw.vtable, EntityViewVtableV1, $slot)
                .map_or($default, |f| unsafe { f(self.raw.state) })
        }
    };
}

impl<'a> StableEntityView<'a> {
    /// # Safety
    /// `raw` must point at a live `EntityViewV1` for the call duration.
    pub unsafe fn from_raw(raw: *const EntityViewV1) -> Option<Self> {
        if raw.is_null() || (*raw).size < size_of::<EntityViewV1>() || (*raw).vtable.is_null() {
            return None;
        }
        Some(Self { raw: &*raw })
    }

    view_getter!(id, id, usize, usize::MAX);
    view_getter!(team, team, usize, 0);
    view_getter!(level, level, usize, 1);
    view_getter!(shield, shield, usize, 0);
    view_getter!(buff_count, buff_count, usize, 0);
    view_getter!(cc_count, cc_count, usize, 0);

    pub fn kind(&self) -> Option<EntityKindV1> {
        let f = slot!(self.raw.vtable, EntityViewVtableV1, kind)?;
        EntityKindV1::from_code(unsafe { f(self.raw.state) })
    }

    /// (current, max) hp.
    pub fn hp(&self) -> (usize, usize) {
        let (mut current, mut max) = (0, 0);
        if let Some(f) = slot!(self.raw.vtable, EntityViewVtableV1, hp) {
            unsafe { f(self.raw.state, &mut current, &mut max) };
        }
        (current, max)
    }

    /// Current stats, buffs included.
    pub fn stat(&self) -> StatV1 {
        let mut out = StatV1::default();
        if let Some(f) = slot!(self.raw.vtable, EntityViewVtableV1, stat) {
            unsafe { f(self.raw.state, &mut out) };
        }
        out
    }

    pub fn pos(&self) -> (u64, u64) {
        let (mut x, mut y) = (0, 0);
        if let Some(f) = slot!(self.raw.vtable, EntityViewVtableV1, pos) {
            unsafe { f(self.raw.state, &mut x, &mut y) };
        }
        (x, y)
    }

    pub fn buff_at(&self, index: usize) -> Option<BuffV1> {
        let f = slot!(self.raw.vtable, EntityViewVtableV1, buff_at)?;
        let mut out = BuffV1::default();
        unsafe { f(self.raw.state, index, &mut out) }.then_some(out)
    }

    /// 和 [`StableEntity::find_buff`] 一样的三个（合集提速第 7 轮加）。这边的 `buff_at` 每次先把 BuffV1 置成默认值，
    /// 这里也每个 buff 置一次，只省掉搬。
    pub fn find_buff<R>(&self, mut pick: impl FnMut(&BuffV1) -> Option<R>) -> Option<R> {
        let n = self.buff_count();
        let f = slot!(self.raw.vtable, EntityViewVtableV1, buff_at)?;
        let mut out = BuffV1::default();
        for index in 0..n {
            if index > 0 {
                out = BuffV1::default();
            }
            if unsafe { f(self.raw.state, index, &mut out) } {
                if let Some(found) = pick(&out) {
                    return Some(found);
                }
            }
        }
        None
    }

    pub fn any_buff(&self, mut hit: impl FnMut(&BuffV1) -> bool) -> bool {
        self.find_buff(|b| hit(b).then_some(())).is_some()
    }

    pub fn each_buff(&self, mut see: impl FnMut(&BuffV1)) {
        self.find_buff(|b| {
            see(b);
            None::<()>
        });
    }

    /// True while a stat buff with this name is on the entity — the usual
    /// way a mod marks a state such as "empowered".
    pub fn has_buff(&self, name: &str) -> bool {
        self.any_buff(|b| b.name() == name)
    }

    pub fn cc_at(&self, index: usize) -> Option<CcV1> {
        let f = slot!(self.raw.vtable, EntityViewVtableV1, cc_at)?;
        let mut out = CcV1::default();
        unsafe { f(self.raw.state, index, &mut out) }.then_some(out)
    }
}

macro_rules! player_getter {
    ($name:ident, $slot:ident, $ret:ty, $default:expr) => {
        pub fn $name(&self) -> $ret {
            slot!(self.sim.sim(), SimVtableV1, $slot)
                .map_or($default, |f| unsafe { f(self.sim.state(), self.handle) })
        }
    };
}

/// Player view; valid only within the callback that produced it.
pub struct StablePlayer<'s, 'a> {
    sim: &'s StableSim<'a>,
    handle: PlayerHandleV1,
}

impl<'s, 'a> StablePlayer<'s, 'a> {
    pub fn handle(&self) -> PlayerHandleV1 {
        self.handle
    }

    pub fn id(&self) -> usize {
        self.handle.id().unwrap_or(usize::MAX)
    }

    pub fn champion(&self) -> Option<StableEntity<'s, 'a>> {
        let handle = slot!(self.sim.sim(), SimVtableV1, player_champion)
            .map_or(EntityHandleV1::NULL, |f| unsafe { f(self.sim.state(), self.handle) });
        self.sim.entity(handle)
    }

    pub fn lane(&self) -> Option<LaneV1> {
        let code = slot!(self.sim.sim(), SimVtableV1, player_lane)
            .map_or(u32::MAX, |f| unsafe { f(self.sim.state(), self.handle) });
        LaneV1::from_code(code)
    }

    player_getter!(level, player_level, usize, 1);
    player_getter!(gold, player_gold, usize, 0);
    player_getter!(team, player_team, usize, 0);
    player_getter!(is_alive, player_is_alive, bool, false);
    player_getter!(respawn_time, player_respawn_time, usize, 0);
    player_getter!(kills, player_kills, usize, 0);
    player_getter!(deaths, player_deaths, usize, 0);
    player_getter!(assists, player_assists, usize, 0);
    player_getter!(cs, player_cs, usize, 0);
    player_getter!(item_count, player_item_count, usize, 0);

    /// Remaining cooldown ticks as (attack, skill, skill2, ult).
    pub fn cooldowns(&self) -> Option<(usize, usize, usize, usize)> {
        let f = slot!(self.sim.sim(), SimVtableV1, player_cooldowns)?;
        let (mut attack, mut skill, mut skill2, mut ult) = (0usize, 0usize, 0usize, 0usize);
        unsafe {
            f(self.sim.state(), self.handle, &mut attack, &mut skill, &mut skill2, &mut ult)
        }
        .then_some((attack, skill, skill2, ult))
    }

    /// Reads a fragment of the player's cumulative match statistics document
    /// (rating, solo kills, exp breakdown, ...) as JSON.
    pub fn statistics_json(&self, path: &str) -> Option<String> {
        let f = slot!(self.sim.sim(), SimVtableV1, player_statistics_json)?;
        let mut len = 0usize;
        if !unsafe {
            f(self.sim.state(), self.handle, path.as_ptr(), path.len(), std::ptr::null_mut(), 0, &mut len)
        } {
            return None;
        }
        let mut buf = vec![0u8; len];
        let mut full = 0usize;
        if !unsafe {
            f(self.sim.state(), self.handle, path.as_ptr(), path.len(), buf.as_mut_ptr(), buf.len(), &mut full)
        } {
            return None;
        }
        buf.truncate(full.min(len));
        String::from_utf8(buf).ok()
    }

    /// Keys of every item the player currently owns.
    pub fn item_keys(&self) -> Vec<String> {
        let Some(f) = slot!(self.sim.sim(), SimVtableV1, player_item_key_at) else {
            return Vec::new();
        };
        (0..self.item_count())
            .filter_map(|index| {
                let mut len = 0usize;
                if !unsafe {
                    f(self.sim.state(), self.handle, index, std::ptr::null_mut(), 0, &mut len)
                } {
                    return None;
                }
                let mut buf = vec![0u8; len];
                let mut full = 0usize;
                if !unsafe {
                    f(self.sim.state(), self.handle, index, buf.as_mut_ptr(), buf.len(), &mut full)
                } {
                    return None;
                }
                buf.truncate(full.min(len));
                String::from_utf8(buf).ok()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::ffi::c_void;
    use std::mem::zeroed;

    /// 假的游戏：只有 3 号单位，它身上的 buff，一共读过几个；它的名字，问过几次，缓冲区小了给不给。
    #[derive(Default)]
    struct World {
        buffs: Vec<BuffV1>,
        reads: Cell<usize>,
        name: Vec<u8>,
        name_asks: Cell<usize>,
        /// 缓冲区装不下整个名字就说没有（0.8.0 的游戏不这样，它抄装得下的那一段）
        wants_room: bool,
    }

    unsafe extern "C" fn name(s: *const c_void, h: EntityHandleV1, buf: *mut u8, cap: usize, len: *mut usize) -> bool {
        let w = &*(s as *const World);
        w.name_asks.set(w.name_asks.get() + 1);
        if h.id() != Some(3) {
            return false;
        }
        if !len.is_null() {
            *len = w.name.len();
        }
        if buf.is_null() || cap == 0 {
            return true;
        }
        if w.wants_room && cap < w.name.len() {
            return false;
        }
        std::ptr::copy_nonoverlapping(w.name.as_ptr(), buf, cap.min(w.name.len()));
        true
    }

    /// 官方 SDK 原来的两步：先问长度，再要一遍。
    fn name_in_two_steps(e: &StableEntity<'_, '_>) -> Option<String> {
        let f = slot!(e.sim.sim(), SimVtableV1, entity_name)?;
        let mut len = 0usize;
        if !unsafe { f(e.sim.state(), e.handle, std::ptr::null_mut(), 0, &mut len) } {
            return None;
        }
        let mut buf = vec![0u8; len];
        let mut full = 0usize;
        if !unsafe { f(e.sim.state(), e.handle, buf.as_mut_ptr(), buf.len(), &mut full) } {
            return None;
        }
        buf.truncate(full.min(len));
        String::from_utf8(buf).ok()
    }

    unsafe extern "C" fn valid(_: *const c_void, h: EntityHandleV1) -> bool {
        h.id() == Some(3)
    }

    unsafe extern "C" fn count(s: *const c_void, h: EntityHandleV1) -> usize {
        if h.id() == Some(3) {
            (*(s as *const World)).buffs.len()
        } else {
            0
        }
    }

    unsafe extern "C" fn buff(s: *const c_void, h: EntityHandleV1, i: usize, out: *mut BuffV1) -> bool {
        let w = &*(s as *const World);
        let Some(b) = w.buffs.get(i).filter(|_| h.id() == Some(3)) else { return false };
        w.reads.set(w.reads.get() + 1);
        *out = *b;
        true
    }

    fn with_sim<R>(world: &World, reads_buffs: bool, f: impl FnOnce(&StableSim<'_>) -> R) -> R {
        let mut vt: SimVtableV1 = unsafe { zeroed() };
        vt.size = size_of::<SimVtableV1>();
        vt.entity_is_valid = Some(valid);
        vt.entity_buff_count = Some(count);
        vt.entity_name = Some(name);
        if reads_buffs {
            vt.entity_buff_at = Some(buff);
        }
        let mut ctx =
            SimCtxV1 { size: size_of::<SimCtxV1>(), sim: &vt, frame: std::ptr::null(), state: world as *const World as *mut c_void };
        let sim = unsafe { StableSim::from_raw(&mut ctx) }.expect("a simulation context");
        f(&sim)
    }

    /// 合集提速第 7 轮：find_buff / any_buff / each_buff 和原来 `(0..buff_count()).filter_map(buff_at)` 的写法给出一样的
    /// 结果，读到同一个 buff 就停。
    #[test]
    fn the_borrowing_buff_walks_match_the_old_chains() {
        let names = ["a", "mark", "b", "mark", "c"];
        let world = World { buffs: names.iter().map(|n| BuffV1::named(n)).collect(), ..World::default() };
        with_sim(&world, true, |sim| {
            let e = sim.get_entity(3).expect("unit 3");
            let old: Vec<String> = (0..e.buff_count()).filter_map(|i| e.buff_at(i)).map(|b| b.name().to_string()).collect();
            let mut seen = Vec::new();
            e.each_buff(|b| seen.push(b.name().to_string()));
            assert_eq!(seen, old);
            assert_eq!(seen, names);
            for want in ["a", "mark", "c", "none"] {
                let r0 = world.reads.get();
                let was = (0..e.buff_count()).filter_map(|i| e.buff_at(i)).any(|b| b.name() == want);
                let r1 = world.reads.get();
                assert_eq!(e.any_buff(|b| b.name() == want), was);
                assert_eq!(world.reads.get() - r1, r1 - r0, "it stops at the same buff: {want}");
                let at = (0..e.buff_count()).filter_map(|i| e.buff_at(i)).position(|b| b.name() == want);
                let mut k = 0;
                let found = e.find_buff(|b| {
                    k += 1;
                    (b.name() == want).then_some(k - 1)
                });
                assert_eq!(found, at);
            }
            assert!(sim.get_entity(4).is_none());
        });
        // 没有读 buff 接口的老版本游戏：当作身上没有 buff
        with_sim(&world, false, |sim| {
            let e = sim.get_entity(3).expect("unit 3");
            assert!(!e.any_buff(|_| true));
            assert!(e.find_buff(|_| Some(1)).is_none());
            assert!(!(0..e.buff_count()).filter_map(|i| e.buff_at(i)).any(|_| true));
        });
    }

    /// 合集提速第 7 轮：name() 先拿一小块缓冲区去要，给出的和官方原来「先问长度再要一遍」的一样；短名字只问游戏一次。
    #[test]
    fn a_name_is_read_in_one_ask_and_is_the_same_name() {
        let long = "长".repeat(40);
        let names: Vec<Vec<u8>> = vec![
            b"".to_vec(),
            b"league_karthus".to_vec(),
            "卡尔萨斯".as_bytes().to_vec(),
            vec![b'x'; 63],
            vec![b'x'; 64],
            vec![b'x'; 65],
            long.as_bytes().to_vec(),
            // 不是 UTF-8：两种读法都说没有名字
            vec![0xff, 0xfe, b'a'],
            vec![0xff; 100],
        ];
        for wants_room in [false, true] {
            for n in &names {
                let world = World { name: n.clone(), wants_room, ..World::default() };
                with_sim(&world, true, |sim| {
                    let e = sim.get_entity(3).expect("unit 3");
                    let was = name_in_two_steps(&e);
                    assert_eq!(was, String::from_utf8(n.clone()).ok());
                    let asked = world.name_asks.get();
                    assert_eq!(e.name(), was, "{} bytes, wants room {wants_room}", n.len());
                    let asks = world.name_asks.get() - asked;
                    assert_eq!(asks, if n.len() <= 64 { 1 } else { 3 }, "{} bytes", n.len());
                });
            }
        }
        // 没有这个单位：两种读法都是 None
        let world = World { name: b"x".to_vec(), ..World::default() };
        with_sim(&world, true, |sim| {
            let e = sim.get_entity(3).expect("unit 3");
            let gone = StableEntity { sim: e.sim, handle: EntityHandleV1::from_id(4) };
            assert_eq!(gone.name(), None);
            assert_eq!(name_in_two_steps(&gone), None);
        });
    }
}
