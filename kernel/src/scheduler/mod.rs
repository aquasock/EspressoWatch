#![allow(dead_code)]

use alloc::collections::BTreeMap;

use crate::arch::xtensa::context::{self, Context};
use crate::arch::xtensa::interrupts;
use crate::arch::xtensa::sync::Mutex;
use crate::prelude::*;

pub mod core_sync;
pub mod policy;
pub mod process;
pub mod task;

use task::{Task, TaskState, Tid};

const QUANTUM_TICKS: u32 = 5;

const IDLE_TID: Tid = 0;

pub const PRIO_DEFAULT: u8 = 20;

pub fn set_task_priority(tid: Tid, prio: u8) {
    let clamped = prio.clamp(1, 40);
    let _ = with_sched(|s| {
        if let Some(t) = s.tasks.get_mut(&tid) {
            t.priority = clamped;
        }
    });
}

pub fn task_stack_bounds(tid: Tid) -> Option<(usize, usize)> {
    with_sched(|s| {
        s.tasks
            .get(&tid)
            .map(|t| (t.stack_base as usize, t.stack_base as usize + t.stack_size))
    })
    .flatten()
}

struct Scheduler {
    tasks: BTreeMap<Tid, Box<Task>>,

    ready: Vec<Tid>,

    current: Tid,

    idle: Tid,

    next_tid: Tid,

    slice_remaining: u32,

    #[cfg(feature = "smp")]
    slice_remaining1: u32,

    #[cfg(feature = "smp")]
    current1: Tid,

    #[cfg(feature = "smp")]
    idle1: Tid,

    /// The task each core last switched away from, until that core enters
    /// `preempt_switch` again.
    ///
    /// `preempt_switch` runs on the outgoing task's stack and keeps using it
    /// after the lock is released, all the way to the `rfe`. `current` already
    /// names the next task by then, so without this the other core sees a
    /// zombie nobody is running and frees the stack under this one. With one
    /// core the window cannot be observed: interrupts are masked throughout.
    #[cfg(feature = "smp")]
    leaving: [Option<Tid>; 2],
}

impl Scheduler {
    fn ctx_ptr(&self, tid: Tid) -> Option<*const Context> {
        self.tasks.get(&tid).map(|t| &t.context as *const Context)
    }

    fn ctx_ptr_mut(&mut self, tid: Tid) -> Option<*mut Context> {
        self.tasks
            .get_mut(&tid)
            .map(|t| &mut t.context as *mut Context)
    }

    fn reap_zombies_except(&mut self, keep: Tid) {
        let mut dead: Vec<Tid> = Vec::new();
        for (tid, t) in self.tasks.iter() {
            if t.state == TaskState::Zombie && *tid != keep {
                #[cfg(feature = "smp")]
                {
                    if *tid == self.current
                        || *tid == self.current1
                        || self.leaving.contains(&Some(*tid))
                    {
                        continue;
                    }
                }
                dead.push(*tid);
            }
        }
        for tid in dead {
            self.ready.retain(|x| *x != tid);

            self.tasks.remove(&tid);
        }
    }
}

static SCHED: Mutex<Option<Scheduler>> = Mutex::new(None);

impl Scheduler {
    /// Whether a ready task on core 0 has a higher priority than the running
    /// one. The tick asks, so such a task waits at most one tick even if the
    /// interrupt that announced it landed on an esp-wifi stack, where no switch
    /// is possible.
    fn outranked(&self) -> bool {
        let running = match self.tasks.get(&self.current) {
            Some(t) => t.priority,
            None => return false,
        };
        self.ready.iter().any(|tid| {
            self.tasks
                .get(tid)
                .map_or(false, |t| t.priority > running && t.affinity != Some(1))
        })
    }
}

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

static NEED_RESCHED: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];

/// Stack pointer at which the most recent level-1 interrupt was taken.
///
/// `__level_1_interrupt` records `save_frame.A1` here before dispatching, so
/// `tick` can tell, from the exact interrupted stack pointer rather than from
/// its own deeper frame, whether the tick landed on a task stack or on an
/// esp-wifi heap stack. Level-1 interrupts are masked while their handler
/// runs, so nothing can overwrite the value between the note and the tick.
static ISR_SP: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];

pub fn note_isr_sp(sp: usize) {
    let core = core_id();
    if core < 2 {
        ISR_SP[core].store(sp, Ordering::Relaxed);
    }
}

static RESTART_SYSCALL: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];

pub fn set_restart_syscall() {
    let core = core_id();
    RESTART_SYSCALL[core].store(true, Ordering::Relaxed);
}

pub fn take_restart_syscall() -> bool {
    let core = core_id();
    RESTART_SYSCALL[core].swap(false, Ordering::Relaxed)
}

pub fn set_need_resched() {
    let core = core_id();
    NEED_RESCHED[core].store(true, Ordering::Relaxed);
}

pub fn set_need_resched_core(core: usize) {
    if core < 2 {
        NEED_RESCHED[core].store(true, Ordering::Relaxed);
    }
}

/// Makes core 0 reschedule now instead of at its next 10 ms tick.
///
/// Waking a task only marks it ready. From core 0 the request is taken on the
/// way out of the current trap or at the next interrupt; from core 1 it needs
/// an interrupt, and the one `quiesce` owns does nothing when no hold is asked
/// for.
pub fn resched_core0() {
    set_need_resched_core(0);
    #[cfg(feature = "smp")]
    if core_id() != 0 {
        crate::arch::xtensa::quiesce::interrupt_core0();
    }
}

pub fn clear_need_resched() {
    let core = core_id();
    NEED_RESCHED[core].store(false, Ordering::Relaxed);
}

pub fn need_resched() -> bool {
    let core = core_id();
    NEED_RESCHED[core].load(Ordering::Relaxed)
}

fn with_sched<R>(f: impl FnOnce(&mut Scheduler) -> R) -> Option<R> {
    interrupts::critical_section(|| {
        let mut guard = SCHED.lock();
        guard.as_mut().map(f)
    })
}

/// Reporte de watermark de pila de todas las tasks (D-10), como texto para /proc/stacks.
/// Recoge los datos bajo el lock SCHED (solo lecturas de memoria + clones de nombre) y
/// formatea FUERA del lock, para minimizar el tiempo con interrupciones apagadas.
pub fn stacks_report() -> String {
    let rows: Vec<(Tid, Option<u32>, String, TaskState, usize, usize, u32)> = with_sched(|s| {
        s.tasks
            .iter()
            .map(|(tid, t)| {
                (
                    *tid,
                    t.name.clone(),
                    t.state,
                    t.stack_high_water(),
                    t.stack_size,
                    t.switches,
                )
            })
            .collect::<Vec<_>>()
    })
    .unwrap_or_default()
    .into_iter()
    .map(|(tid, name, state, used, size, switches)| {
        let pid = crate::scheduler::process::PROCESS_TABLE.lock().pid_of_tid(tid);
        (tid, pid, name, state, used, size, switches)
    })
    .collect();

    let mut out = String::from("pid\ttid\tname\tstate\tused\tsize\tfree\tsw\n");
    for (tid, pid, name, state, used, size, switches) in rows {
        let st = match state {
            TaskState::Ready => "ready",
            TaskState::Running => "run",
            TaskState::Blocked => "blocked",
            TaskState::Zombie => "zombie",
        };
        let pid_str = match pid {
            Some(p) => alloc::format!("{}", p),
            None => String::from("-"),
        };
        out.push_str(&alloc::format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            pid_str,
            tid,
            name,
            st,
            used,
            size,
            size.saturating_sub(used),
            switches
        ));
    }
    out
}

pub fn init() {
    interrupts::critical_section(|| {
        let mut guard = SCHED.lock();
        if guard.is_some() {
            return;
        }
        let mut sched = Scheduler {
            tasks: BTreeMap::new(),
            ready: Vec::new(),
            current: IDLE_TID,
            idle: IDLE_TID,
            next_tid: IDLE_TID + 1,
            slice_remaining: QUANTUM_TICKS,
            #[cfg(feature = "smp")]
            slice_remaining1: QUANTUM_TICKS,
            #[cfg(feature = "smp")]
            current1: IDLE_TID,
            #[cfg(feature = "smp")]
            idle1: IDLE_TID,
            #[cfg(feature = "smp")]
            leaving: [None; 2],
        };

        if let Ok(idle) = Task::new(
            IDLE_TID,
            "idle",
            idle_entry,
            0,
            layout::DEFAULT_STACK_SIZE,
            0,
            false,
            false,
        ) {
            let mut t = idle;
            t.affinity = Some(0);
            sched.tasks.insert(IDLE_TID, t);
        }

        #[cfg(feature = "smp")]
        {
            let idle1_tid = sched.next_tid;
            sched.next_tid += 1;
            if let Ok(idle1) = Task::new(
                idle1_tid,
                "idle1",
                idle_entry,
                0,
                layout::DEFAULT_STACK_SIZE,
                0,
                false,
                false,
            ) {
                let mut t = idle1;
                t.affinity = Some(1);
                sched.tasks.insert(idle1_tid, t);
            }
            sched.idle1 = idle1_tid;
            sched.current1 = idle1_tid;
        }

        *guard = Some(sched);
    });
}

pub fn spawn(
    name: &str,
    entry: fn(usize),
    arg: usize,
    stack_size: usize,
    priority: u8,
    is_user: bool,
) -> KResult<Tid> {
    spawn_inner(name, entry, arg, stack_size, priority, is_user, false, false)
}

/// Creates the task in `Blocked` and does not queue it, so the caller can finish
/// setting it up before it can be scheduled. Pair with `unblock_task`.
///
/// `spawn` queues the task immediately, which means it can run before the caller
/// has registered its pid. A task without a pid falls back to pid 0 in every fd
/// operation (see `vfs::write`), so anything that must own its own fd table has
/// to be created blocked, registered, and only then unblocked.
pub fn spawn_blocked(
    name: &str,
    entry: fn(usize),
    arg: usize,
    stack_size: usize,
    priority: u8,
    is_user: bool,
) -> KResult<Tid> {
    spawn_inner(name, entry, arg, stack_size, priority, is_user, true, false)
}

/// Like [`spawn_blocked`], but asks for the task stack from the internal-SRAM
/// stack slot when it is free. The scheduler falls back to the PSRAM heap if
/// the slot is busy or the requested size does not fit it.
pub fn spawn_blocked_internal_stack(
    name: &str,
    entry: fn(usize),
    arg: usize,
    stack_size: usize,
    priority: u8,
    is_user: bool,
) -> KResult<Tid> {
    spawn_inner(name, entry, arg, stack_size, priority, is_user, true, true)
}

fn spawn_inner(
    name: &str,
    entry: fn(usize),
    arg: usize,
    stack_size: usize,
    priority: u8,
    is_user: bool,
    start_blocked: bool,
    internal_stack: bool,
) -> KResult<Tid> {
    let reserved = with_sched(|s| match s.next_tid.checked_add(1) {
        Some(next) => {
            let tid = s.next_tid;
            s.next_tid = next;
            Ok(tid)
        }
        None => Err(KError::TableFull),
    });
    let tid = match reserved {
        Some(Ok(tid)) => tid,
        Some(Err(e)) => return Err(e),
        None => return Err(KError::NotSupported),
    };

    let mut task = Task::new(
        tid,
        name,
        entry,
        arg,
        stack_size,
        priority,
        is_user,
        internal_stack,
    )?;
    // Everything defaults to core 0. The emulator's spawn takes the internal
    // stack slot and is pinned to core 1 so it never shares a core with the
    // system tasks.
    task.affinity = if internal_stack { Some(1) } else { Some(0) };
    if start_blocked {
        task.state = TaskState::Blocked;
    }

    let inserted = with_sched(|s| {
        s.tasks.insert(tid, task);
        if !start_blocked {
            s.ready.push(tid);
        }
    });
    match inserted {
        Some(()) => Ok(tid),

        None => Err(KError::NotSupported),
    }
}

pub fn yield_now() {
    crate::syscall::invoke(
        crate::syscall::Syscall::Yield as usize,
        [0; crate::syscall::MAX_ARGS],
    );
}

pub fn exit(code: i32) -> ! {
    mark_zombie(code);

    set_need_resched();

    crate::syscall::invoke(
        crate::syscall::Syscall::Exit as usize,
        [code as usize; crate::syscall::MAX_ARGS],
    );

    loop {
        core::hint::spin_loop();
    }
}

pub fn mark_zombie(code: i32) {
    with_sched(|s| {
        #[cfg(feature = "smp")]
        let cur = if core_id() == 1 {
            s.current1
        } else {
            s.current
        };
        #[cfg(not(feature = "smp"))]
        let cur = s.current;

        if let Some(t) = s.tasks.get_mut(&cur) {
            t.state = TaskState::Zombie;
            t.exit_code = code;
        }

        s.ready.retain(|x| *x != cur);
    });
}

pub fn tick() {
    // Where was the CPU when the timer interrupted it? The timer ISR runs on
    // the interrupted stack, so a tick that lands on an esp-wifi heap stack
    // (API-002) has no owner here. Doing scheduler work there would allocate
    // inside `wake_sleepers` on stack headroom that is not ours, and the
    // reschedule request the tick raises could not be taken anyway, because
    // `preempt_switch` refuses to save a foreign frame. Skip the whole tick
    // instead: the systimer interrupt is still cleared and counted, sleepers
    // have absolute deadlines so the next tick on an owned stack wakes them,
    // and the quantum loses at most that one tick. `sched_foreign_ticks` in
    // /proc/stat counts these skips.
    let core = core_id();
    let sp = if core < 2 {
        ISR_SP[core].load(Ordering::Relaxed)
    } else {
        0
    };

    let state = with_sched(|s| {
        let owned = s.tasks.values().any(|t| {
            let base = t.stack_base as usize;
            base != 0 && sp >= base && sp <= base + t.stack_size
        });
        if !owned {
            return None;
        }
        #[cfg(feature = "smp")]
        let (remaining, on_idle) = if core == 1 {
            (&mut s.slice_remaining1, s.current1 == s.idle1)
        } else {
            (&mut s.slice_remaining, s.current == s.idle)
        };
        #[cfg(not(feature = "smp"))]
        let (remaining, on_idle) = (&mut s.slice_remaining, s.current == s.idle);
        if *remaining > 0 {
            *remaining -= 1;
        }
        let expired = *remaining == 0;
        Some((expired || s.outranked(), on_idle))
    });

    let (expired, on_idle) = match state {
        Some(Some(v)) => v,
        Some(None) => {
            FOREIGN_TICKS.fetch_add(1, Ordering::Relaxed);
            return;
        }
        None => return,
    };

    // Outside the lock: a counter is not worth holding the scheduler for.
    if on_idle {
        IDLE_TICKS.fetch_add(1, Ordering::Relaxed);
    }

    // Also outside `with_sched`, and that placement is load-bearing.
    // `wake_sleepers` takes SLEEPERS and then SCHED (through `unblock_task`),
    // while `sleep_until_tick` takes SLEEPERS and then SCHED (through
    // `block_current_noswitch`). Both agree on that order, so nesting this call
    // inside `with_sched` would be the one place taking them the other way
    // round and would deadlock against a task going to sleep.
    wake_sleepers();

    if expired {
        set_need_resched();
    }
}

/// The AppCpu's timer tick: slice accounting and reschedule only. The global
/// tick counter, sleeper deadlines and wakeups stay on core 0.
#[cfg(feature = "smp")]
pub fn tick_core1() {
    let sp = ISR_SP[1].load(Ordering::Relaxed);
    let expired = with_sched(|s| {
        let owned = s.tasks.values().any(|t| {
            let base = t.stack_base as usize;
            base != 0 && sp >= base && sp <= base + t.stack_size
        });
        if !owned {
            return false;
        }
        if s.slice_remaining1 > 0 {
            s.slice_remaining1 -= 1;
        }
        s.slice_remaining1 == 0
    })
    .unwrap_or(false);
    if expired {
        set_need_resched();
    }
}

/// Tasks waiting on a deadline, as `(absolute tick, tid)`.
///
/// The whole point of a scheduler is that a task which has nothing to do stops
/// being runnable. Before this existed every periodic task in the kernel waited
/// by looping on `uptime_ms()` and calling `yield_now()`, which is not waiting:
/// the task stays in the ready queue, so the idle task never runs, the CPU never
/// sleeps, and the machine burned about 33,000 context switches per second doing
/// nothing. A sleeper leaves the ready queue and is put back by the tick.
static SLEEPERS: Mutex<Vec<(usize, Tid)>> = Mutex::new(Vec::new());

/// Blocks the caller until the timer tick counter reaches `deadline`.
///
/// `deadline` is absolute, in ticks, so a caller that wakes early or late cannot
/// drift a period. A deadline already in the past returns immediately, which is
/// what makes this safe to call in a loop that computes the next deadline from
/// the previous one.
///
/// Kernel-task callers only. A syscall handler must use
/// [`sleep_until_tick_noswitch`], because the `yield_now` at the end of this
/// re-enters dispatch -- the hazard core-reference API-008 records.
pub fn sleep_until_tick(deadline: usize) {
    if !sleep_until_tick_noswitch(deadline) {
        return;
    }
    yield_now();
}

/// Parks the caller on the sleep queue and returns whether it actually blocked.
///
/// Safe from a syscall handler: it marks the task Blocked and sets NEED_RESCHED
/// but never calls `yield_now`, so the switch happens at syscall exit, which is
/// the same shape `sys_wait` uses. The caller must not touch shared state that a
/// waker needs after this returns.
pub fn sleep_until_tick_noswitch(deadline: usize) -> bool {
    let now = crate::arch::xtensa::timer::ticks();
    if deadline <= now {
        return false;
    }

    let tid = current();
    // The push and the block must happen with SLEEPERS held. `unblock_task`
    // no-ops on a task that is not Blocked, so a wake landing between the push
    // and the block would be discarded and the task would then sleep until a
    // tick that is already counted -- a lost wakeup with the task gone for good.
    // `block_current_noswitch` only marks the task and sets NEED_RESCHED; the
    // actual switch happens at the end of the syscall, by which time the guard
    // is dropped.
    {
        let mut waiters = SLEEPERS.lock();
        waiters.push((deadline, tid));
        block_current_noswitch();
    }
    true
}

/// Blocks for at least `ms` milliseconds of timer ticks.
///
/// Rounds up, so a request for 1 ms at 100 Hz sleeps a full tick rather than
/// returning without having blocked at all -- which would silently turn every
/// short wait back into the busy loop this replaces.
pub fn sleep_ms(ms: u64) {
    let now = crate::arch::xtensa::timer::ticks();
    sleep_until_tick(now.saturating_add(ms_to_ticks(ms)));
}

/// The syscall-handler form of [`sleep_ms`]: parks without re-entering dispatch.
pub fn sleep_ms_noswitch(ms: u64) -> bool {
    let now = crate::arch::xtensa::timer::ticks();
    sleep_until_tick_noswitch(now.saturating_add(ms_to_ticks(ms)))
}

/// Rounds up, so a sub-tick sleep still sleeps a whole tick.
fn ms_to_ticks(ms: u64) -> usize {
    let hz = crate::arch::xtensa::timer::TICK_HZ as u64;
    let ticks = (ms.saturating_mul(hz) + 999) / 1000;
    ticks.max(1) as usize
}

/// Wakes every sleeper whose deadline has passed. Called from the tick.
pub fn wake_sleepers() {
    let now = crate::arch::xtensa::timer::ticks();

    // Partition in place under the lock, then wake outside it. `unblock_task`
    // takes SCHED, and holding SLEEPERS across that is only safe because the
    // sleep path takes them in the same order -- see the note in `tick`.
    let mut due: Vec<Tid> = Vec::new();
    {
        let mut waiters = SLEEPERS.lock();
        let mut i = 0;
        while i < waiters.len() {
            if waiters[i].0 <= now {
                let (_, tid) = waiters.swap_remove(i);
                due.push(tid);
            } else {
                i += 1;
            }
        }
    }

    for tid in due {
        unblock_task(tid);
    }
}

/// How many tasks are currently asleep on a deadline. Diagnostics only.
pub fn sleeper_count() -> usize {
    SLEEPERS.lock().len()
}

// ---- Events: blocking on something another task completes ----

/// Event ids. Small and fixed, so the generation array stays a plain array.
pub const EVENT_SCAN: u32 = 0;
/// GPIO 12 falling edge from the touch controller has a report waiting.
pub const EVENT_TOUCH: u32 = 1;
/// The panel session has new output or a decoded key waiting for its task.
pub const EVENT_PANEL: u32 = 2;
/// A client has handed a frame to the frame sender.
pub const EVENT_FRAME: u32 = 3;
/// An input event was queued for the glass owner on `/dev/input/event0`.
pub const EVENT_INPUT: u32 = 4;
const EVENT_COUNT: usize = 5;

struct EventState {
    waiters: Vec<(u32, Tid)>,
    /// Bumped once per `wake_event`, so a waiter that armed after the event had
    /// already fired returns instead of blocking for a wakeup that has passed.
    gens: [u32; EVENT_COUNT],
}

/// Waiters and generations for the events above.
///
/// Lock order, and it is the whole reason this is one struct rather than two
/// statics: EVENTS is taken before SLEEPERS, which is taken before SCHED. A
/// timed event wait holds all three at once while it blocks; `wake_event` holds
/// EVENTS and then SCHED; `wake_sleepers` holds SLEEPERS and then SCHED. Every
/// path agrees, so none of them can deadlock against another.
static EVENTS: Mutex<EventState> = Mutex::new(EventState {
    waiters: Vec::new(),
    gens: [0; EVENT_COUNT],
});

/// The event's current generation. Arm with this *before* asking for the work.
///
pub fn event_generation(ev: u32) -> u32 {
    if ev as usize >= EVENT_COUNT {
        return 0;
    }
    EVENTS.lock().gens[ev as usize]
}

/// Blocks the caller until `wake_event(ev)` runs, or until `ms` elapse.
///
/// Returns true if the event fired, false if the deadline won. The `seen`
/// generation is what makes this race-free: the caller reads it before asking
/// for the work, so a completion that lands between the request and this call
/// is reported immediately instead of being waited for forever. The check and
/// the registration both happen under the EVENTS lock that `wake_event` also
/// takes, so a wakeup cannot slip between them.
///
/// The deadline is registered with the ordinary sleepers, which means one wake
/// path can win without the other ever noticing: `unblock_task` no-ops on a
/// task that is not Blocked, so a double wake is harmless and the loser's
/// queue entry is cleaned up on the way out.
pub fn wait_event_timeout(ev: u32, seen: u32, ms: u64) -> bool {
    if ev as usize >= EVENT_COUNT {
        return false;
    }
    let deadline = crate::arch::xtensa::timer::ticks().saturating_add(ms_to_ticks(ms));
    let tid = current();

    let blocked = {
        let mut st = EVENTS.lock();
        if st.gens[ev as usize] != seen {
            // Already fired. Return without ever having blocked.
            return true;
        }
        st.waiters.push((ev, tid));
        // Registered under EVENTS and then SLEEPERS, in that order, matching
        // the global order documented on `EVENTS`.
        {
            let mut sleepers = SLEEPERS.lock();
            sleepers.push((deadline, tid));
        }
        block_current_noswitch();
        true
    };
    if blocked {
        yield_now();
    }

    // Which of the two woke us? The generation says whether the event fired; if
    // it did not, the deadline did and the event entry is stale.
    let fired = {
        let mut st = EVENTS.lock();
        let fired = st.gens[ev as usize] != seen;
        st.waiters.retain(|&(e, t)| !(e == ev && t == tid));
        fired
    };
    if fired {
        // The sleeper entry must go, or it would sit there until its deadline
        // and unblock a task that has long since moved on.
        SLEEPERS.lock().retain(|&(_, t)| t != tid);
    }
    fired
}

/// Wakes every task waiting on `ev` and bumps its generation.
pub fn wake_event(ev: u32) {
    if ev as usize >= EVENT_COUNT {
        return;
    }
    let mut due: Vec<Tid> = Vec::new();
    {
        let mut st = EVENTS.lock();
        st.gens[ev as usize] = st.gens[ev as usize].wrapping_add(1);
        let mut i = 0;
        while i < st.waiters.len() {
            if st.waiters[i].0 == ev {
                due.push(st.waiters.swap_remove(i).1);
            } else {
                i += 1;
            }
        }
    }
    // Outside the lock: `unblock_task` takes SCHED.
    for tid in due {
        unblock_task(tid);
    }
}

/// How many tasks are blocked on events. Diagnostics only.
pub fn event_waiter_count() -> usize {
    EVENTS.lock().waiters.len()
}

pub fn current() -> Tid {
    #[cfg(feature = "smp")]
    let cur = {
        let c = core_id();
        with_sched(|s| if c == 1 { s.current1 } else { s.current })
    };
    #[cfg(not(feature = "smp"))]
    let cur = with_sched(|s| s.current);
    cur.unwrap_or(IDLE_TID)
}

pub fn run() -> ! {
    let _prev = interrupts::disable();
    let mut target: Option<(u32, bool, u32)> = None;
    {
        let mut guard = SCHED.lock();
        if let Some(s) = guard.as_mut() {
            let first = policy::next_ready(s, 0).unwrap_or(s.idle);
            if let Some(t) = s.tasks.get_mut(&first) {
                t.state = TaskState::Running;
            }
            s.current = first;
            s.slice_remaining = QUANTUM_TICKS;
            let task = s.tasks.get(&first).unwrap();
            let base = task.stack_base as u32;
            let top = (task.stack_base as usize + task.stack_size) as u32;
            crate::mm::mpu::configure_stack_guard(0, base, top);

            let fp = &task.context.frame as *const _ as u32;
            target = Some((fp, task.is_user, task.context.frame.A1));
        }
    }

    if let Some((frame_ptr, is_user, sp)) = target {
        // Port instrumentation: points on both sides of the first context switch.
        // A print here proves the scheduler chose a task and is about to hand the
        // CPU to it; the matching print at the top of init_sup tells us whether
        // the switch itself worked. `println!` writes the USB Serial/JTAG endpoint
        // directly and does not go through a session channel, so it works no matter
        // which task is running -- which is what makes it usable to separate a
        // faulting switch from a console that stops delivering.
        crate::println!("[sched] switching to tid frame={:#x} user={} sp={:#x}", frame_ptr, is_user, sp);
        crate::mm::mpu::prepare_world_switch(is_user, sp);
        unsafe {
            context::resume_task(frame_ptr);
        }
    }

    crate::println!("[sched] resume_task returned without a task; idling");

    loop {
        core::hint::spin_loop();
    }
}

fn idle_entry(_arg: usize) {
    loop {
        unsafe {
            core::arch::asm!("waiti 0");
        }
        yield_now();
    }
}

fn task_trampoline(tid: usize) {
    let tid = tid as Tid;
    let start = with_sched(|s| s.tasks.get(&tid).map(|t| (t.start_entry, t.start_arg))).flatten();
    if let Some((entry, arg)) = start {
        entry(arg);
    }
    exit(0);
}

#[inline(always)]
fn core_id() -> usize {
    #[cfg(feature = "smp")]
    {
        match esp_hal::Cpu::current() {
            esp_hal::Cpu::AppCpu => 1,
            _ => 0,
        }
    }
    #[cfg(not(feature = "smp"))]
    {
        0
    }
}

/// Counts switches skipped because the CPU was not on the current task's stack.
///
/// Not an error count: a nonzero value means the guard in `preempt_switch` is
/// doing its job. Exposed as `sched_deferred` in /proc/stat. Since `tick` skips
/// foreign-stack ticks before raising a reschedule, tick-driven deferrals no
/// longer occur (`sched_foreign_ticks` counts those skips); a nonzero value
/// here means a reschedule was requested on a foreign stack by another path.
///
/// There used to be a `no_preempt_enter` / `no_preempt_exit` nesting counter
/// here, meant to hold the scheduler off while our own code was inside esp-wifi.
/// It was removed rather than wired up, for three reasons. Nothing ever called
/// it, so it had never masked anything -- the guard below is the only protection
/// these frames have had, which the measurements confirm is enough (zero to five
/// deferrals a boot, no fault in thirteen boots). It could not have covered the
/// majority of them anyway: esp-wifi's own timer ISR calls its task switch
/// unconditionally at 100 Hz, so it replaces *this* scheduler's task mid-run and
/// the foreign frame appears when ours lands afterwards, at a moment no mask of
/// ours would be set. And a global mask is wrong under `smp`, where it would
/// suppress preemption on the other core as well; a per-core version would be a
/// new mechanism, not a repair of an existing one. A comment claiming a masking
/// mechanism that did not exist is worse than no comment, which is why this one
/// records the decision.
static DEFERRED: AtomicU32 = AtomicU32::new(0);

/// Counts times `current` was found stale and corrected from the stack pointer.
static REPAIRED: AtomicU32 = AtomicU32::new(0);

/// Ticks that arrived while the CPU was on a stack no task owns.
///
/// The timer interrupted esp-wifi running on one of its heap stacks. `tick`
/// leaves the slice, the sleepers and the reschedule request alone and counts
/// the skip here, exposed as `sched_foreign_ticks` in /proc/stat and
/// /proc/interrupts.
static FOREIGN_TICKS: AtomicU32 = AtomicU32::new(0);

/// The last foreign frame seen, waiting to be printed from a task.
///
/// `preempt_switch` records this on a stack that belongs to no task -- esp-wifi
/// runs parts of itself on heap stacks -- from inside a critical interrupt with
/// the scheduler lock held. Printing there cloned the current task's name (a
/// heap allocation) and drove the USB-Serial-JTAG FIFO through a bounded spin:
/// work with side effects, on a stack whose headroom is not ours. It is the
/// only way this diagnostic could plausibly perturb the esp-wifi BLE bring-up
/// it usually precedes, so the interrupt now records the frame's numbers in
/// atomics and `report_foreign_frame` formats them afterwards, from a task.
///
/// The record keeps the first frame after the last report, so every occurrence
/// is described rather than only the first of the boot. Printing is capped by
/// `FOREIGN_REPORT_MAX` so a run of these cannot flood the console; the count
/// in `sched_deferred` remains exact either way.
static FOREIGN_PENDING: AtomicBool = AtomicBool::new(false);
static FOREIGN_TID: AtomicU32 = AtomicU32::new(u32::MAX);
static FOREIGN_USER: AtomicBool = AtomicBool::new(false);
static FOREIGN_SP: AtomicU32 = AtomicU32::new(0);
static FOREIGN_PC: AtomicU32 = AtomicU32::new(0);
static FOREIGN_AT_MS: AtomicU32 = AtomicU32::new(0);
static FOREIGN_REPORTED: AtomicU32 = AtomicU32::new(0);

/// How many foreign frames are described on the console, per boot.
const FOREIGN_REPORT_MAX: u32 = 8;

/// Ticks that arrived while the idle task was the current task.
///
/// `/proc/stat` used to invent its whole cpu line as fixed fractions of
/// uptime, so it printed the same 10/30/50 split whether the machine was
/// busy or asleep, and could not answer the one question it exists for: is
/// anything actually running? Counting the ticks that land on idle is the
/// cheapest honest replacement -- everything else is work.
static IDLE_TICKS: AtomicU32 = AtomicU32::new(0);

/// Context switches the scheduler actually performed.
///
/// Counted at the single point where the outgoing frame is replaced, so it
/// cannot drift from reality the way a value derived from uptime does.
static SWITCHES: AtomicU32 = AtomicU32::new(0);

pub fn repaired_switches() -> u32 {
    REPAIRED.load(Ordering::Relaxed)
}

pub fn deferred_switches() -> u32 {
    DEFERRED.load(Ordering::Relaxed)
}

pub fn foreign_ticks() -> u32 {
    FOREIGN_TICKS.load(Ordering::Relaxed)
}

pub fn idle_ticks() -> u32 {
    IDLE_TICKS.load(Ordering::Relaxed)
}

pub fn switches() -> u32 {
    SWITCHES.load(Ordering::Relaxed)
}

/// Prints a foreign frame recorded by `preempt_switch`, if one is waiting.
///
/// Safe to call from any ordinary task: it takes the scheduler lock briefly to
/// resolve the task name and prints only outside it. Never call it from inside
/// `preempt_switch` or while holding `SCHED`.
///
/// Returns whether a line was printed. The line keeps the shape the boot logs
/// have always had and appends the uptime and the running count, which the
/// interrupt cannot format.
pub fn report_foreign_frame() -> bool {
    // Reading the five fields and clearing the flag together keeps one line from
    // mixing two frames: with interrupts off, the ISR cannot record between the
    // load and the clear.
    let prev = interrupts::disable();
    let pending = FOREIGN_PENDING.swap(false, Ordering::Relaxed);
    let tid = FOREIGN_TID.load(Ordering::Relaxed);
    let user = FOREIGN_USER.load(Ordering::Relaxed);
    let sp = FOREIGN_SP.load(Ordering::Relaxed);
    let pc = FOREIGN_PC.load(Ordering::Relaxed);
    let at = FOREIGN_AT_MS.load(Ordering::Relaxed);
    interrupts::restore(prev);

    if !pending {
        return false;
    }
    if FOREIGN_REPORTED.fetch_add(1, Ordering::Relaxed) >= FOREIGN_REPORT_MAX {
        return false;
    }

    let name = with_sched(|s| s.tasks.get(&tid).map(|t| t.name.clone()))
        .flatten()
        .unwrap_or_else(|| alloc::string::String::from("?"));
    esp_println::println!(
        "[sched] foreign stack: cur {} ({}) user {} SP {:08x} PC {:08x} at {} ms, deferred {}",
        tid,
        name,
        user,
        sp,
        pc,
        at,
        deferred_switches()
    );
    true
}

/// Tasks currently sitting in the ready queue.
pub fn runnable_count() -> usize {
    with_sched(|s| s.ready.len()).unwrap_or(0)
}

pub fn preempt_switch(save_frame: &mut esp_hal::xtensa_lx_rt::exception::Context) {
    clear_need_resched();

    let prev = interrupts::disable();
    let core = core_id();
    // Set when the CPU is on a stack no task owns; the lock is dropped and
    // interrupts restored before this function returns either way.
    let mut leave_cpu_alone = false;

    {
        let mut guard = SCHED.lock();
        if let Some(s) = guard.as_mut() {
            // Back here, so this core has finished with the stack it last left.
            #[cfg(feature = "smp")]
            {
                s.leaving[core] = None;
            }

            #[cfg(feature = "smp")]
            let cur = if core == 1 { s.current1 } else { s.current };
            #[cfg(not(feature = "smp"))]
            let cur = s.current;

            // Recover the CPU's real identity from its stack pointer.
            //
            // A switch may only store the frame of the task it is leaving, so the
            // saved stack pointer must lie inside that task's own stack. That
            // invariant is also what makes recovery possible: if the pointer lies
            // in a *different* task's stack, that task is the one actually running
            // and `current` is simply stale -- so correct it and switch normally.
            //
            // Skipping without correcting was the earlier attempt, and it wedged
            // the machine: once `current` was wrong, every later tick was "not on
            // its stack" too, so no switch was ever allowed again, console
            // included. Repairing instead converges after one tick.
            //
            // A pointer in no task's stack is genuine foreign execution -- esp-wifi
            // runs parts of itself on heap stacks this scheduler does not own. Those
            // switches are dropped: the code returns to its real caller a moment
            // later and the next tick there is on a task stack again.
            let a1 = save_frame.A1 as usize;
            let stack_owner = s
                .tasks
                .iter()
                .find(|(_, t)| {
                    let base = t.stack_base as usize;
                    base != 0 && a1 >= base && a1 <= base + t.stack_size
                })
                .map(|(&tid, _)| tid);

            let cur = match stack_owner {
                Some(owner) if owner != cur => {
                    if REPAIRED.fetch_add(1, Ordering::Relaxed) < 3 {
                        esp_println::println!(
                            "[sched] current was {} but the CPU is on {}'s stack (SP {:08x}) - correcting",
                            cur, owner, a1
                        );
                    }
                    owner
                }
                _ => cur,
            };

            s.reap_zombies_except(cur);

            if stack_owner.is_none() {
                // Foreign stack: leave the CPU alone. Not a deferral, so
                // NEED_RESCHED stays cleared and nothing spins re-arming it.
                //
                // Record and print later. Formatting here would allocate the
                // task name and spin on the USB-Serial-JTAG FIFO on esp-wifi's
                // heap stack, inside a critical interrupt with SCHED held;
                // `report_foreign_frame` does both from a task instead. Only
                // the first frame after the last report is kept, so a later
                // occurrence -- the one at 14 s with Wi-Fi up, say -- still
                // gets its own line rather than being hidden behind the boot's.
                DEFERRED.fetch_add(1, Ordering::Relaxed);
                if !FOREIGN_PENDING.swap(true, Ordering::Relaxed) {
                    FOREIGN_TID.store(cur, Ordering::Relaxed);
                    FOREIGN_USER.store(
                        s.tasks.get(&cur).map(|t| t.is_user).unwrap_or(false),
                        Ordering::Relaxed,
                    );
                    FOREIGN_SP.store(a1 as u32, Ordering::Relaxed);
                    FOREIGN_PC.store(save_frame.PC, Ordering::Relaxed);
                    FOREIGN_AT_MS.store(
                        crate::arch::xtensa::timer::uptime_ms() as u32,
                        Ordering::Relaxed,
                    );
                }
                // No `interrupts::restore(prev)` here, and no `return`: both
                // have to happen after the SCHED guard is dropped. `prev` is the
                // PS this function was entered with, which inside a level-1
                // handler is INTLEVEL 1 -- so restoring it while the guard is
                // still live re-enables the level-2 and level-3 interrupts that
                // esp-wifi runs on, and its switcher can abandon this frame with
                // the lock held. The owner then never clears, and the next
                // SCHED.lock() anywhere -- a userland syscall was the first --
                // panics with "re-entered Mutex". Reproduced by reading the card
                // from the console: sdbench died after 20 to 150 passes.
                leave_cpu_alone = true;
            } else {
                let still_running = s
                    .tasks
                    .get(&cur)
                    .map(|t| t.state == TaskState::Running)
                    .unwrap_or(false);

                if still_running {
                    if let Some(t) = s.tasks.get_mut(&cur) {
                        t.state = TaskState::Ready;
                    }
                    if core == 1 {
                        #[cfg(feature = "smp")]
                        {
                            if cur != s.idle1 {
                                s.ready.push(cur);
                            }
                        }
                    } else {
                        if cur != s.idle {
                            s.ready.push(cur);
                        }
                    }
                }

                if let Some(t) = s.tasks.get_mut(&cur) {
                    t.context.frame = *save_frame;
                    t.switches = t.switches.saturating_add(1);
                }

                #[cfg(feature = "smp")]
                let next = if core == 1 {
                    policy::next_ready(s, 1).unwrap_or(s.idle1)
                } else {
                    policy::next_ready(s, 0).unwrap_or(s.idle)
                };
                #[cfg(not(feature = "smp"))]
                let next = policy::next_ready(s, 0).unwrap_or(s.idle);

                if let Some(t) = s.tasks.get_mut(&next) {
                    t.state = TaskState::Running;
                }

                #[cfg(feature = "smp")]
                {
                    if core == 1 {
                        s.current1 = next;
                        s.slice_remaining1 = QUANTUM_TICKS;
                    } else {
                        s.current = next;
                        s.slice_remaining = QUANTUM_TICKS;
                    }
                }
                #[cfg(not(feature = "smp"))]
                {
                    s.current = next;
                    s.slice_remaining = QUANTUM_TICKS;
                }

                let next_task = s.tasks.get(&next).unwrap();
                let base = next_task.stack_base as u32;
                let top = (next_task.stack_base as usize + next_task.stack_size) as u32;
                crate::mm::mpu::configure_stack_guard(core, base, top);

                if next != cur {
                    #[cfg(feature = "smp")]
                    {
                        s.leaving[core] = Some(cur);
                    }
                    SWITCHES.fetch_add(1, Ordering::Relaxed);
                    *save_frame = next_task.context.frame;
                    crate::mm::mpu::prepare_world_switch(
                        next_task.is_user,
                        next_task.context.frame.A1,
                    );
                }
            }
        }
    }

    interrupts::restore(prev);

    if leave_cpu_alone {
        return;
    }
}

#[cfg(feature = "smp")]
pub fn spawn_core1(
    name: &str,
    entry: fn(usize),
    arg: usize,
    stack_size: usize,
    priority: u8,
) -> KResult<Tid> {
    let reserved = with_sched(|s| match s.next_tid.checked_add(1) {
        Some(next) => {
            let tid = s.next_tid;
            s.next_tid = next;
            Ok(tid)
        }
        None => Err(KError::TableFull),
    });
    let tid = match reserved {
        Some(Ok(tid)) => tid,
        Some(Err(e)) => return Err(e),
        None => return Err(KError::NotSupported),
    };
    let mut task = Task::new(tid, name, entry, arg, stack_size, priority, false, false)?;
    task.affinity = Some(1);
    let inserted = with_sched(|s| {
        s.tasks.insert(tid, task);
        s.ready.push(tid);
    });
    match inserted {
        Some(()) => Ok(tid),
        None => Err(KError::NotSupported),
    }
}

#[cfg(feature = "smp")]
pub fn run_secondary() -> ! {
    let _prev = interrupts::disable();

    let mut target: Option<u32> = None;
    {
        let mut guard = SCHED.lock();
        if let Some(s) = guard.as_mut() {
            let first = policy::next_ready(s, 1).unwrap_or(s.idle1);
            if let Some(t) = s.tasks.get_mut(&first) {
                t.state = TaskState::Running;
            }
            s.current1 = first;
            s.slice_remaining1 = QUANTUM_TICKS;
            let task = s.tasks.get(&first).unwrap();
            let base = task.stack_base as u32;
            let top = (task.stack_base as usize + task.stack_size) as u32;
            crate::mm::mpu::configure_stack_guard(1, base, top);
            target = Some(&task.context.frame as *const _ as u32);
        }
    }

    if let Some(next_sp) = target {
        unsafe {
            context::resume_task(next_sp);
        }
    }

    loop {
        core::hint::spin_loop();
    }
}

/// The current task's stack, as `(start, end)`.
///
/// A task's stack is normally a kernel heap allocation (`Task::new` calls `alloc`),
/// except an opted-in task such as gbc that takes the internal-SRAM stack slot;
/// either way it is NOT part of its PSRAM slot -- the reserved region ends at
/// the heap's base. So every
/// `&mut buf` a user program hands to a syscall is a heap address, and a validator
/// that only allowed the process's own slot would reject every `read()` in the
/// userland.
///
/// Reads `s.current` directly rather than calling `current()`: that helper takes the
/// SCHED lock, and this Mutex is not reentrant, so calling it from inside
/// `with_sched` would be a hard hang.
pub fn current_stack_range() -> Option<(usize, usize)> {
    with_sched(|s| {
        #[cfg(feature = "smp")]
        let cur = if core_id() == 1 { s.current1 } else { s.current };
        #[cfg(not(feature = "smp"))]
        let cur = s.current;

        s.tasks.get(&cur).map(|t| {
            let base = t.stack_base as usize;
            (base, base.saturating_add(t.stack_size))
        })
    })
    .flatten()
}

/// Whether the running task is userland. False for kernel tasks and if the
/// scheduler has not started.
pub fn current_task_is_user() -> bool {
    with_sched(|s| {
        #[cfg(feature = "smp")]
        let cur = if core_id() == 1 { s.current1 } else { s.current };
        #[cfg(not(feature = "smp"))]
        let cur = s.current;

        s.tasks.get(&cur).map(|t| t.is_user).unwrap_or(false)
    })
    .unwrap_or(false)
}

pub fn set_task_user(tid: Tid, is_user: bool) {
    with_sched(|s| {
        if let Some(t) = s.tasks.get_mut(&tid) {
            t.is_user = is_user;
        }
    });
}

pub fn block_current() {
    with_sched(|s| {
        #[cfg(feature = "smp")]
        let cur = if core_id() == 1 {
            s.current1
        } else {
            s.current
        };
        #[cfg(not(feature = "smp"))]
        let cur = s.current;

        if let Some(t) = s.tasks.get_mut(&cur) {
            t.state = TaskState::Blocked;
        }
        s.ready.retain(|x| *x != cur);
    });
    set_need_resched();
    yield_now();
}

pub fn block_current_noswitch() {
    with_sched(|s| {
        #[cfg(feature = "smp")]
        let cur = if core_id() == 1 {
            s.current1
        } else {
            s.current
        };
        #[cfg(not(feature = "smp"))]
        let cur = s.current;

        if let Some(t) = s.tasks.get_mut(&cur) {
            t.state = TaskState::Blocked;
        }
        s.ready.retain(|x| *x != cur);
    });
    set_need_resched();
}

/// Blocks a task by id, which is not necessarily the caller.
///
/// `block_current_noswitch` is the common case and takes no argument because the
/// caller almost always means itself. Job control is the exception: `SIGTSTP` is
/// raised by whoever typed it and suspends somebody else, so the tid has to be
/// named. Deliberately *not* a switch -- the caller keeps running, which is what
/// lets it finish delivering the signal and report to the parent.
pub fn block_task(tid: Tid) {
    with_sched(|s| {
        if let Some(t) = s.tasks.get_mut(&tid) {
            // Zombie wins: a task that has already exited is not resumable, and
            // marking it Blocked would park it in the table forever with nothing
            // able to wake it.
            if t.state != TaskState::Zombie {
                t.state = TaskState::Blocked;
            }
        }
        s.ready.retain(|x| *x != tid);
    });
    set_need_resched();
}

/// Puts a blocked task back in the ready queue.
///
/// Deliberately does *not* request a reschedule, and the reason was measured
/// rather than reasoned.
///
/// Asking for a reschedule on wake is the obvious thing to do: a woken task
/// otherwise waits for the current slice to expire, up to QUANTUM_TICKS. That
/// is why it was added, and it wedged the machine. `/bin/sh` and the child it
/// had just run both ended up permanently `ready`, neither able to finish, with
/// the child showing 1000-odd stack bytes used -- it had never really run. The
/// scheduler printed "current was N but the CPU is on M's stack - correcting"
/// alongside it and `sched_repaired` climbed, so two tasks leaked per affected
/// command.
///
/// Removing it removed the wedge across every sequence that reproduced it --
/// repeated commands, `wifi scan`, and backgrounded jobs -- with
/// `sched_repaired` back to 0. Idleness was unaffected: still 545 context
/// switches per second and 99.8% of ticks on the idle task, the same as with
/// the request present. It bought nothing measurable and cost a task leak, and
/// the latency it was meant to save is bounded by QUANTUM_TICKS anyway.
///
/// The mechanism joining the two is *not* proven. What is established is that
/// this line is the difference: with it the pair wedges every time, without it
/// never. Anyone re-adding it should reproduce that sequence first and treat a
/// moving `sched_repaired` as the signal that they have.
pub fn unblock_task(tid: Tid) {
    with_sched(|s| {
        if let Some(t) = s.tasks.get_mut(&tid) {
            if t.state == TaskState::Blocked {
                t.state = TaskState::Ready;
                s.ready.push(tid);
            }
        }
    });
}
