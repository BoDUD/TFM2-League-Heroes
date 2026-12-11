//! 一帧里的单位名单（2026-11-27 合集自己加的，官方 SDK 里没有；重新拷官方 SDK 时这个文件、lib.rs 里的 `mod entity_list`
//! 和 sim.rs 里 entity_count / entity_at 调它的两处要留着）。
//!
//! 为什么：游戏的 entity_at(i) 每次都新建一个迭代器、往后数 i 步才给出第 i 个单位（0.7.3 EXE 的 0x3513f70，11-27 拆过），
//! entity_count 也是从头数一遍。附加包里到处是 `for i in 0..sim.entity_count() { sim.entity_at(i) }`，一圈就是 n²/2 步。
//! 峡谷地图上单位多（塔、兵、野怪），11-27 那次过日里合集四成的时间耗在这上面。
//!
//! 怎么做：每条线程记最多 [`SLOTS`] 份名单，一份对一个「state 指针 + 这场比赛的随机种子」。英雄 AI 的回调拿到的 state 和
//! 比赛钩子的不是同一个（AI 那边是游戏给的另一份只读视图），一帧里两种回调交替来；只记一份的话每次切换都当成换了比赛，
//! 名单清空重数（11-27 第一次装上后 PERF：完整数 1460 万次、修补 72 万次）。种子防的是两场比赛在同一条线程上碰巧用到同一个
//! state 地址。同一份名单、同一帧、单位数和上次问的一样，entity_at(i) 直接查表。
//! - 名单按编号排序：第 i 个是谁只看这一帧有哪些单位，和哪条线程、之前查过什么都无关（模拟的结果要每次一样）。
//! - 换了帧或者单位数变了就重做名单：拿上一份名单留下还有效的，再从最大编号往后找新单位（新单位的编号往上加）；
//!   凑够 entity_count 个、再往后 [`BEYOND`] 个编号里没有别的有效单位才用——个个有效、互不相同、个数相等，就是这一帧
//!   全部的单位。不然就照游戏的数法完整数一遍。
//! - 每条线程每做 [`CHECK_EVERY`] 次名单（含第一次）照游戏的数法核一遍。对不上就用游戏数出来的那份，记一次数，这条线程
//!   接下来 [`PROBATION`] 次名单每次都核；一条线程累计对不上 [`STRIKES_OUT`] 次，就不再修补、只完整数。
//! - 只记句柄：单位的数据（位置、血量、buff）每次还是现取。同一帧里死了一个、又生成一个（个数没变）的话，
//!   新的那个这一帧剩下的时间里列不出来，下一帧就有了；死了的那个句柄失效，`StableSim::entity` 照旧给 None。
//!
//! 核对为什么会对不上（提速第 7 轮，2026-12-11 拆 0.8.0 的 EXE）：游戏移除一个单位时（英雄阵亡也算，复活的是新单位），
//! 先把它从单位数组里拿出来、放到数组外单独的一个位置，调完它的阵亡回调才丢掉（0x1c0e574 一带）。回调期间
//! entity_is_valid(它) 还是真（按编号查的 0x1c06760 在数组里找不到就去看那个位置），entity_count / entity_at 却已经不数它。
//! 回调里的 mod 这时候列单位：上一份名单里的它「还有效」，同一帧又正好新生成了一个单位的话个数也凑得上，修补出来的名单
//! 多了它、少了新的那个。所以凑够个数以后要再往后看 [`BEYOND`] 个编号：还有有效的，就是有效的单位比游戏数出来的多，
//! 这份不用。原来对不上一次那条线程就从此只完整数：12-11 那次开了几个小时的游戏里先后 4 条线程掉进去，完整数的次数从
//! 300 万涨到 1430 万，过日采样里合集有 1.6% 的 CPU 是在游戏的 entity_at 里从头数。

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::EntityHandleV1;

/// 往最大编号后面最多连着找几个没有的编号（两次重做之间生成又移除了的单位会空出编号）。
pub const PROBE: usize = 256;
/// 凑够个数以后再往后看这么多个编号，里面还有有效的这份修补就不用（文件头「核对为什么会对不上」）。
pub const BEYOND: usize = 32;
/// 每做多少次名单照游戏的数法核一遍。
pub const CHECK_EVERY: u32 = 64;
/// 核对对不上一次以后，这条线程接下来这么多次名单每次都核。
pub const PROBATION: u32 = 256;
/// 一条线程核对对不上累计这么多次，就不再修补。
pub const STRIKES_OUT: u32 = 8;
/// 每条线程最多记几份名单（比赛钩子一份、英雄 AI 的视图一份，再留些给同一条线程上前后脚的别的比赛）。
pub const SLOTS: usize = 8;
/// 查表的次数每条线程攒够这么多才加到总数上（每查一次就动一下所有线程共用的那个数，十几条线程会互相抢）。
const LOOKUPS_BATCH: u64 = 1024;

#[derive(Default)]
struct Listed {
    state: usize,
    seed: u64,
    tick: usize,
    count: usize,
    /// handles 是这一帧、这个单位数的完整名单
    ready: bool,
    handles: Vec<EntityHandleV1>,
    /// 修补、完整数时往里写的两块地方：写好了和 handles 对调，不用每帧要一块新的
    mended: Vec<EntityHandleV1>,
    recount: Vec<EntityHandleV1>,
    builds: u32,
    /// 最后一次用到它时 Lists::clock 的值（名单满了，换掉最久没用的）
    used: u64,
}

#[derive(Default)]
struct Lists {
    slots: Vec<Listed>,
    clock: u64,
    /// 上一次用的是哪份（一圈循环里问的都是同一份）
    last: usize,
    /// 还没加到 LOOKUPS 上的查表次数
    lookups: u64,
}

impl Lists {
    /// 这个 state + 种子的名单；没有就新开一份（满了换掉最久没用的那份）。
    fn slot(&mut self, state: usize, seed: u64) -> &mut Listed {
        self.clock += 1;
        let same = |l: &Listed| l.state == state && l.seed == seed;
        let i = if self.slots.get(self.last).is_some_and(same) {
            self.last
        } else {
            match self.slots.iter().position(same) {
                Some(i) => i,
                None => {
                    NEW_LISTS.fetch_add(1, Ordering::Relaxed);
                    let i = if self.slots.len() < SLOTS {
                        self.slots.push(Listed::default());
                        self.slots.len() - 1
                    } else {
                        (0..self.slots.len()).min_by_key(|&i| self.slots[i].used).unwrap_or(0)
                    };
                    self.slots[i] = Listed { state, seed, count: usize::MAX, ..Listed::default() };
                    i
                }
            }
        };
        self.last = i;
        let l = &mut self.slots[i];
        l.used = self.clock;
        l
    }
}

thread_local! {
    static LISTED: RefCell<Lists> = RefCell::new(Lists::default());
    /// 这条线程核对对不上的次数到了 STRIKES_OUT：之后只完整数
    static NO_REPAIR: Cell<bool> = const { Cell::new(false) };
    /// 这条线程核对对不上过几次
    static STRIKES: Cell<u32> = const { Cell::new(0) };
    /// 这条线程接下来还有几次名单要每次都核
    static ON_PROBATION: Cell<u32> = const { Cell::new(0) };
}

static LOOKUPS: AtomicU64 = AtomicU64::new(0);
static REPAIRED: AtomicU64 = AtomicU64::new(0);
static EXACT: AtomicU64 = AtomicU64::new(0);
static CHECKED: AtomicU64 = AtomicU64::new(0);
static MISMATCHES: AtomicU64 = AtomicU64::new(0);
static NEW_LISTS: AtomicU64 = AtomicU64::new(0);
static FOR_FRAME: AtomicU64 = AtomicU64::new(0);
static FOR_COUNT: AtomicU64 = AtomicU64::new(0);
static BEYOND_SEEN: AtomicU64 = AtomicU64::new(0);

/// 整个进程里名单的用法（给日志看）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EntityListStats {
    /// entity_at 查表的次数（每条线程攒够一批才加上来，差不到一批）
    pub lookups: u64,
    /// 接着上一份名单修补成的
    pub repaired: u64,
    /// 照游戏的数法完整数的
    pub exact: u64,
    /// 修补成了以后又完整数一遍核对的
    pub checked: u64,
    /// 核对对不上的
    pub mismatches: u64,
    /// 新开的名单（新的 state + 种子）
    pub new_lists: u64,
    /// 因为换了帧重做的
    pub for_frame: u64,
    /// 同一帧里单位数变了重做的
    pub for_count: u64,
    /// 修补凑够了个数、往后却还有有效的编号，没用它的（游戏正在移除一个单位的那会儿）
    pub beyond: u64,
}

pub fn entity_list_stats() -> EntityListStats {
    EntityListStats {
        lookups: LOOKUPS.load(Ordering::Relaxed),
        repaired: REPAIRED.load(Ordering::Relaxed),
        exact: EXACT.load(Ordering::Relaxed),
        checked: CHECKED.load(Ordering::Relaxed),
        mismatches: MISMATCHES.load(Ordering::Relaxed),
        new_lists: NEW_LISTS.load(Ordering::Relaxed),
        for_frame: FOR_FRAME.load(Ordering::Relaxed),
        for_count: FOR_COUNT.load(Ordering::Relaxed),
        beyond: BEYOND_SEEN.load(Ordering::Relaxed),
    }
}

/// 刚问过游戏 entity_count：记下这一帧的单位数，和名单对不上（换了帧、个数变了）名单就作废（句柄留着修补用）。
pub(crate) fn counted(state: usize, seed: u64, tick: usize, n: usize) {
    LISTED.with(|l| {
        if let Ok(mut lists) = l.try_borrow_mut() {
            renew(lists.slot(state, seed), tick, n);
        }
    });
}

fn renew(l: &mut Listed, tick: usize, n: usize) {
    if l.tick != tick || l.count != n {
        if l.ready {
            if l.tick != tick {
                FOR_FRAME.fetch_add(1, Ordering::Relaxed);
            } else {
                FOR_COUNT.fetch_add(1, Ordering::Relaxed);
            }
        }
        l.tick = tick;
        l.count = n;
        l.ready = false;
    }
}

/// entity_at(index) 该给的句柄。`count` / `at` / `valid` 是游戏的 entity_count / entity_at / entity_is_valid。
pub(crate) fn handle_at(
    state: usize,
    seed: u64,
    tick: usize,
    index: usize,
    count: impl Fn() -> usize,
    at: impl Fn(usize) -> EntityHandleV1,
    valid: impl Fn(EntityHandleV1) -> bool,
) -> EntityHandleV1 {
    LISTED.with(|l| {
        // 游戏这几个函数不会回头调 mod，借不到只可能是哪里重入了：那就照旧问游戏
        let Ok(mut lists) = l.try_borrow_mut() else { return at(index) };
        lists.lookups += 1;
        if lists.lookups >= LOOKUPS_BATCH {
            LOOKUPS.fetch_add(lists.lookups, Ordering::Relaxed);
            lists.lookups = 0;
        }
        let l = lists.slot(state, seed);
        if l.tick != tick || l.count == usize::MAX {
            let n = count();
            renew(l, tick, n);
        }
        if !l.ready {
            build(l, &at, &valid);
        }
        l.handles.get(index).copied().unwrap_or(EntityHandleV1::NULL)
    })
}

fn build(l: &mut Listed, at: &impl Fn(usize) -> EntityHandleV1, valid: &impl Fn(EntityHandleV1) -> bool) {
    let n = l.count;
    l.builds = l.builds.wrapping_add(1);
    let probation = ON_PROBATION.with(|c| {
        let left = c.get();
        c.set(left.saturating_sub(1));
        left > 0
    });
    let check = probation || l.builds % CHECK_EVERY == 1;
    let mended =
        !NO_REPAIR.with(Cell::get) && !l.handles.is_empty() && repair_into(&l.handles, n, valid, &mut l.mended) == Mend::Whole;
    if mended && !check {
        REPAIRED.fetch_add(1, Ordering::Relaxed);
        std::mem::swap(&mut l.handles, &mut l.mended);
    } else {
        exact_into(n, at, &mut l.recount);
        EXACT.fetch_add(1, Ordering::Relaxed);
        if mended {
            CHECKED.fetch_add(1, Ordering::Relaxed);
            if l.mended != l.recount {
                strike();
            }
        }
        std::mem::swap(&mut l.handles, &mut l.recount);
    }
    l.ready = true;
}

/// 核对对不上一次：这条线程接下来 [`PROBATION`] 次名单每次都核，累计 [`STRIKES_OUT`] 次就不再修补。
fn strike() {
    MISMATCHES.fetch_add(1, Ordering::Relaxed);
    let strikes = STRIKES.with(|c| {
        c.set(c.get() + 1);
        c.get()
    });
    if strikes >= STRIKES_OUT {
        NO_REPAIR.with(|c| c.set(true));
    } else {
        ON_PROBATION.with(|c| c.set(PROBATION));
    }
}

/// 照游戏的数法：第 0 到 n-1 个，按编号排好。
fn exact_into(n: usize, at: &impl Fn(usize) -> EntityHandleV1, v: &mut Vec<EntityHandleV1>) {
    v.clear();
    v.extend((0..n).map(at).filter(|h| !h.is_null()));
    v.sort_unstable_by_key(|h| h.raw());
    v.dedup();
}

/// 修补出来的结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mend {
    /// 正好 n 个，后面 [`BEYOND`] 个编号里也没有别的有效单位：就是这一帧的名单
    Whole,
    /// 凑不出 n 个，或者留下的已经比 n 多
    Short,
    /// 凑够了 n 个，后面却还有有效的编号
    More,
}

/// 上一份名单（按编号排好的）里还有效的，加上最大编号后面新出来的，正好 n 个、再往后 [`BEYOND`] 个编号里没有别的有效单位，
/// 就是这一帧的名单（还是按编号排好的）；写进 `v`。
fn repair_into(old: &[EntityHandleV1], n: usize, valid: &impl Fn(EntityHandleV1) -> bool, v: &mut Vec<EntityHandleV1>) -> Mend {
    v.clear();
    v.extend(old.iter().copied().filter(|&h| valid(h)));
    if v.len() > n {
        return Mend::Short;
    }
    let mut next = old.last().map_or(1, |h| h.raw() + 1);
    let mut misses = 0;
    while v.len() < n && misses < PROBE {
        let h = EntityHandleV1::from_raw(next);
        next += 1;
        if valid(h) {
            v.push(h);
            misses = 0;
        } else {
            misses += 1;
        }
    }
    if v.len() != n {
        return Mend::Short;
    }
    // 有效的单位不止游戏数出来的这 n 个（游戏正在移除的那个按编号还查得到）：哪个不该在名单里这里分不出来
    for _ in 0..BEYOND {
        if valid(EntityHandleV1::from_raw(next)) {
            BEYOND_SEEN.fetch_add(1, Ordering::Relaxed);
            return Mend::More;
        }
        next += 1;
    }
    Mend::Whole
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// 假的游戏：单位编号表（游戏自己的顺序，不一定按编号）；数一遍、取第 i 个各走多少步都记下来。
    /// `leaving`：游戏正在移除的那个单位——已经不在表里（数不到），按编号问还是有效的。
    #[derive(Default)]
    struct World {
        ids: Vec<usize>,
        steps: usize,
        at_calls: usize,
        leaving: Option<usize>,
    }

    impl World {
        fn count(&mut self) -> usize {
            self.steps += self.ids.len() + 1;
            self.ids.len()
        }
        fn at(&mut self, i: usize) -> EntityHandleV1 {
            self.at_calls += 1;
            self.steps += i + 1;
            self.ids.get(i).map_or(EntityHandleV1::NULL, |&id| EntityHandleV1::from_id(id))
        }
        fn valid(&self, h: EntityHandleV1) -> bool {
            h.id().is_some_and(|id| self.ids.contains(&id) || self.leaving == Some(id))
        }
    }

    /// 附加包常见的写法：数一下，再一个个取（种子 0：测试里一个 state 就是一场比赛）。
    fn listed(w: &RefCell<World>, state: usize, tick: usize) -> Vec<usize> {
        listed_in(w, state, 0, tick)
    }

    fn listed_in(w: &RefCell<World>, state: usize, seed: u64, tick: usize) -> Vec<usize> {
        let n = w.borrow_mut().count();
        counted(state, seed, tick, n);
        (0..n)
            .filter_map(|i| {
                handle_at(state, seed, tick, i, || w.borrow_mut().count(), |j| w.borrow_mut().at(j), |h| w.borrow().valid(h))
                    .id()
            })
            .collect()
    }

    /// 修补得出的名单（不算数就是 None）。
    fn repair(old: &[EntityHandleV1], n: usize, valid: impl Fn(EntityHandleV1) -> bool) -> Option<Vec<EntityHandleV1>> {
        let mut v = Vec::new();
        (repair_into(old, n, &valid, &mut v) == Mend::Whole).then_some(v)
    }

    fn sorted(ids: &[usize]) -> Vec<usize> {
        let mut v = ids.to_vec();
        v.sort();
        v
    }

    #[test]
    fn a_loop_lists_every_unit_in_id_order() {
        let w = RefCell::new(World { ids: vec![4, 0, 9, 2, 7], ..Default::default() });
        assert_eq!(listed(&w, 1, 10), vec![0, 2, 4, 7, 9]);
    }

    #[test]
    fn later_loops_in_the_frame_ask_the_game_nothing_more() {
        let w = RefCell::new(World { ids: (0..120).rev().collect(), ..Default::default() });
        let first = listed(&w, 2, 5);
        let calls = w.borrow().at_calls;
        assert_eq!(calls, 120, "the first loop counts the game's way once");
        for _ in 0..30 {
            assert_eq!(listed(&w, 2, 5), first);
        }
        assert_eq!(w.borrow().at_calls, calls, "30 more loops, no more entity_at calls");
    }

    #[test]
    fn the_next_frame_is_repaired_without_counting_again() {
        let w = RefCell::new(World { ids: (0..60).collect(), ..Default::default() });
        listed(&w, 3, 1);
        let calls = w.borrow().at_calls;
        // one unit gone, two new (their ids after the largest), one id skipped in between (made and removed)
        w.borrow_mut().ids.retain(|&id| id != 17);
        w.borrow_mut().ids.extend([61, 62]);
        let next = listed(&w, 3, 2);
        assert_eq!(next, sorted(&w.borrow().ids));
        assert_eq!(w.borrow().at_calls, calls, "repaired from the old list, no entity_at calls");
    }

    #[test]
    fn a_reused_id_falls_back_to_counting_the_games_way() {
        let w = RefCell::new(World { ids: (0..40).collect(), ..Default::default() });
        listed(&w, 4, 1);
        // a unit gone and a new one under an OLD id: the repair finds 39 + nothing above -> counts the game's way
        w.borrow_mut().ids.retain(|&id| id != 5);
        w.borrow_mut().ids.push(3_000);
        let next = listed(&w, 4, 2);
        assert_eq!(next, sorted(&w.borrow().ids));
    }

    #[test]
    fn a_count_change_inside_a_frame_renews_the_list() {
        let w = RefCell::new(World { ids: vec![0, 1, 2], ..Default::default() });
        assert_eq!(listed(&w, 5, 7), vec![0, 1, 2]);
        w.borrow_mut().ids.push(3);
        assert_eq!(listed(&w, 5, 7), vec![0, 1, 2, 3], "a unit made in the same frame shows at the next count");
    }

    #[test]
    fn another_sim_on_the_thread_never_borrows_the_old_list() {
        let a = RefCell::new(World { ids: (0..10).collect(), ..Default::default() });
        let b = RefCell::new(World { ids: (100..110).collect(), ..Default::default() });
        assert_eq!(listed(&a, 6, 1), (0..10).collect::<Vec<_>>());
        assert_eq!(listed(&b, 7, 1), (100..110).collect::<Vec<_>>());
        assert_eq!(listed(&a, 6, 2), (0..10).collect::<Vec<_>>());
    }

    #[test]
    fn out_of_range_is_null_like_the_game() {
        let w = RefCell::new(World { ids: vec![1, 2], ..Default::default() });
        listed(&w, 8, 1);
        let h = handle_at(8, 0, 1, 5, || w.borrow_mut().count(), |j| w.borrow_mut().at(j), |h| w.borrow().valid(h));
        assert!(h.is_null());
    }

    #[test]
    fn every_64th_list_is_checked_and_mismatches_stop_repairs_in_the_end() {
        let w = RefCell::new(World { ids: (0..20).collect(), ..Default::default() });
        for tick in 1..=CHECK_EVERY as usize + 1 {
            assert_eq!(listed(&w, 9, tick), (0..20).collect::<Vec<_>>());
        }
        // the 65th list was checked against the game's own count (20 more entity_at calls than the first list)
        assert_eq!(w.borrow().at_calls, 40);
        // a lying validity check (the game's view and its by-id lookup disagree): the check catches it
        NO_REPAIR.with(|c| assert!(!c.get()));
        let units = || (0..20).map(EntityHandleV1::from_id).collect::<Vec<_>>();
        // by the lookup there is a 21st unit (id 20): the repair sees it past the 20 it kept and gives up
        let one_more = |h: EntityHandleV1| h.id().is_some_and(|id| id < 21);
        let mut l = Listed { state: 10, tick: 1, count: 20, handles: units(), ..Listed::default() };
        build(&mut l, &|j| w.borrow_mut().at(j), &one_more);
        assert_eq!(l.handles, units(), "the game's own count wins");
        assert_eq!((STRIKES.with(Cell::get), ON_PROBATION.with(Cell::get)), (0, 0), "a repair that gave up is no mismatch");
        // by the lookup unit 0 is gone and a unit 20 is there, none after it: 20 valid, the wrong 20 (the 1st build is a check)
        let fake_valid = |h: EntityHandleV1| h.id().is_some_and(|id| (1..21).contains(&id));
        let stale = || (1..21).map(EntityHandleV1::from_id).collect::<Vec<_>>();
        let mut l = Listed { state: 11, tick: 1, count: 20, handles: stale(), ..Listed::default() };
        build(&mut l, &|j| w.borrow_mut().at(j), &fake_valid);
        assert_eq!(l.handles, units());
        // 对不上一次：不再是这条线程从此只完整数，而是接下来 PROBATION 次每次都核
        assert_eq!((STRIKES.with(Cell::get), ON_PROBATION.with(Cell::get)), (1, PROBATION));
        NO_REPAIR.with(|c| assert!(!c.get(), "one mismatch does not turn repairs off"));
        let calls = w.borrow().at_calls;
        for tick in 2..2 + PROBATION as usize {
            assert_eq!(listed(&w, 9, tick), (0..20).collect::<Vec<_>>());
        }
        assert_eq!(w.borrow().at_calls, calls + 20 * PROBATION as usize, "on probation every list is checked");
        assert_eq!(ON_PROBATION.with(Cell::get), 0);
        let calls = w.borrow().at_calls;
        for tick in 1_000..1_010 {
            assert_eq!(listed(&w, 9, tick), (0..20).collect::<Vec<_>>());
        }
        assert!(w.borrow().at_calls <= calls + 20, "probation over: repaired again, checked every 64th time");
        // 累计 STRIKES_OUT 次才不再修补
        for k in 2..=STRIKES_OUT {
            NO_REPAIR.with(|c| assert!(!c.get()));
            let mut l = Listed { state: 11, tick: 1, count: 20, handles: stale(), ..Listed::default() };
            build(&mut l, &|j| w.borrow_mut().at(j), &fake_valid);
            assert_eq!(l.handles, units());
            assert_eq!(STRIKES.with(Cell::get), k);
        }
        NO_REPAIR.with(|c| assert!(c.get(), "the mismatches turned repairs off on this thread"));
        let calls = w.borrow().at_calls;
        for tick in 2_000..2_005 {
            assert_eq!(listed(&w, 9, tick), (0..20).collect::<Vec<_>>());
        }
        assert_eq!(w.borrow().at_calls, calls + 5 * 20, "every list counted the game's way from here on");
    }

    /// 提速第 7 轮：游戏正在移除的单位按编号还有效、数却数不到它。同一帧又新生成一个单位时个数凑得上，原来修补出来的
    /// 名单多了它、少了新的那个（每 64 次核一遍才发现，那条线程从此只完整数）；现在往后多看几个编号就知道不能用。
    #[test]
    fn a_unit_the_game_is_removing_is_never_listed() {
        let w = RefCell::new(World { ids: (0..10).collect(), ..Default::default() });
        // 让这条线程的名单过了第一次（要核对的那次），后面的都是不核对的修补
        assert_eq!(listed(&w, 50, 1), (0..10).collect::<Vec<_>>());
        assert_eq!(listed(&w, 50, 2), (0..10).collect::<Vec<_>>());
        let calls = w.borrow().at_calls;
        // 4 号正在被移除，同一帧新生成了 10 号：还是 10 个
        {
            let mut world = w.borrow_mut();
            world.ids.retain(|&id| id != 4);
            world.ids.push(10);
            world.leaving = Some(4);
        }
        assert_eq!(listed(&w, 50, 3), vec![0, 1, 2, 3, 5, 6, 7, 8, 9, 10], "what the game counts, not the unit on its way out");
        assert_eq!(w.borrow().at_calls, calls + 10, "counted the game's way");
        // 移除完了：照常修补
        w.borrow_mut().leaving = None;
        let calls = w.borrow().at_calls;
        assert_eq!(listed(&w, 50, 4), vec![0, 1, 2, 3, 5, 6, 7, 8, 9, 10]);
        assert_eq!(w.borrow().at_calls, calls);
        // 正在移除的是上一份名单之后才生成的（11 号）：名单本来就对，只是这一帧稳妥起见照游戏的数法数
        w.borrow_mut().leaving = Some(11);
        assert_eq!(listed(&w, 50, 5), vec![0, 1, 2, 3, 5, 6, 7, 8, 9, 10]);
        // 正在移除一个、没有新的：个数少一个，留下的比它多，也是照游戏的数法数
        {
            let mut world = w.borrow_mut();
            world.ids.retain(|&id| id != 7);
            world.leaving = Some(7);
        }
        assert_eq!(listed(&w, 50, 6), vec![0, 1, 2, 3, 5, 6, 8, 9, 10]);
        assert_eq!((STRIKES.with(Cell::get), NO_REPAIR.with(Cell::get)), (0, false), "none of this is a mismatch");
        // 直接看修补：凑够了个数，后面还有有效的编号就不算数
        let old: Vec<EntityHandleV1> = (0..10).map(EntityHandleV1::from_id).collect();
        let lies = |h: EntityHandleV1| h.id().is_some_and(|id| id < 10 || id == 10 + BEYOND - 1);
        assert_eq!(repair(&old, 10, lies), None);
        let far = |h: EntityHandleV1| h.id().is_some_and(|id| id < 10 || id == 10 + BEYOND);
        assert_eq!(repair(&old, 10, far), Some(old.clone()), "only the next BEYOND ids are looked at");
    }

    #[test]
    fn the_match_hooks_and_the_ai_views_keep_their_own_lists() {
        // one game, two state pointers (the match hook's and the AI view's) taking turns inside every frame
        let w = RefCell::new(World { ids: (0..80).collect(), ..Default::default() });
        for tick in 1..=20 {
            for _ in 0..5 {
                assert_eq!(listed_in(&w, 20, 7, tick), (0..80).collect::<Vec<_>>());
                assert_eq!(listed_in(&w, 21, 7, tick), (0..80).collect::<Vec<_>>());
            }
        }
        // each counted the game's way once (their first frame), repaired after that
        assert_eq!(w.borrow().at_calls, 2 * 80);
    }

    #[test]
    fn two_games_on_one_state_address_never_share_a_list() {
        // the same address in two matches one after the other (the same frame number in both)
        let a = RefCell::new(World { ids: (0..30).collect(), ..Default::default() });
        let b = RefCell::new(World { ids: (5..35).collect(), ..Default::default() });
        assert_eq!(listed_in(&a, 30, 1, 9), (0..30).collect::<Vec<_>>());
        assert_eq!(listed_in(&b, 30, 2, 9), (5..35).collect::<Vec<_>>());
        assert_eq!(listed_in(&a, 30, 1, 9), (0..30).collect::<Vec<_>>());
    }

    #[test]
    fn more_contexts_than_slots_stay_right() {
        let w = RefCell::new(World { ids: (0..12).collect(), ..Default::default() });
        for tick in 1..=4 {
            for state in 40..40 + 2 * SLOTS {
                assert_eq!(listed_in(&w, state, 3, tick), (0..12).collect::<Vec<_>>());
            }
        }
    }

    #[test]
    fn the_work_drops_from_square_to_line() {
        // 100 units, 30 loops a frame, 10 frames: the game's own way is 30 * 10 * (1 + 2 + ... + 100) steps
        let w = RefCell::new(World { ids: (0..100).collect(), ..Default::default() });
        for tick in 1..=10 {
            for _ in 0..30 {
                listed(&w, 12, tick);
            }
        }
        let steps = w.borrow().steps;
        let old_way = 10 * 30 * (100 * 101 / 2 + 101);
        assert!(steps * 10 < old_way, "{steps} steps vs {old_way}");
    }
}
