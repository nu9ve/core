//! System notifications with limits ([nu9ve-notifications-v1](../../contracts/nu9ve-notifications-v1.md)).
//!
//! The in-app record is the truth; a system notification is a copy that may fail, be withheld or expire
//! without anything being lost. The [`Queue`] decides what is told and when: who may be told ([`Gate`]),
//! the limit per window, replacement of a waiting copy with the same identifier, retries and expiry (§5).
//! An [`Adapter`] only shows a [`Plan`] and says how it went (§8). [`send_next`] joins both, with the
//! adapter bounded by a deadline.
//!
//! The rules are the same as `Nu9veNotify` in Swift: both run `data/notify-vectors-v1.json`.
#[cfg(all(target_os = "macos", feature = "macos"))]
pub mod macos;

use serde::Serialize;
use std::collections::VecDeque;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// The version of [`Plan`]; an adapter refuses any other.
pub const PLAN_VERSION: u32 = 1;
/// §5: an adapter that does not answer in this time counts as a retryable failure.
pub const DEADLINE: Duration = Duration::from_secs(15);
/// §4 and §8: the bounds of a plan, in Unicode scalars.
pub const TITLE_LIMIT: usize = 80;
pub const BODY_LIMIT: usize = 240;
pub const ID_LIMIT: usize = 512;

/// The limits of §5. [`Limits::default`] has the contract's values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    /// At most this many copies in [`Limits::window`]; the rest are withheld with the reason `limit`.
    pub per_window: usize,
    pub window: Duration,
    /// A copy that could not go out in this time is not sent late.
    pub expiry: Duration,
    /// Waits before the 2nd attempt, the 3rd…; after the last one a retryable failure fails for good.
    pub retries: Vec<Duration>,
    /// Finished deliveries kept for Settings (§5 «conviene»: a history).
    pub history: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            per_window: 30,
            window: Duration::from_secs(3600),
            expiry: Duration::from_secs(12 * 3600),
            retries: [30, 120, 300, 900, 1800].map(Duration::from_secs).to_vec(),
            history: 100,
        }
    }
}

/// What the adapter shows (§8): bounded, versioned, with nothing left for the adapter to decide.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub version: u32,
    /// The system request identifier: a retry replaces, never duplicates (§5). The click comes back with it.
    pub id: String,
    pub title: String,
    pub body: String,
    /// The system sound, or none.
    pub sound: bool,
}
impl Plan {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        body: impl Into<String>,
        sound: bool,
    ) -> Self {
        Self {
            version: PLAN_VERSION,
            id: id.into(),
            title: title.into(),
            body: body.into(),
            sound,
        }
    }
    /// §8: an invalid plan is a permanent error (`invalid_plan`). The identifier, title and body are not
    /// empty, carry no control or bidi characters and stay within their limits; the body may break once,
    /// with `\n`, for the note of §4 (three lines at most with the title). The app may add its own rule for
    /// the identifier, for example with [`activation`].
    pub fn check(&self) -> Result<(), Fault> {
        let bounded = |text: &str, limit: usize, breaks: usize| {
            !text.is_empty()
                && text.chars().count() <= limit
                && text.chars().filter(|&c| c == '\n').count() <= breaks
                && !text
                    .chars()
                    .any(|c| (c.is_control() && c != '\n') || BIDI.contains(&c))
        };
        if self.version != PLAN_VERSION
            || !bounded(&self.id, ID_LIMIT, 0)
            || !bounded(&self.title, TITLE_LIMIT, 0)
            || !bounded(&self.body, BODY_LIMIT, 1)
        {
            return Err(Fault::permanent("invalid_plan"));
        }
        Ok(())
    }
}

/// What a clicked identifier names, if it is one of the app's: `prefix` and then a part that passes the
/// app's `valid`. Anything else opens the app without navigating (§4).
pub fn activation<'a>(id: &'a str, prefix: &str, valid: impl Fn(&str) -> bool) -> Option<&'a str> {
    id.strip_prefix(prefix).filter(|rest| valid(rest))
}

const BIDI: [char; 12] = [
    '\u{061C}', '\u{200E}', '\u{200F}', '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}',
    '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
];
/// Observed text made safe to show outside the app (§4): no control or bidi characters, one line with
/// single spaces, full paths reduced to their last part, at most `limit` Unicode scalars (the last one `…`
/// when cut).
pub fn clean(text: &str, limit: usize) -> String {
    let plain: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !BIDI.contains(c))
        .collect();
    let words: Vec<&str> = plain
        .split_whitespace()
        .map(|word| {
            let is_path = word.starts_with('/')
                || word.starts_with("~/")
                || word.starts_with("\\\\")
                || matches!(word.as_bytes(), [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic());
            if is_path {
                word.rsplit(['/', '\\'])
                    .find(|part| !part.is_empty())
                    .unwrap_or("…")
            } else {
                word
            }
        })
        .collect();
    let joined = words.join(" ");
    if joined.chars().count() <= limit {
        joined
    } else if limit == 0 {
        String::new()
    } else {
        let mut cut: String = joined.chars().take(limit - 1).collect();
        cut.push('…');
        cut
    }
}

/// How an adapter failed. `code` is stable; a permanent fault is not retried (§5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Fault {
    pub code: String,
    pub retryable: bool,
}
impl Fault {
    pub fn permanent(code: &str) -> Self {
        Self {
            code: code.into(),
            retryable: false,
        }
    }
    pub fn retryable(code: &str) -> Self {
        Self {
            code: code.into(),
            retryable: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    Granted,
    Denied,
    NotDetermined,
    /// No adapter on this system, or no real app bundle to publish as (§8).
    Unavailable,
}
impl Permission {
    /// Why a copy is withheld under this permission, or `None` when it may go out.
    pub fn withhold_reason(self) -> Option<&'static str> {
        match self {
            Permission::Granted => None,
            Permission::Denied => Some("notifications_disabled"),
            Permission::NotDetermined => Some("permission_pending"),
            Permission::Unavailable => Some("unavailable"),
        }
    }
}

/// Shows a plan on this system. It decides nothing (§8).
pub trait Adapter: Send + Sync {
    fn permission(&self) -> Permission;
    /// Asks the system once; may show its dialog and wait for the person.
    fn request(&self) -> Permission;
    fn deliver(&self, plan: &Plan) -> Result<(), Fault>;
}
/// The adapter where the app has none (another system, no app bundle).
pub struct Unavailable;
impl Adapter for Unavailable {
    fn permission(&self) -> Permission {
        Permission::Unavailable
    }
    fn request(&self) -> Permission {
        Permission::Unavailable
    }
    fn deliver(&self, _: &Plan) -> Result<(), Fault> {
        Err(Fault::permanent("unavailable"))
    }
}

/// The states of §1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Queued,
    Sending,
    Sent,
    Failed,
    Withheld,
    Expired,
}
impl Status {
    pub fn finished(self) -> bool {
        !matches!(self, Status::Queued | Status::Sending)
    }
}

/// One copy and how it went.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Delivery {
    pub id: String,
    /// The app's kind of notification (§2), as its catalog names it.
    pub kind: Option<String>,
    pub status: Status,
    /// Why it was withheld, failed or is being retried.
    pub reason: Option<String>,
    pub attempts: u32,
    #[serde(skip)]
    pub plan: Plan,
    #[serde(skip)]
    pub created: SystemTime,
    /// When a waiting copy is due.
    #[serde(skip)]
    pub next: SystemTime,
}

/// What the app knows when something happens (§2, §3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gate {
    /// The system channel is on.
    pub enabled: bool,
    /// The person wants this kind or element: the scope and its exceptions, decided by the app.
    pub wanted: bool,
    /// The app is in front and the person sees it already.
    pub frontmost: bool,
}

/// What [`Queue::offer`] did with a copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Offered {
    Queued,
    /// A copy with the same identifier was waiting; it now carries the new plan.
    Replaced,
    /// Past the limit of the window: kept as `withheld` with the reason `limit`.
    Withheld,
    /// Not queued: the channel is off.
    ChannelOff,
    /// Not queued: the person turned this kind off.
    Unwanted,
    /// Not queued: the app is in front.
    Frontmost,
}

/// The deliveries, oldest first: the live ones and the last finished ones.
#[derive(Clone, Debug, Default)]
pub struct Queue {
    items: VecDeque<Delivery>,
    limits: Limits,
}
impl Queue {
    pub fn new(limits: Limits) -> Self {
        Self {
            items: VecDeque::new(),
            limits,
        }
    }
    pub fn limits(&self) -> &Limits {
        &self.limits
    }
    /// Every delivery, oldest first.
    pub fn deliveries(&self) -> impl DoubleEndedIterator<Item = &Delivery> {
        self.items.iter()
    }
    /// The last `count` deliveries, newest first.
    pub fn recent(&self, count: usize) -> Vec<Delivery> {
        self.items.iter().rev().take(count).cloned().collect()
    }
    /// Something happened: queues a copy only if the channel is on, the kind is wanted and the app is not
    /// in front, in that order. A source turned off queues nothing (§3).
    pub fn offer(
        &mut self,
        plan: Plan,
        kind: Option<&str>,
        gate: Gate,
        now: SystemTime,
    ) -> Offered {
        if !gate.enabled {
            Offered::ChannelOff
        } else if !gate.wanted {
            Offered::Unwanted
        } else if gate.frontmost {
            Offered::Frontmost
        } else {
            self.enqueue(plan, kind, now)
        }
    }
    /// Queues a copy without the gate (the test notification of Settings). One with the same identifier
    /// still waiting is replaced, not doubled (§5); past the limit it is withheld and kept as such.
    pub fn enqueue(&mut self, plan: Plan, kind: Option<&str>, now: SystemTime) -> Offered {
        if let Some(waiting) = self
            .items
            .iter_mut()
            .find(|d| d.id == plan.id && d.status == Status::Queued)
        {
            waiting.plan = plan;
            waiting.kind = kind.map(str::to_owned);
            return Offered::Replaced;
        }
        let window = self.limits.window;
        let counted = self
            .items
            .iter()
            .filter(|d| d.status != Status::Withheld && age(now, d.created) < window)
            .count();
        let (status, reason, offered) = if counted >= self.limits.per_window {
            (
                Status::Withheld,
                Some("limit".to_string()),
                Offered::Withheld,
            )
        } else {
            (Status::Queued, None, Offered::Queued)
        };
        self.items.push_back(Delivery {
            id: plan.id.clone(),
            kind: kind.map(str::to_owned),
            status,
            reason,
            attempts: 0,
            plan,
            created: now,
            next: now,
        });
        self.trim();
        offered
    }
    /// Expires what waited too long, then takes the first copy due, as `Sending`.
    pub fn due(&mut self, now: SystemTime) -> Option<Plan> {
        let expiry = self.limits.expiry;
        for d in &mut self.items {
            if d.status == Status::Queued && age(now, d.created) >= expiry {
                d.status = Status::Expired;
                d.reason = Some("expired".into());
            }
        }
        let d = self
            .items
            .iter_mut()
            .find(|d| d.status == Status::Queued && d.next <= now)?;
        d.status = Status::Sending;
        d.attempts += 1;
        Some(d.plan.clone())
    }
    /// When the next waiting copy is due, if any waits.
    pub fn next_due(&self) -> Option<SystemTime> {
        self.items
            .iter()
            .filter(|d| d.status == Status::Queued)
            .map(|d| d.next)
            .min()
    }
    /// Records how a send went: a retryable fault waits and tries again while [`Limits::retries`] lasts.
    pub fn finish(&mut self, id: &str, result: Result<(), Fault>, now: SystemTime) {
        let retries = &self.limits.retries;
        let Some(d) = self
            .items
            .iter_mut()
            .find(|d| d.id == id && d.status == Status::Sending)
        else {
            return;
        };
        match result {
            Ok(()) => {
                d.status = Status::Sent;
                d.reason = None;
            }
            Err(fault) => {
                let wait = (d.attempts as usize)
                    .checked_sub(1)
                    .and_then(|i| retries.get(i));
                match wait {
                    Some(wait) if fault.retryable => {
                        d.status = Status::Queued;
                        d.next = now + *wait;
                    }
                    _ => d.status = Status::Failed,
                }
                d.reason = Some(fault.code);
            }
        }
        self.trim();
    }
    /// Withholds one live copy with its reason (permission refused, channel turned off while sending).
    pub fn withhold(&mut self, id: &str, reason: &str) {
        if let Some(d) = self
            .items
            .iter_mut()
            .find(|d| d.id == id && !d.status.finished())
        {
            d.status = Status::Withheld;
            d.reason = Some(reason.into());
        }
        self.trim();
    }
    /// What waits goes when the channel is turned off or a library is restored: nobody gets a burst of old
    /// copies later (§3).
    pub fn withhold_waiting(&mut self, reason: &str) {
        for d in &mut self.items {
            if d.status == Status::Queued {
                d.status = Status::Withheld;
                d.reason = Some(reason.into());
            }
        }
        self.trim();
    }
    /// How many copies were withheld for `reason` in the current window, for Settings to say so (§5).
    pub fn withheld_in_window(&self, now: SystemTime, reason: &str) -> usize {
        self.items
            .iter()
            .filter(|d| {
                d.status == Status::Withheld
                    && d.reason.as_deref() == Some(reason)
                    && age(now, d.created) < self.limits.window
            })
            .count()
    }
    fn trim(&mut self) {
        let history = self.limits.history;
        let mut finished = self.items.iter().filter(|d| d.status.finished()).count();
        self.items.retain(|d| {
            if finished > history && d.status.finished() {
                finished -= 1;
                false
            } else {
                true
            }
        });
    }
}
/// How long ago `then` was; a clock that went back reads as zero.
fn age(now: SystemTime, then: SystemTime) -> Duration {
    now.duration_since(then).unwrap_or_default()
}

/// The adapter on its own thread: past `deadline` the send counts as `adapter_timeout` (retryable), and a
/// late answer is ignored. A stalled adapter never blocks the queue (§5).
pub fn deliver_within(
    adapter: Arc<dyn Adapter>,
    plan: Plan,
    deadline: Duration,
) -> Result<(), Fault> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("nu9ve-notify-adapter".into())
        .spawn(move || {
            let _ = tx.send(adapter.deliver(&plan));
        })
        .map_err(|_| Fault::retryable("adapter_unavailable"))?;
    rx.recv_timeout(deadline)
        .unwrap_or_else(|_| Err(Fault::retryable("adapter_timeout")))
}

/// One send: takes the first copy due, asks for the permission if it was never asked, withholds with the
/// reason when it is not granted, checks the plan and delivers within `deadline`. The lock is never held
/// while the adapter works. Returns the identifier it handled, or `None` when nothing was due.
pub fn send_next(
    queue: &Mutex<Queue>,
    adapter: &Arc<dyn Adapter>,
    deadline: Duration,
    now: impl Fn() -> SystemTime,
) -> Option<String> {
    let plan = lock(queue).due(now())?;
    let id = plan.id.clone();
    let permission = match adapter.permission() {
        Permission::NotDetermined => adapter.request(),
        other => other,
    };
    if let Some(reason) = permission.withhold_reason() {
        lock(queue).withhold(&id, reason);
        return Some(id);
    }
    let result = plan
        .check()
        .and_then(|()| deliver_within(adapter.clone(), plan, deadline));
    lock(queue).finish(&id, result, now());
    Some(id)
}
/// A queue whose holder panicked is still a valid queue: every change is one step.
fn lock(queue: &Mutex<Queue>) -> std::sync::MutexGuard<'_, Queue> {
    queue
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        permission: Mutex<Permission>,
        shown: Mutex<Vec<Plan>>,
        stall: Duration,
    }
    impl Adapter for Fake {
        fn permission(&self) -> Permission {
            *self.permission.lock().unwrap()
        }
        fn request(&self) -> Permission {
            let mut p = self.permission.lock().unwrap();
            *p = Permission::Granted;
            *p
        }
        fn deliver(&self, plan: &Plan) -> Result<(), Fault> {
            std::thread::sleep(self.stall);
            self.shown.lock().unwrap().push(plan.clone());
            Ok(())
        }
    }
    fn fake(permission: Permission, stall: Duration) -> Arc<Fake> {
        Arc::new(Fake {
            permission: Mutex::new(permission),
            shown: Mutex::default(),
            stall,
        })
    }
    fn queued(id: &str) -> Mutex<Queue> {
        let mut q = Queue::default();
        q.enqueue(Plan::new(id, "t", "b", true), None, SystemTime::now());
        Mutex::new(q)
    }

    #[test]
    fn a_granted_copy_is_shown_and_sent() {
        let f = fake(Permission::Granted, Duration::ZERO);
        let adapter: Arc<dyn Adapter> = f.clone();
        let q = queued("app.a");
        assert_eq!(
            send_next(&q, &adapter, DEADLINE, SystemTime::now).as_deref(),
            Some("app.a")
        );
        assert_eq!(f.shown.lock().unwrap()[0].id, "app.a");
        assert_eq!(q.lock().unwrap().recent(1)[0].status, Status::Sent);
        assert_eq!(send_next(&q, &adapter, DEADLINE, SystemTime::now), None);
    }
    #[test]
    fn a_refused_permission_withholds_and_says_why() {
        let f = fake(Permission::Denied, Duration::ZERO);
        let adapter: Arc<dyn Adapter> = f.clone();
        let q = queued("app.a");
        send_next(&q, &adapter, DEADLINE, SystemTime::now);
        assert!(f.shown.lock().unwrap().is_empty());
        let d = q.lock().unwrap().recent(1)[0].clone();
        assert_eq!(
            (d.status, d.reason.as_deref()),
            (Status::Withheld, Some("notifications_disabled"))
        );
    }
    #[test]
    fn an_unasked_permission_is_asked_once() {
        let f = fake(Permission::NotDetermined, Duration::ZERO);
        let adapter: Arc<dyn Adapter> = f.clone();
        let q = queued("app.a");
        send_next(&q, &adapter, DEADLINE, SystemTime::now);
        assert_eq!(f.shown.lock().unwrap().len(), 1);
        assert_eq!(*f.permission.lock().unwrap(), Permission::Granted);
    }
    #[test]
    fn an_invalid_plan_fails_for_good() {
        let adapter: Arc<dyn Adapter> = fake(Permission::Granted, Duration::ZERO);
        let q = queued("bad\u{0007}id");
        send_next(&q, &adapter, DEADLINE, SystemTime::now);
        let d = q.lock().unwrap().recent(1)[0].clone();
        assert_eq!(
            (d.status, d.reason.as_deref()),
            (Status::Failed, Some("invalid_plan"))
        );
    }
    #[test]
    fn a_stalled_adapter_does_not_block_the_queue() {
        let f = fake(Permission::Granted, Duration::from_millis(300));
        let adapter: Arc<dyn Adapter> = f.clone();
        let q = queued("app.a");
        send_next(&q, &adapter, Duration::from_millis(50), SystemTime::now);
        let d = q.lock().unwrap().recent(1)[0].clone();
        assert_eq!(
            (d.status, d.reason.as_deref()),
            (Status::Queued, Some("adapter_timeout"))
        );
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(
            f.shown.lock().unwrap().len(),
            1,
            "the late answer is ignored"
        );
        assert_eq!(q.lock().unwrap().recent(1)[0].status, Status::Queued);
    }
    #[test]
    fn the_unavailable_adapter_withholds() {
        let adapter: Arc<dyn Adapter> = Arc::new(Unavailable);
        let q = queued("app.a");
        send_next(&q, &adapter, DEADLINE, SystemTime::now);
        assert_eq!(
            q.lock().unwrap().recent(1)[0].reason.as_deref(),
            Some("unavailable")
        );
    }
    #[test]
    fn activation_needs_the_prefix_and_the_app_rule() {
        let valid = |rest: &str| !rest.is_empty() && rest.len() <= 128 && !rest.contains(' ');
        assert_eq!(
            activation("app.action.job-1", "app.action.", valid),
            Some("job-1")
        );
        assert_eq!(activation("app.action.", "app.action.", valid), None);
        assert_eq!(activation("app.action.Bad Id", "app.action.", valid), None);
        assert_eq!(activation("other.action.x", "app.action.", valid), None);
    }
    #[test]
    fn a_delivery_serializes_for_settings() {
        let mut q = Queue::default();
        q.enqueue(
            Plan::new("app.a", "t", "b", false),
            Some("job_done"),
            SystemTime::UNIX_EPOCH,
        );
        let text = serde_json::to_string(&q.recent(1)[0]).unwrap();
        assert_eq!(
            text,
            r#"{"id":"app.a","kind":"job_done","status":"queued","reason":null,"attempts":0}"#
        );
    }
}
