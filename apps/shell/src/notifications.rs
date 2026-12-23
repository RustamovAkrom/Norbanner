//! Windows Action Center notification access.
//!
//! RequestAccessAsync is initiated on the shell's UI thread, as required by
//! Windows. Snapshot reads and mutations run on a dedicated MTA worker.
//! Unpackaged Windows 11 processes can read notifications after consent, but
//! NotificationChanged is not available to them (subscribing fails with
//! ERROR_NOT_FOUND), so this service polls: frequently while the panel is
//! visible and slowly while it is hidden. A poll that finds nothing new
//! publishes nothing, so an idle shell is not redrawn.

use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use windows::{
    Foundation::TypedEventHandler,
    UI::Notifications::Management::{
        UserNotificationListener, UserNotificationListenerAccessStatus,
    },
    UI::Notifications::{
        KnownNotificationBindings, NotificationKinds, UserNotificationChangedEventArgs,
    },
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
        UI::WindowsAndMessaging::PostMessageW,
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotificationAccess {
    #[default]
    Unspecified,
    Requesting,
    Allowed,
    Denied,
    Unavailable,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NotificationItem {
    pub id: u32,
    pub application: String,
    /// The sending app's AppUserModelID; empty when Windows does not say.
    pub app_id: String,
    pub title: String,
    pub body: String,
    /// Unix seconds in UTC, derived from Windows FILETIME-based DateTime.
    pub created_unix_seconds: i64,
}

impl NotificationItem {
    /// The sending app's key among the shell's app icons; empty when unknown.
    #[must_use]
    pub fn icon_key(&self) -> String {
        match self.app_id.as_str() {
            "" => String::new(),
            id if id.to_lowercase().ends_with(".exe") => id.to_string(),
            id => format!("shell:AppsFolder\\{id}"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NotificationState {
    pub access: NotificationAccess,
    pub items: Vec<NotificationItem>,
    pub refreshing: bool,
    pub error: Option<String>,
    /// Why the last Dismiss or Clear did not happen.
    pub action_error: Option<String>,
    /// Wheel steps scrolled down from the newest notification.
    pub scroll: usize,
    /// Applications whose group is shown in full.
    pub expanded: Vec<String>,
}

#[derive(Clone, Debug)]
pub enum NotificationEvent {
    /// Passive status changes from the background listener poll.
    Access(NotificationAccess),
    /// The explicit RequestAccessAsync result, including a user-cancelled dialog.
    Permission(NotificationAccess),
    Items(Vec<NotificationItem>),
    /// The Action Center could not be read.
    Error(String),
    /// Dismiss or Clear was refused; the list itself is still good.
    ActionFailed(String),
}

enum Job {
    CheckAccess,
    Enable,
    SetVisible(bool),
    Refresh,
    /// Windows said the Action Center changed.
    Changed,
    Dismiss(Vec<u32>),
    Clear,
    Stop,
}

pub struct NotificationService {
    jobs: Sender<Job>,
    events: Receiver<NotificationEvent>,
    events_tx: Sender<NotificationEvent>,
    worker: Option<JoinHandle<()>>,
    control_hwnd: isize,
}

impl NotificationService {
    pub fn start(control_hwnd: isize) -> Result<Self> {
        let (job_tx, job_rx) = mpsc::channel::<Job>();
        let (event_tx, event_rx) = mpsc::channel::<NotificationEvent>();
        let worker_event_tx = event_tx.clone();
        let worker_job_tx = job_tx.clone();

        let worker = thread::Builder::new()
            .name("norbanner-notifications".into())
            .spawn(move || {
                // SAFETY: COM initialization is scoped to this dedicated worker.
                let com_initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
                if !com_initialized {
                    let _ = worker_event_tx
                        .send(NotificationEvent::Access(NotificationAccess::Unavailable));
                    let _ = worker_event_tx.send(NotificationEvent::Error(
                        "Windows COM could not be initialized for notification access".into(),
                    ));
                    notify(control_hwnd);
                    return;
                }
                let mut worker = Worker {
                    events: worker_event_tx,
                    jobs: worker_job_tx,
                    control_hwnd,
                    listener: None,
                    access: NotificationAccess::Unspecified,
                    visible: false,
                    published: Published::default(),
                    token: None,
                    subscribed: false,
                };
                worker.publish(NotificationEvent::Access(NotificationAccess::Unspecified));
                loop {
                    let interval = Duration::from_secs(2);
                    match job_rx.recv_timeout(interval) {
                        Ok(Job::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                        // Asked for by the user: answer even if nothing changed.
                        Ok(Job::CheckAccess | Job::Enable | Job::Refresh) => worker.poll(true),
                        Ok(Job::Changed) | Err(RecvTimeoutError::Timeout) => worker.poll(false),
                        Ok(Job::SetVisible(visible)) => {
                            worker.visible = visible;
                            if visible {
                                worker.poll(true);
                            }
                        }
                        Ok(Job::Dismiss(ids)) => worker.remove(&ids),
                        Ok(Job::Clear) => worker.clear(),
                    }
                }

                if let (Some(current), Some(token)) = (worker.listener.as_ref(), worker.token) {
                    let _ = current.RemoveNotificationChanged(token);
                }

                // The WinRT objects go before their apartment.
                drop(worker);
                // SAFETY: Balances CoInitializeEx on this worker thread.
                unsafe { CoUninitialize() };
            })
            .context("could not start Windows notification worker")?;

        let service = Self {
            jobs: job_tx,
            events: event_rx,
            events_tx: event_tx,
            worker: Some(worker),
            control_hwnd,
        };
        let _ = service.jobs.send(Job::CheckAccess);
        Ok(service)
    }

    /// Must be called on the shell UI thread. Windows displays the consent
    /// prompt from this asynchronous operation.
    pub fn request_access(&self) -> Result<()> {
        let listener = UserNotificationListener::Current()
            .context("Windows notification listener is unavailable")?;
        let operation = listener
            .RequestAccessAsync()
            .context("could not request notification access")?;

        let jobs = self.jobs.clone();
        let events = self.events_tx.clone();
        let control = self.control_hwnd;
        operation
            .when(move |result| {
                match result {
                    Ok(status) => {
                        let access = access_from_status(status);
                        let _ = events.send(NotificationEvent::Permission(access));
                        if access == NotificationAccess::Allowed {
                            let _ = jobs.send(Job::Enable);
                        }
                    }
                    Err(error) => {
                        let _ = events.send(NotificationEvent::Permission(
                            NotificationAccess::Unavailable,
                        ));
                        let _ = events.send(NotificationEvent::Error(format!(
                            "notification permission request failed: {error}"
                        )));
                        let _ = jobs.send(Job::CheckAccess);
                    }
                }
                notify(control);
            })
            .context("could not register Windows permission completion callback")?;
        Ok(())
    }

    pub fn set_visible(&self, visible: bool) {
        let _ = self.jobs.send(Job::SetVisible(visible));
    }

    pub fn refresh(&self) {
        let _ = self.jobs.send(Job::Refresh);
    }

    pub fn dismiss(&self, ids: Vec<u32>) {
        let _ = self.jobs.send(Job::Dismiss(ids));
    }

    pub fn clear(&self) {
        let _ = self.jobs.send(Job::Clear);
    }

    pub fn drain_events(&self) -> Vec<NotificationEvent> {
        let mut events = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            events.push(event);
        }
        events
    }
}

impl Drop for NotificationService {
    fn drop(&mut self) {
        let _ = self.jobs.send(Job::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// What the shell was last told, so that a poll that finds the same says
/// nothing.
#[derive(Default)]
struct Published {
    items: Option<Vec<NotificationItem>>,
    /// The minute it was said: ages ("3m ago") are redrawn as it turns.
    minute: u64,
    error: Option<String>,
}

impl Published {
    fn items_are_news(&mut self, items: &[NotificationItem], minute: u64, visible: bool) -> bool {
        let news = self.items.as_deref() != Some(items)
            || self.error.is_some()
            || (visible && self.minute != minute);
        if news {
            self.items = Some(items.to_vec());
            self.minute = minute;
            self.error = None;
        }
        news
    }

    fn error_is_news(&mut self, error: &str) -> bool {
        let news = self.error.as_deref() != Some(error);
        if news {
            self.error = Some(error.to_string());
        }
        news
    }
}

/// The state the notification thread owns.
struct Worker {
    events: Sender<NotificationEvent>,
    jobs: Sender<Job>,
    control_hwnd: isize,
    listener: Option<UserNotificationListener>,
    access: NotificationAccess,
    visible: bool,
    published: Published,
    token: Option<i64>,
    /// Subscribing was tried: a refusal is for good, polling goes on.
    subscribed: bool,
}

impl Worker {
    fn publish(&self, event: NotificationEvent) {
        let _ = self.events.send(event);
        notify(self.control_hwnd);
    }

    fn set_access(&mut self, access: NotificationAccess) {
        if self.access != access {
            self.access = access;
            self.published = Published::default();
            self.publish(NotificationEvent::Access(access));
        }
    }

    fn fail(&mut self, error: String, forced: bool) {
        if self.published.error_is_news(&error) || forced {
            self.publish(NotificationEvent::Error(error));
        }
    }

    fn poll(&mut self, forced: bool) {
        if self.listener.is_none() {
            match UserNotificationListener::Current() {
                Ok(listener) => self.listener = Some(listener),
                Err(error) => {
                    self.set_access(NotificationAccess::Unavailable);
                    self.fail(
                        format!("Windows notification access is unavailable: {error}"),
                        forced,
                    );
                    return;
                }
            }
        }
        let Some(listener) = self.listener.clone() else {
            return;
        };
        match listener.GetAccessStatus() {
            Ok(status) => self.set_access(access_from_status(status)),
            Err(error) => {
                self.fail(
                    format!("Could not read notification access: {error}"),
                    forced,
                );
                return;
            }
        }
        if self.access != NotificationAccess::Allowed {
            return;
        }
        self.subscribe(&listener);
        match read_snapshot(&listener) {
            Ok(items) => {
                let minute = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs() / 60);
                if self.published.items_are_news(&items, minute, self.visible) || forced {
                    self.publish(NotificationEvent::Items(items));
                }
            }
            Err(error) => self.fail(format!("Could not read notifications: {error:#}"), forced),
        }
    }

    /// Removes these notifications, and says so if Windows kept any. One that
    /// was already gone is not a failure.
    fn remove(&mut self, ids: &[u32]) {
        let Some(listener) = self.listener.clone() else {
            return;
        };
        let mut refusal = None;
        for &id in ids {
            if let Err(error) = listener.RemoveNotification(id) {
                refusal = Some(error);
            }
        }
        if let Some(error) = refusal {
            let left = read_snapshot(&listener)
                .map_or(true, |items| items.iter().any(|i| ids.contains(&i.id)));
            if left {
                norbanner_shell::log::line(&format!(
                    "Windows would not remove a notification: {error}"
                ));
                self.publish(NotificationEvent::ActionFailed(
                    "Windows would not dismiss the notification.".into(),
                ));
            }
        }
        self.poll(true);
    }

    /// Windows refuses to clear them all at once for a process without package
    /// identity (ERROR_NOT_FOUND), so what is left is removed one by one.
    fn clear(&mut self) {
        let Some(listener) = self.listener.clone() else {
            return;
        };
        if let Err(error) = listener.ClearNotifications() {
            norbanner_shell::log::line(&format!(
                "Clearing all notifications was refused, removing them one by one: {error}"
            ));
        }
        match read_snapshot(&listener) {
            Ok(items) => self.remove(&items.iter().map(|i| i.id).collect::<Vec<_>>()),
            Err(error) => self.fail(format!("Could not read notifications: {error:#}"), true),
        }
    }

    fn subscribe(&mut self, listener: &UserNotificationListener) {
        if std::mem::replace(&mut self.subscribed, true) {
            return;
        }
        match subscribe_notification_changes(listener, &self.jobs) {
            Ok(token) => self.token = Some(token),
            Err(error) => norbanner_shell::log::line(&format!(
                "Windows notification events are unavailable, polling instead: {error:#}"
            )),
        }
    }
}

fn subscribe_notification_changes(
    listener: &UserNotificationListener,
    jobs: &Sender<Job>,
) -> Result<i64> {
    let jobs = jobs.clone();
    let handler =
        TypedEventHandler::<UserNotificationListener, UserNotificationChangedEventArgs>::new(
            move |_, _| {
                // The event does not include the full toast payload. Re-read the
                // Action Center snapshot on the listener's MTA worker instead.
                let _ = jobs.send(Job::Changed);
                Ok(())
            },
        );
    listener
        .NotificationChanged(&handler)
        .context("could not subscribe to Windows notification changes")
}

fn access_from_status(status: UserNotificationListenerAccessStatus) -> NotificationAccess {
    if status == UserNotificationListenerAccessStatus::Allowed {
        NotificationAccess::Allowed
    } else if status == UserNotificationListenerAccessStatus::Denied {
        NotificationAccess::Denied
    } else {
        NotificationAccess::Unspecified
    }
}

fn read_snapshot(listener: &UserNotificationListener) -> Result<Vec<NotificationItem>> {
    let notifications = listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .context("could not request Windows notifications")?
        .join()
        .context("Windows notification query did not complete")?;

    let mut items = Vec::new();
    for index in 0..notifications.Size()? {
        let Ok(notification) = notifications.GetAt(index) else {
            continue;
        };
        let Ok(id) = notification.Id() else {
            continue;
        };
        let created_unix_seconds = notification
            .CreationTime()
            .map(|created| created.UniversalTime / 10_000_000 - 11_644_473_600)
            .unwrap_or_default();

        let application = notification
            .AppInfo()
            .and_then(|app| {
                app.DisplayInfo()
                    .and_then(|info| info.DisplayName())
                    .or_else(|_| app.AppUserModelId())
            })
            .map(|value| clean_line(&value.to_string()))
            .ok()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Windows app".to_string());

        let app_id = notification
            .AppInfo()
            .and_then(|app| app.AppUserModelId())
            .map(|id| id.to_string())
            .unwrap_or_default();

        let (title, body) = compose_text(notification_text(&notification).unwrap_or_default());

        items.push(NotificationItem {
            id,
            application: bounded(application, 72),
            app_id,
            title: bounded(title, 180),
            body: bounded(body, 420),
            created_unix_seconds,
        });
    }

    order(&mut items);
    Ok(items)
}

/// Newest first, each notification once.
fn order(items: &mut Vec<NotificationItem>) {
    items.sort_by(|left, right| {
        right
            .created_unix_seconds
            .cmp(&left.created_unix_seconds)
            .then_with(|| right.id.cmp(&left.id))
    });
    // An id repeated by the snapshot sorts together unless its times differ.
    let mut seen = std::collections::HashSet::new();
    items.retain(|item| seen.insert(item.id));
}

/// The text lines of the toast's first binding that has any.
fn notification_text(
    notification: &windows::UI::Notifications::UserNotification,
) -> Result<Vec<String>> {
    let visual = notification.Notification()?.Visual()?;
    let bindings = visual.Bindings()?;
    let mut candidates = Vec::new();

    // ToastGeneric is the common shape, but browser and legacy desktop toasts
    // can expose another binding template. Try the preferred binding first,
    // then inspect the remaining visual bindings rather than dropping content.
    if let Ok(template) = KnownNotificationBindings::ToastGeneric()
        && let Ok(binding) = visual.GetBinding(&template)
    {
        candidates.push(binding);
    }
    for index in 0..bindings.Size()? {
        if let Ok(binding) = bindings.GetAt(index) {
            candidates.push(binding);
        }
    }

    for binding in candidates {
        let Ok(elements) = binding.GetTextElements() else {
            continue;
        };
        let Ok(size) = elements.Size() else {
            continue;
        };
        let parts = (0..size.min(8))
            .filter_map(|index| elements.GetAt(index).ok()?.Text().ok())
            .map(|text| text.to_string())
            .filter(|text| !text.trim().is_empty())
            .collect::<Vec<_>>();
        if !parts.is_empty() {
            return Ok(parts);
        }
    }
    Ok(Vec::new())
}

/// The title and body of a toast's text lines: the first line with words is
/// the title, the rest the body, their own line breaks kept.
fn compose_text(parts: Vec<String>) -> (String, String) {
    let mut lines = parts
        .iter()
        .flat_map(|part| part.lines())
        .map(clean_line)
        .filter(|line| !line.is_empty());
    let title = lines.next().unwrap_or_else(|| "Notification".to_string());
    (title, lines.collect::<Vec<_>>().join("\n"))
}

/// One line without control characters or the invisible direction marks
/// browsers wrap names in, its spaces run together.
fn clean_line(line: &str) -> String {
    line.chars()
        .filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{2066}'..='\u{2069}' | '\u{202a}'..='\u{202e}'))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn bounded(text: String, max_chars: usize) -> String {
    let mut chars = text.chars();
    let mut output = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        output.push('…');
    }
    output
}

fn notify(hwnd: isize) {
    // SAFETY: Posting to a possibly destroyed control window is harmless.
    unsafe {
        let _ = PostMessageW(
            Some(HWND(hwnd as *mut _)),
            crate::app::WM_WORKER,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_text_does_not_split_unicode_scalars() {
        assert_eq!(bounded("Привет".to_string(), 3), "При…");
        assert_eq!(bounded("OK".to_string(), 3), "OK");
    }

    fn item(id: u32, at: i64) -> NotificationItem {
        NotificationItem {
            id,
            created_unix_seconds: at,
            ..NotificationItem::default()
        }
    }

    #[test]
    fn toast_lines_become_a_title_and_a_body() {
        let text = |parts: &[&str]| compose_text(parts.iter().map(ToString::to_string).collect());
        assert_eq!(text(&[]), ("Notification".into(), String::new()));
        assert_eq!(text(&["  ", "\n"]), ("Notification".into(), String::new()));
        assert_eq!(
            text(&[
                "Mail  from\tAnn 🎉",
                "Hello\r\n\r\nSee   you",
                "mail.google.com"
            ]),
            (
                "Mail from Ann 🎉".into(),
                "Hello\nSee you\nmail.google.com".into()
            )
        );
        assert_eq!(text(&["\u{2068}Ann\u{2069}"]).0, "Ann");
    }

    #[test]
    fn notifications_are_newest_first_and_never_twice() {
        let mut items = vec![item(1, 10), item(3, 30), item(2, 30), item(1, 40)];
        order(&mut items);
        let ids: Vec<u32> = items.iter().map(|i| i.id).collect();
        assert_eq!(ids, [1, 3, 2]);
    }

    #[test]
    fn an_unchanged_snapshot_is_not_published_again() {
        let mut published = Published::default();
        let items = vec![item(1, 10)];
        assert!(published.items_are_news(&items, 5, false));
        assert!(!published.items_are_news(&items, 5, true));
        // Ages are redrawn only while someone can see them.
        assert!(!published.items_are_news(&items, 6, false));
        assert!(published.items_are_news(&items, 6, true));
        // An error is said once, and its end is news.
        assert!(published.error_is_news("no"));
        assert!(!published.error_is_news("no"));
        assert!(published.items_are_news(&items, 6, true));
        assert!(published.items_are_news(&[], 6, true));
    }

    #[test]
    fn access_mapping_keeps_unspecified_distinct_from_denied() {
        assert_eq!(
            access_from_status(UserNotificationListenerAccessStatus::Denied),
            NotificationAccess::Denied
        );
        assert_eq!(
            access_from_status(UserNotificationListenerAccessStatus::Unspecified),
            NotificationAccess::Unspecified
        );
    }

    /// Removes a real toast titled "Norbanner dismiss test", which has to be
    /// shown first; touches no other.
    #[test]
    #[ignore = "needs notification access and a test toast"]
    fn a_real_toast_is_dismissed() -> Result<()> {
        // SAFETY: COM for this test thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let listener = UserNotificationListener::Current()?;
        let find = || -> Result<Vec<u32>> {
            Ok(read_snapshot(&listener)?
                .iter()
                .filter(|item| item.title == "Norbanner dismiss test")
                .map(|item| item.id)
                .collect())
        };
        let found = find()?;
        anyhow::ensure!(!found.is_empty(), "no test toast is in the Action Center");
        for id in found {
            listener.RemoveNotification(id)?;
        }
        assert!(find()?.is_empty());
        Ok(())
    }
}
